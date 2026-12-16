//! Safe writes of spec files (TD-12): the only way the app writes a file of a spec.
//!
//! The pipeline never writes into the original: it writes a hidden temporary file in the same
//! folder, forces it to disk, renames it over the original and forces the folder to disk. A
//! failure at any step leaves the original intact and removes the temporary file of that call
//! (SAV-01, SAV-02). Text keeps its format: BOM, line endings and final newline (SAV-03), and
//! the file keeps its permissions (SAV-04); a symbolic link keeps pointing to the file that
//! received the content (SAV-05). Two checkpoints, right before the temporary file and right
//! before the rename, let the caller refuse the write when the disk changed (CNF-03, T13). When
//! another program holds the file and the rename is retried (SAV-08), the second checkpoint runs
//! again right before each new attempt (C3, RTY-04): an edit that lands during the wait is a
//! conflict, never overwritten.
//!
//! A file that must not exist (a file from a template, a conflict copy, a file created again
//! after it was removed) goes through the same steps, and only the last one differs: the whole
//! temporary file gets the final name in one operation that fails when the name is taken
//! (ATM-01 to ATM-04). The final name is never written into, so a reader, or a crash, finds no
//! file or the whole file.
//!
//! The checks narrow the race, they do not close it: between the last check and the rename
//! there is still a short window (one fingerprint read plus one rename call) in which another
//! writer can change the file, and the rename then replaces that change. The file system offers
//! no "rename only if the content is still X", so no write here promises absolute protection
//! against any writer (RTY-05; also in `docs/e2e.md`, "Conflito com o agente").
//!
//! What each check reads is a separate matter (C4a, SCP-05): the fingerprint comes from the file
//! a scope reader opened and verified ([`Source`]), never from a second open by name, so a link
//! pointed out of the worktree during a check is refused and none of its bytes are hashed. That
//! makes the read safe; it does not shorten the window between the last check and the rename.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::fingerprint::Fingerprint;
use crate::fs_kind::FsClass;
use crate::scope::{Dir, Kind, RemoveError, Scope, ScopeError};

/// Files above this size are not editable (A8, confirmed by the T9 spike).
pub const EDIT_LIMIT_BYTES: usize = 2 * 1024 * 1024;

const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Eol {
    Lf,
    Crlf,
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::Crlf => "\r\n",
        }
    }
}

/// How a text file is laid out on disk, so a save writes it back the same way (SAV-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TextFormat {
    /// Starts with a UTF-8 byte order mark.
    pub bom: bool,
    /// The line ending written on save: the one most used in the file (A4).
    pub eol: Eol,
    /// The file mixes line endings (CRLF and LF, or a lone CR). Saving normalizes to `eol`,
    /// which the user confirms on the first save (A4, SAV-03).
    pub mixed: bool,
    /// Ends with a line ending (informative: the text itself carries it).
    pub final_newline: bool,
}

/// Why a file cannot be opened in the editor (EDT-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum NotEditable {
    #[error("the file is not valid UTF-8")]
    NotUtf8,
    #[error("the file looks binary")]
    Binary,
    #[error("the file is larger than the editing limit")]
    TooLarge,
}

/// Splits the bytes of a file into the text the editor shows (LF line endings, no BOM) and
/// the format to write it back with.
pub fn decode(bytes: &[u8]) -> Result<(String, TextFormat), NotEditable> {
    if bytes.len() > EDIT_LIMIT_BYTES {
        return Err(NotEditable::TooLarge);
    }
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    if body.contains(&0) {
        return Err(NotEditable::Binary);
    }
    let text = std::str::from_utf8(body).map_err(|_| NotEditable::NotUtf8)?;
    let (mut crlf, mut lf, mut lone_cr) = (0usize, 0usize, 0usize);
    let mut first: Option<Eol> = None;
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\r' if b.get(i + 1) == Some(&b'\n') => {
                crlf += 1;
                first.get_or_insert(Eol::Crlf);
                i += 2;
                continue;
            }
            b'\r' => lone_cr += 1,
            b'\n' => {
                lf += 1;
                first.get_or_insert(Eol::Lf);
            }
            _ => {}
        }
        i += 1;
    }
    // Ties go to the first line ending of the file (spec, edge cases).
    let eol = match crlf.cmp(&lf) {
        std::cmp::Ordering::Greater => Eol::Crlf,
        std::cmp::Ordering::Less => Eol::Lf,
        std::cmp::Ordering::Equal => first.unwrap_or(Eol::Lf),
    };
    let mixed = (crlf > 0 && lf > 0) || lone_cr > 0;
    let final_newline = text.ends_with('\n') || text.ends_with('\r');
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    Ok((
        normalized,
        TextFormat {
            bom,
            eol,
            mixed,
            final_newline,
        },
    ))
}

/// The bytes to write for `text` (LF line endings, as the editor keeps it) in `format`.
/// `encode(decode(b))` gives back `b` exactly whenever `b` does not mix line endings.
pub fn encode(text: &str, format: &TextFormat) -> Vec<u8> {
    let body = match format.eol {
        Eol::Lf => text.to_owned(),
        Eol::Crlf => text.replace('\n', format.eol.as_str()),
    };
    let mut out = Vec::with_capacity(body.len() + BOM.len());
    if format.bom {
        out.extend_from_slice(BOM);
    }
    out.extend_from_slice(body.as_bytes());
    out
}

/// Why a write did not happen. In every case the original file is untouched.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    /// The name is not a Markdown file of the spec folder (SAV-09).
    #[error("refused: {0}")]
    Refused(String),
    #[error("the symbolic link points to a missing file")]
    BrokenLink,
    /// The file, or the link to it, leads out of the worktree (C4a, SCP-02).
    #[error("the file is outside the worktree")]
    Outside,
    /// The link no longer leads to the external file the editing was allowed for (C4b, SCU-02).
    #[error("the link now points to another file")]
    Repointed,
    /// The folder or the temporary file is not the one that was listed (ESC-02).
    #[error("the file or its folder is not the one that was listed")]
    Replaced,
    /// The same, or the system refused the removal, and an entry of the folder was left with a new
    /// name, which the text gives; it is never offered for removal (ESC-02, Unix).
    #[error("{0}")]
    Left(String),
    #[error("the file is read-only")]
    ReadOnly,
    #[error("the file belongs to another user")]
    ForeignOwner,
    /// The file system of the path has no verified atomic rename (SAV-11, TD-22).
    #[error("writes are disabled on this file system ({0})")]
    UnreliableFs(String),
    /// The file system can neither link nor rename a file without the risk of replacing another
    /// one, so a new file cannot be created there (ATM-02). Carries why the link failed.
    #[error("this file system cannot create a file without risking another one ({0})")]
    NoExclusiveCreate(String),
    /// The disk is not what the caller loaded (CNF-02, CNF-03). `disk` is `None` when the file
    /// does not exist.
    #[error("the file changed on disk")]
    Conflict { disk: Option<Fingerprint> },
    /// Another process holds the file open without allowing the replacement (SAV-08, Windows).
    #[error("the file is in use by another program")]
    InUse,
    #[error("{step}: {message}")]
    Io { step: Step, message: String },
}

impl WriteError {
    /// Stable code for the UI (DEB-02).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Refused(_) => "write_refused",
            Self::BrokenLink => "write_broken_link",
            Self::Outside => "write_outside_worktree",
            Self::Repointed => "write_external_changed",
            Self::Replaced => "write_replaced",
            Self::Left(_) => "write_left",
            Self::ReadOnly => "write_read_only",
            Self::ForeignOwner => "write_foreign_owner",
            Self::UnreliableFs(_) => "write_unreliable_fs",
            Self::NoExclusiveCreate(_) => "write_no_exclusive_create",
            Self::Conflict { .. } => "write_conflict",
            Self::InUse => "write_in_use",
            Self::Io { .. } => "write_io",
        }
    }
}

/// Steps of the pipeline, named in errors and used by the failure-injection tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Resolve,
    CreateTemp,
    WriteTemp,
    Permissions,
    SyncTemp,
    Rename,
    /// Giving a new file its name (template, conflict copy, re-creation).
    CreateNew,
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Step::Resolve => "resolving the file",
            Step::CreateTemp => "creating the temporary file",
            Step::WriteTemp => "writing the temporary file",
            Step::Permissions => "copying the permissions",
            Step::SyncTemp => "flushing the temporary file to disk",
            Step::Rename => "replacing the file",
            Step::CreateNew => "creating the new file",
        })
    }
}

/// Where the caller can stop a write (T13 fills them with the fingerprint checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    /// Before the temporary file exists (first check, CNF-03).
    BeforeTemp,
    /// After the temporary file is on disk, right before the rename (second check, CNF-03).
    BeforeRename,
}

/// A check run at both checkpoints, with the path that will be replaced.
pub trait Guard {
    fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError>;

    /// The fingerprint of what is at `target` now, for the payload of a conflict, read only the
    /// way this guard allows (SCP-05). `None` when it is missing or may not be read; the default
    /// reads nothing.
    fn disk(&self, _target: &Path) -> Option<Fingerprint> {
        None
    }
}

/// No check: used by tests of the bare pipeline.
pub struct NoGuard;
impl Guard for NoGuard {
    fn check(&self, _: Checkpoint, _: &Path) -> Result<(), WriteError> {
        Ok(())
    }
}

/// The file operations of the pipeline. The real one is [`RealFs`]; tests inject failures.
pub(crate) trait Fs {
    fn create_new(&self, path: &Path) -> std::io::Result<File>;
    fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()>;
    fn set_permissions(&self, path: &Path, perm: fs::Permissions) -> std::io::Result<()>;
    fn sync(&self, file: &File) -> std::io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    /// Creates `to` as a second name of `from`; fails if `to` exists (no-overwrite create).
    fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    /// Renames `from` to `to` in one step, only if `to` does not exist (ATM-02). `AlreadyExists`
    /// when it does, `Unsupported` when the system or the file system has no such rename.
    fn rename_new(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        rename_new(from, to)
    }
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()>;
    /// Whether `ours` (just created by this process) and `theirs` have the same owner.
    fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool>;
    /// The kind of file system holding `path` (SAV-11).
    fn fs_class(&self, path: &Path) -> FsClass {
        crate::fs_kind::classify(path)
    }
    /// Whether `e`, returned by `rename`, means another program holds the file (SAV-08).
    fn in_use(&self, e: &std::io::Error) -> bool {
        in_use(e)
    }
    /// The wait between two attempts to replace a file another program holds (SAV-08). Tests
    /// replace it to act "during the wait" without a clock (RTY-05).
    fn pause(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

pub(crate) struct RealFs;

impl Fs for RealFs {
    fn create_new(&self, path: &Path) -> std::io::Result<File> {
        OpenOptions::new().write(true).create_new(true).open(path)
    }
    fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
        file.write_all(bytes)
    }
    fn set_permissions(&self, path: &Path, perm: fs::Permissions) -> std::io::Result<()> {
        fs::set_permissions(path, perm)
    }
    fn sync(&self, file: &File) -> std::io::Result<()> {
        file.sync_all()
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        fs::rename(from, to)
    }
    fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        fs::hard_link(from, to)
    }
    #[cfg(unix)]
    fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
        File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    fn sync_dir(&self, _dir: &Path) -> std::io::Result<()> {
        // No folder handle to flush without FFI; NTFS journals the rename (design, step 8).
        Ok(())
    }
    #[cfg(unix)]
    fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::metadata(ours)?.uid() == fs::metadata(theirs)?.uid())
    }
    #[cfg(not(unix))]
    fn same_owner(&self, _ours: &Path, _theirs: &Path) -> std::io::Result<bool> {
        Ok(true)
    }
}

/// The rename that never replaces: `renameat2(RENAME_NOREPLACE)` on Linux, `renameatx_np`
/// (`RENAME_EXCL`) on macOS. The kernel answers `EINVAL` when the file system lacks it. A
/// relative path is taken from the open folder `dir`.
#[cfg(any(target_os = "linux", target_vendor = "apple"))]
pub(crate) fn rename_new_in(
    dir: impl std::os::fd::AsFd,
    from: &Path,
    to: &Path,
) -> std::io::Result<()> {
    use rustix::fs::{RenameFlags, renameat_with};
    use rustix::io::Errno;
    renameat_with(&dir, from, &dir, to, RenameFlags::NOREPLACE).map_err(|e| {
        let missing = [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP];
        if missing.contains(&e) {
            std::io::ErrorKind::Unsupported.into()
        } else {
            e.into()
        }
    })
}

/// `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING`, which `std` does not offer, through the
/// safe wrapper of `tempfile` (no `unsafe` here, TD-07).
#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    // Both names are in one folder, taken in the `\\?\` form: the call accepts a long path only so.
    let folder = from.parent().and_then(|d| fs::canonicalize(d).ok());
    let long = |p: &Path| match (&folder, p.file_name()) {
        (Some(d), Some(name)) => d.join(name),
        _ => p.to_path_buf(),
    };
    let mut tmp = tempfile::TempPath::try_from_path(long(from))?;
    // The pipeline removes its temporary file, and needs it to try again (SAV-08).
    tmp.disable_cleanup(true);
    tmp.persist_noclobber(long(to)).map_err(|e| e.error)
}

/// The other Unix systems have no such rename.
#[cfg(all(unix, not(any(target_os = "linux", target_vendor = "apple"))))]
pub(crate) fn rename_new_in(_: impl std::os::fd::AsFd, _: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_new_in(rustix::fs::CWD, from, to)
}

/// Prefix and suffix of the temporary files of the pipeline:
/// `.<name>.quire-<pid>-<counter>.tmp`, hidden so the watcher and the file list skip them.
pub fn temp_name(name: &str, pid: u32, counter: u64) -> String {
    format!(".{name}.quire-{pid}-{counter}.tmp")
}

/// The `<name>` of [`temp_name`] for an entry that [`Dir::remove`] renames before it removes it.
pub(crate) const SET_APART: &str = "removing";

/// A name of [`temp_name`]: a temporary file left by a crash between the write and the rename
/// (SAV-10), or an entry that a removal set apart ([`is_set_apart`]).
pub fn is_quire_temp(name: &str) -> bool {
    temp_base(name).is_some()
}

/// The name [`Dir::remove`] gives an entry before it removes it. Found in a folder, it was left by
/// a removal that stopped halfway, and may be a file of the person that had taken the place of the
/// temporary one: it is never removed by Quire (ESC-02).
///
/// Letters are compared without case, as some file systems do. The temporary file of a save into a
/// file called exactly `removing` has the same name, and is treated the same way: nothing tells
/// the two apart.
pub fn is_set_apart(name: &str) -> bool {
    temp_base(&name.to_ascii_lowercase()) == Some(SET_APART)
}

/// The `<name>` of a name of [`temp_name`].
fn temp_base(name: &str) -> Option<&str> {
    let rest = name.strip_prefix('.')?.strip_suffix(".tmp")?;
    let pos = rest.rfind(".quire-")?;
    let (base, tail) = (&rest[..pos], &rest[pos + ".quire-".len()..]);
    let mut parts = tail.split('-');
    let numeric =
        |p: Option<&str>| p.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    (!base.is_empty() && numeric(parts.next()) && numeric(parts.next()) && parts.next().is_none())
        .then_some(base)
}

/// A temporary file left in a spec folder, or what an interrupted removal left there with a name
/// of one, as it was listed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct OrphanTemp {
    pub name: String,
    /// Says which file this is, and in which folder; sent back to remove it ([`Dir::token`]).
    /// `None`: it may be a file of the person ([`is_set_apart`]). It is only shown, and
    /// [`remove_orphan_temp`] refuses it.
    pub token: Option<String>,
}

/// Temporary files of the pipeline left in `dir`, a spec folder of `worktree` (SAV-10). Never
/// removed by the app on its own. A folder that leads out of the worktree is refused before it is
/// listed (ESC-02). A file the file system cannot identify is not offered: it could not be told
/// from another one on the click.
///
/// What an interrupted removal set apart ([`is_set_apart`]) is listed too, whatever it is, always
/// without a token: only the person can say if it is theirs.
pub fn orphan_temps(worktree: &Path, dir: &Path) -> Result<Vec<OrphanTemp>, ScopeError> {
    let dir = Dir::open(worktree, dir)?;
    let mut out = Vec::new();
    for (name, kind) in dir.entries()? {
        let Some(text) = name.to_str().filter(|n| is_quire_temp(n)) else {
            continue;
        };
        let mut push = |token| {
            out.push(OrphanTemp {
                name: text.to_owned(),
                token,
            });
        };
        if is_set_apart(text) {
            push(None);
            continue;
        }
        if kind != Kind::File {
            continue;
        }
        match dir.token(&name) {
            Ok(Some(token)) => push(Some(token)),
            Ok(None) => {}
            // Gone since the listing: the save finished.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
}

/// Removes one orphan temporary file, on an explicit click (SAV-10). Only a name of the
/// pipeline's temporary files is accepted, and only while the folder and the file are still the
/// ones [`orphan_temps`] listed with `token` (ESC-02): the folder is opened and proven again, and
/// the removal goes through the open folder, as [`Dir::remove`] says. What an earlier removal set
/// apart is refused, with any token.
pub fn remove_orphan_temp(
    worktree: &Path,
    dir: &Path,
    name: &str,
    token: &str,
) -> Result<(), WriteError> {
    if !is_quire_temp(name) || name.contains(['/', '\\']) {
        return Err(WriteError::Refused(format!(
            "{name} is not a temporary file of Quire"
        )));
    }
    let io = |message: String| WriteError::Io {
        step: Step::Resolve,
        message,
    };
    let dir = Dir::open(worktree, dir).map_err(|e| match e {
        ScopeError::Outside => WriteError::Outside,
        ScopeError::Broken => WriteError::BrokenLink,
        ScopeError::Changed => WriteError::Replaced,
        e => io(e.to_string()),
    })?;
    dir.remove(std::ffi::OsStr::new(name), token)
        .map_err(|e| match e {
            RemoveError::Changed => WriteError::Replaced,
            e @ RemoveError::SetApart => WriteError::Refused(e.to_string()),
            e @ RemoveError::Left { .. } => WriteError::Left(e.to_string()),
            e @ (RemoveError::Unsupported | RemoveError::Io(_)) => io(e.to_string()),
        })
}

/// The path a write command may replace, or why not (SAV-09): one plain name, a Markdown
/// file, not one of the JSONL logs, not a temporary file, and listed in the spec folder.
pub fn editable_path(
    spec_dir: &Path,
    name: &str,
    listed: &[String],
) -> Result<PathBuf, WriteError> {
    let refuse = |why: &str| Err(WriteError::Refused(format!("{name}: {why}")));
    let mut components = Path::new(name).components();
    let single = matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    );
    if !single || name.contains(['/', '\\']) {
        return refuse("not a file name of the spec folder");
    }
    let lower = name.to_ascii_lowercase();
    if lower == "gates.jsonl" || lower == "lessons.jsonl" || lower.ends_with(".jsonl") {
        return refuse("gates.jsonl and lessons.jsonl are read-only");
    }
    if !lower.ends_with(".md") {
        return refuse("only Markdown files are editable");
    }
    if is_quire_temp(name) {
        return refuse("temporary file");
    }
    if !listed.iter().any(|l| l == name) {
        return refuse("not listed in the spec folder");
    }
    Ok(spec_dir.join(name))
}

/// What `save` expects to find, besides the checks of the guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// The file exists (or is a link to one): replace it.
    Existing,
    /// The file must not exist: create it (conflict copy, CNF-08; confirmed re-creation, CNF-07).
    Absent,
    /// Create the file or replace it: a path the user chose in a save dialog that already
    /// asked about overwriting (export, EXP-04).
    Replace,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Follows a symbolic link to the file that receives the content (SAV-05).
fn resolve(target: &Path, expect: Expect) -> Result<PathBuf, WriteError> {
    match fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_symlink() => fs::canonicalize(target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                WriteError::BrokenLink
            } else {
                WriteError::Io {
                    step: Step::Resolve,
                    message: e.to_string(),
                }
            }
        }),
        Ok(m) if m.is_dir() => Err(WriteError::Refused(format!(
            "{} is a folder",
            target.display()
        ))),
        Ok(_) => Ok(target.to_path_buf()),
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && matches!(expect, Expect::Absent | Expect::Replace) =>
        {
            Ok(target.to_path_buf())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(WriteError::Conflict { disk: None })
        }
        Err(e) => Err(WriteError::Io {
            step: Step::Resolve,
            message: e.to_string(),
        }),
    }
}

/// Writes `bytes` to `target` through the pipeline. Returns the fingerprint of what was
/// written (computed from the bytes, without reading the disk again).
pub fn save(
    target: &Path,
    bytes: &[u8],
    expect: Expect,
    guard: &dyn Guard,
) -> Result<Fingerprint, WriteError> {
    save_with(&RealFs, target, bytes, expect, guard)
}

/// `save` with the file operations given; the failure-injection tests use it.
pub(crate) fn save_with(
    fs_ops: &dyn Fs,
    target: &Path,
    bytes: &[u8],
    expect: Expect,
    guard: &dyn Guard,
) -> Result<Fingerprint, WriteError> {
    // 1. The file that receives the content.
    let dest = resolve(target, expect)?;
    let dir = dest
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| WriteError::Refused(format!("{} has no folder", dest.display())))?;
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| WriteError::Refused(format!("{} has no file name", dest.display())))?;

    // 2. File system class (SAV-11) and permissions of the original.
    let class = fs_ops.fs_class(&dest);
    if !crate::fs_kind::writable(class) {
        return Err(WriteError::UnreliableFs(class.as_str().to_owned()));
    }
    let original = match fs::metadata(&dest) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(WriteError::Io {
                step: Step::Resolve,
                message: e.to_string(),
            });
        }
    };
    if let Some(m) = &original {
        if expect == Expect::Absent {
            return Err(WriteError::Conflict {
                disk: guard.disk(&dest),
            });
        }
        if m.permissions().readonly() {
            return Err(WriteError::ReadOnly);
        }
    }

    // 3. First check.
    guard.check(Checkpoint::BeforeTemp, &dest)?;

    // 4. Hidden temporary file in the same folder.
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(temp_name(&name, std::process::id(), counter));
    let file = fs_ops.create_new(&tmp).map_err(|e| WriteError::Io {
        step: Step::CreateTemp,
        message: e.to_string(),
    })?;
    // From here on, any failure removes the temporary file of this call (SAV-02).
    if let Err(e) = fill_and_place(
        fs_ops,
        file,
        &tmp,
        &dest,
        bytes,
        original.as_ref(),
        expect,
        guard,
    ) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // 8. Durability of the rename. The content is already in place: a failure here is not
    // reported as a failed save (the caller would think the file is unchanged).
    let _ = fs_ops.sync_dir(dir);
    // 9. The new base for the caller.
    Ok(Fingerprint::of_bytes(bytes))
}

/// Steps 5 to 7: content, permissions, flush, second check, replace (or create).
#[allow(clippy::too_many_arguments)]
fn fill_and_place(
    fs_ops: &dyn Fs,
    mut file: File,
    tmp: &Path,
    dest: &Path,
    bytes: &[u8],
    original: Option<&fs::Metadata>,
    expect: Expect,
    guard: &dyn Guard,
) -> Result<(), WriteError> {
    if original.is_some()
        && !fs_ops.same_owner(tmp, dest).map_err(|e| WriteError::Io {
            step: Step::Resolve,
            message: e.to_string(),
        })?
    {
        return Err(WriteError::ForeignOwner);
    }
    // 5. Content, permissions of the original, flush to disk.
    fs_ops
        .write_all(&mut file, bytes)
        .map_err(|e| WriteError::Io {
            step: Step::WriteTemp,
            message: e.to_string(),
        })?;
    if let Some(m) = original {
        fs_ops
            .set_permissions(tmp, m.permissions())
            .map_err(|e| WriteError::Io {
                step: Step::Permissions,
                message: e.to_string(),
            })?;
    }
    fs_ops.sync(&file).map_err(|e| WriteError::Io {
        step: Step::SyncTemp,
        message: e.to_string(),
    })?;
    // Closed before the rename: Windows refuses to move a file some handles keep open.
    drop(file);
    // 6 and 7. Second check, then replace, or create without ever replacing. Both are tried
    // again while another program holds the file (Windows, SAV-08), with the check again before
    // every attempt (RTY-04).
    retry_in_use(fs_ops, || {
        guard.check(Checkpoint::BeforeRename, dest)?;
        match expect {
            Expect::Existing | Expect::Replace => replace(fs_ops, tmp, dest),
            Expect::Absent => create_new_name(fs_ops, tmp, dest, guard),
        }
    })
}

fn replace(fs_ops: &dyn Fs, tmp: &Path, dest: &Path) -> Result<(), WriteError> {
    fs_ops.rename(tmp, dest).map_err(|e| {
        if fs_ops.in_use(&e) {
            WriteError::InUse
        } else {
            WriteError::Io {
                step: Step::Rename,
                message: e.to_string(),
            }
        }
    })
}

/// Gives the whole temporary file the name `dest` only if `dest` does not exist (ATM-01: the one
/// way a template, a conflict copy and a re-creation become a file). A hard link fails
/// atomically when the name is taken. Where links are not available (FAT/exFAT, some network
/// mounts, or not allowed), a rename that never replaces does the same. Where that does not
/// exist either, nothing is created (`NoExclusiveCreate`, ATM-02): writing into `dest` would
/// show a partial file to readers and leave one after a crash.
fn create_new_name(
    fs_ops: &dyn Fs,
    tmp: &Path,
    dest: &Path,
    guard: &dyn Guard,
) -> Result<(), WriteError> {
    use std::io::ErrorKind::{AlreadyExists, Unsupported};
    let taken = || WriteError::Conflict {
        disk: guard.disk(dest),
    };
    let no_link = match fs_ops.hard_link(tmp, dest) {
        Ok(()) => {
            // The content now has its final name; the temporary name goes away.
            let _ = fs::remove_file(tmp);
            return Ok(());
        }
        Err(e) if e.kind() == AlreadyExists => return Err(taken()),
        Err(e) => e,
    };
    match fs_ops.rename_new(tmp, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == AlreadyExists => Err(taken()),
        Err(e) if e.kind() == Unsupported => {
            Err(WriteError::NoExclusiveCreate(no_link.to_string()))
        }
        Err(e) if fs_ops.in_use(&e) => Err(WriteError::InUse),
        Err(e) => Err(WriteError::Io {
            step: Step::CreateNew,
            message: e.to_string(),
        }),
    }
}

/// Where a guard reads the file it compares (C4a, SCP-05): never by name, always the file a scope
/// reader opened and verified, so a link pointed out of the worktree (or away from the chosen
/// destination) between the check and the read is refused and none of its bytes are hashed.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// A file of the worktree, through [`crate::scope::open_checked`].
    Worktree(&'a Path),
    /// The external file the user allowed editing for, through [`crate::scope::open_chosen`]
    /// (C4b, SCU-02): the open file must still be that destination.
    Chosen {
        worktree: &'a Path,
        origin: &'a Path,
        destination: &'a crate::scope::Destination,
    },
}

impl Source<'_> {
    /// The fingerprint of `target` now, `None` when it does not exist. A refused read is the
    /// error a save reports for it: `Outside`, `BrokenLink`, `Repointed`, `InUse` for a file
    /// another program holds (RTY-03), otherwise `Io`.
    pub fn fingerprint(&self, target: &Path) -> Result<Option<Fingerprint>, WriteError> {
        use crate::scope::{ExternalError, ScopeError};
        let io = |e: std::io::Error| {
            if in_use(&e) {
                WriteError::InUse
            } else {
                WriteError::Io {
                    step: Step::Resolve,
                    message: e.to_string(),
                }
            }
        };
        match *self {
            Source::Worktree(worktree) => {
                Fingerprint::of_checked(worktree, target).map_err(|e| match e {
                    ScopeError::Outside => WriteError::Outside,
                    ScopeError::Broken => WriteError::BrokenLink,
                    ScopeError::Io(e) => io(e),
                    // `Missing` is `Ok(None)`; `Changed` kept moving while it was opened; a
                    // folder, pipe, socket or device is refused before it is opened, as a
                    // folder already failed to read here.
                    e @ (ScopeError::Missing
                    | ScopeError::Changed
                    | ScopeError::NotAFile
                    | ScopeError::NotAFolder) => WriteError::Io {
                        step: Step::Resolve,
                        message: e.to_string(),
                    },
                })
            }
            Source::Chosen {
                worktree,
                origin,
                destination,
            } => {
                if destination.path != target {
                    return Err(WriteError::Repointed);
                }
                match crate::scope::open_chosen(worktree, origin, destination) {
                    Ok(mut file) => Fingerprint::of_file(&mut file).map(Some).map_err(io),
                    Err(ExternalError::Missing) => Ok(None),
                    Err(ExternalError::Broken) => Err(WriteError::BrokenLink),
                    Err(
                        ExternalError::Repointed
                        | ExternalError::NotExternal
                        | ExternalError::NotAFile,
                    ) => Err(WriteError::Repointed),
                    Err(ExternalError::Io(e)) => Err(io(e)),
                }
            }
        }
    }
}

/// The conflict check of both checkpoints (CNF-03, TD-13): the disk must still hold exactly the
/// content the caller loaded, compared by size and hash of the raw bytes, never by `mtime`.
/// The bytes come from the file `source` opened and verified, never from a second open by name
/// (SCP-05). A file another program holds so that it cannot even be read is reported as `InUse`,
/// so the retry of the replacement waits for it instead of failing (RTY-03).
pub struct Unchanged<'a> {
    pub base: Fingerprint,
    pub source: Source<'a>,
}

impl Guard for Unchanged<'_> {
    fn check(&self, _at: Checkpoint, target: &Path) -> Result<(), WriteError> {
        match self.source.fingerprint(target)? {
            Some(disk) if disk == self.base => Ok(()),
            disk => Err(WriteError::Conflict { disk }),
        }
    }

    fn disk(&self, target: &Path) -> Option<Fingerprint> {
        self.source.fingerprint(target).ok().flatten()
    }
}

/// Refuses a write whose destination does not lie inside `worktree`, at both checkpoints, then
/// runs `inner` (C4a, SCP-05). A file that does not exist yet takes the scope of its folder.
pub struct Within<'a> {
    pub worktree: &'a Path,
    pub inner: &'a dyn Guard,
}

impl Guard for Within<'_> {
    fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
        let probe = if fs::symlink_metadata(target).is_ok() {
            target
        } else {
            target.parent().unwrap_or(target)
        };
        match crate::scope::check(self.worktree, probe) {
            Scope::Inside(_) => self.inner.check(at, target),
            Scope::Outside => Err(WriteError::Outside),
            Scope::Broken => Err(WriteError::BrokenLink),
            Scope::Missing => Err(WriteError::Conflict { disk: None }),
        }
    }

    fn disk(&self, target: &Path) -> Option<Fingerprint> {
        Source::Worktree(self.worktree)
            .fingerprint(target)
            .ok()
            .flatten()
    }
}

/// Saves over a file of the worktree `worktree` the caller loaded with fingerprint `base`
/// (CNF-02, CNF-03).
pub fn save_over(
    worktree: &Path,
    target: &Path,
    bytes: &[u8],
    base: &Fingerprint,
) -> Result<Fingerprint, WriteError> {
    let inner = Unchanged {
        base: *base,
        source: Source::Worktree(worktree),
    };
    save(
        target,
        bytes,
        Expect::Existing,
        &Within {
            worktree,
            inner: &inner,
        },
    )
}

/// Allows a write to the file out of the worktree that the link `origin` leads to, only while it
/// still leads to `destination`, the file the editing was allowed for (C4b, SCU-02): checked at
/// both checkpoints, then runs `inner`.
pub struct Chosen<'a> {
    pub worktree: &'a Path,
    pub origin: &'a Path,
    pub destination: &'a crate::scope::Destination,
    pub inner: &'a dyn Guard,
}

impl Guard for Chosen<'_> {
    fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
        use crate::scope::ExternalError;
        match crate::scope::destination(self.worktree, self.origin) {
            Ok(now) if now == *self.destination && now.path == target => {
                self.inner.check(at, target)
            }
            Ok(_) | Err(ExternalError::NotExternal | ExternalError::NotAFile) => {
                Err(WriteError::Repointed)
            }
            Err(ExternalError::Broken) => Err(WriteError::BrokenLink),
            Err(ExternalError::Missing | ExternalError::Repointed) => {
                Err(WriteError::Conflict { disk: None })
            }
            Err(ExternalError::Io(e)) => Err(WriteError::Io {
                step: Step::Resolve,
                message: e.to_string(),
            }),
        }
    }

    fn disk(&self, target: &Path) -> Option<Fingerprint> {
        self.source().fingerprint(target).ok().flatten()
    }
}

impl<'a> Chosen<'a> {
    /// The reader of the chosen destination.
    fn source(&self) -> Source<'a> {
        Source::Chosen {
            worktree: self.worktree,
            origin: self.origin,
            destination: self.destination,
        }
    }
}

/// Saves over the external file the link `origin` leads to, the caller loaded with `base`,
/// only while the link leads to `destination` (C4b, SCU-02). The link stays a link: the content
/// goes to its target, as for any link (SAV-05).
pub fn save_over_chosen(
    worktree: &Path,
    origin: &Path,
    bytes: &[u8],
    base: &Fingerprint,
    destination: &crate::scope::Destination,
) -> Result<Fingerprint, WriteError> {
    let inner = Unchanged {
        base: *base,
        source: Source::Chosen {
            worktree,
            origin,
            destination,
        },
    };
    save(
        origin,
        bytes,
        Expect::Existing,
        &Chosen {
            worktree,
            origin,
            destination,
            inner: &inner,
        },
    )
}

/// Creates a file of the worktree `worktree` that must not exist (conflict copy, confirmed
/// re-creation); never replaces.
pub fn save_new(worktree: &Path, target: &Path, bytes: &[u8]) -> Result<Fingerprint, WriteError> {
    save_new_with(&RealFs, worktree, target, bytes)
}

pub(crate) fn save_new_with(
    fs_ops: &dyn Fs,
    worktree: &Path,
    target: &Path,
    bytes: &[u8],
) -> Result<Fingerprint, WriteError> {
    save_with(
        fs_ops,
        target,
        bytes,
        Expect::Absent,
        &Within {
            worktree,
            inner: &NoGuard,
        },
    )
}

/// Writes an export to the path the user chose in the save dialog (EXP-04, TD-33): created or
/// replaced atomically (temporary file in the same folder, flush, rename), with the file system
/// rules of TD-22. A failure leaves the previous file, if any, as it was.
pub fn save_export(target: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    save(target, bytes, Expect::Replace, &NoGuard).map(|_| ())
}

/// `<stem>.conflito-<stamp>.md`, then `-2`, `-3`… (CNF-08). `stamp` is the local time the UI
/// gives, `AAAAMMDD-HHMMSS`.
pub fn conflict_copy_name(name: &str, stamp: &str, n: u32) -> Result<String, WriteError> {
    let valid = stamp.len() == 15
        && stamp.as_bytes()[8] == b'-'
        && stamp
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 8 || b.is_ascii_digit());
    if !valid {
        return Err(WriteError::Refused(format!("bad time stamp {stamp:?}")));
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    Ok(if n <= 1 {
        format!("{stem}.conflito-{stamp}{ext}")
    } else {
        format!("{stem}.conflito-{stamp}-{n}{ext}")
    })
}

/// Writes `bytes` as a new conflict copy of `name` in `dir`, with the first free name; never
/// over an existing file. Returns the name used and the fingerprint written.
pub fn save_conflict_copy(
    worktree: &Path,
    dir: &Path,
    name: &str,
    bytes: &[u8],
    stamp: &str,
) -> Result<(String, Fingerprint), WriteError> {
    save_conflict_copy_with(&RealFs, worktree, dir, name, bytes, stamp)
}

fn save_conflict_copy_with(
    fs_ops: &dyn Fs,
    worktree: &Path,
    dir: &Path,
    name: &str,
    bytes: &[u8],
    stamp: &str,
) -> Result<(String, Fingerprint), WriteError> {
    for n in 1..=99 {
        let candidate = conflict_copy_name(name, stamp, n)?;
        match save_new_with(fs_ops, worktree, &dir.join(&candidate), bytes) {
            Ok(fp) => return Ok((candidate, fp)),
            Err(WriteError::Conflict { .. }) => continue,
            Err(e) => return Err(e),
        }
    }
    Err(WriteError::Refused(format!(
        "no free name for a conflict copy of {name}"
    )))
}

/// Total wait for a file held by another program before giving up (SAV-08).
const IN_USE_WAIT: Duration = Duration::from_secs(1);
/// The first pause between two attempts; each next one doubles, up to `MAX_PAUSE`.
const FIRST_PAUSE: Duration = Duration::from_millis(10);
const MAX_PAUSE: Duration = Duration::from_millis(200);

fn in_use(e: &std::io::Error) -> bool {
    // ERROR_ACCESS_DENIED (5) and ERROR_SHARING_VIOLATION (32) while another handle has the
    // file open without FILE_SHARE_DELETE; ERROR_LOCK_VIOLATION (33).
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Runs `attempt` (steps 6 and 7: the second check of the guard, then the rename or the
/// creation) and, while another program holds the file (SAV-08), runs all of it again after a
/// pause. So the disk is checked immediately before **each** attempt (C3, RTY-04): an edit that
/// lands while Quire waits is a conflict and stays on disk (RTY-01); a release without one ends
/// in exactly one rename (RTY-02); a file still held after `IN_USE_WAIT` of pauses is `InUse`
/// (RTY-03). A guard that cannot read the held file answers `InUse` too, and the attempt waits
/// like a refused rename: Quire never renames without a check that passed.
///
/// The wait is the sum of the pauses, not a clock, so the number of attempts is fixed and the
/// tests that replace [`Fs::pause`] are deterministic (RTY-05).
///
/// Residual window of a replacement: nothing stops another writer between the check that passed
/// and the rename right after it; that change is replaced. The window is one fingerprint read
/// plus one rename call, and the module documentation explains why it cannot be closed. A
/// creation has no such window: its last step fails when the name is taken.
fn retry_in_use(
    fs_ops: &dyn Fs,
    mut attempt: impl FnMut() -> Result<(), WriteError>,
) -> Result<(), WriteError> {
    let mut waited = Duration::ZERO;
    let mut pause = FIRST_PAUSE;
    loop {
        match attempt() {
            Err(WriteError::InUse) if waited < IN_USE_WAIT => {}
            done => return done,
        }
        fs_ops.pause(pause);
        waited += pause;
        pause = (pause * 2).min(MAX_PAUSE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic pseudo-random bytes for the property tests (no extra dependency).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    #[test]
    fn decode_then_encode_gives_back_every_byte() {
        // The 8 combinations of BOM, line ending and final newline (SAV-03).
        for bom in [false, true] {
            for crlf in [false, true] {
                for final_nl in [false, true] {
                    let eol = if crlf { "\r\n" } else { "\n" };
                    let mut text = format!("# Título{eol}{eol}ação çãõ — linha{eol}- [ ] T1: x");
                    if final_nl {
                        text.push_str(eol);
                    }
                    let mut bytes = if bom { BOM.to_vec() } else { vec![] };
                    bytes.extend_from_slice(text.as_bytes());
                    let (shown, fmt) = decode(&bytes).unwrap();
                    assert!(!shown.contains('\r'));
                    assert_eq!(fmt.bom, bom);
                    assert_eq!(fmt.eol, if crlf { Eol::Crlf } else { Eol::Lf });
                    assert_eq!(fmt.final_newline, final_nl);
                    assert!(!fmt.mixed);
                    assert_eq!(
                        encode(&shown, &fmt),
                        bytes,
                        "bom={bom} crlf={crlf} nl={final_nl}"
                    );
                }
            }
        }
    }

    #[test]
    fn mixed_line_endings_are_flagged_and_normalized_to_the_most_used() {
        let (text, fmt) = decode(b"a\r\nb\r\nc\nd").unwrap();
        assert!(fmt.mixed);
        assert_eq!(fmt.eol, Eol::Crlf);
        assert_eq!(encode(&text, &fmt), b"a\r\nb\r\nc\r\nd");
        // Tie: the first line ending of the file wins.
        assert_eq!(decode(b"a\nb\r\n").unwrap().1.eol, Eol::Lf);
        assert_eq!(decode(b"a\r\nb\n").unwrap().1.eol, Eol::Crlf);
        // A lone CR also counts as mixed (the editor would turn it into a line break).
        let (text, fmt) = decode(b"a\rb\n").unwrap();
        assert!(fmt.mixed);
        assert_eq!(text, "a\nb\n");
        assert!(!decode(b"").unwrap().1.mixed);
    }

    #[test]
    fn non_text_and_large_files_are_not_editable() {
        assert_eq!(decode(b"\xff\xfe a"), Err(NotEditable::NotUtf8));
        assert_eq!(decode(b"abc\0def"), Err(NotEditable::Binary));
        assert_eq!(
            decode(&vec![b'a'; EDIT_LIMIT_BYTES + 1]),
            Err(NotEditable::TooLarge)
        );
        assert!(decode(&vec![b'a'; EDIT_LIMIT_BYTES]).is_ok());
    }

    #[test]
    fn property_decode_encode_round_trips_random_texts() {
        // Random sequences of text, accents, CR, LF, CRLF and an optional BOM: without mixed
        // line endings the bytes come back identical; with them, only line endings change.
        let pieces: [&[u8]; 9] = [
            b"abc",
            "ação ".as_bytes(),
            "ç€𝄞".as_bytes(),
            b" ",
            b"- [x] T1",
            b"\n",
            b"\r\n",
            b"\r",
            b"#",
        ];
        let mut rng = Rng(0x0123_4567_89ab_cdef);
        for case in 0..3_000 {
            let mut bytes = if rng.next().is_multiple_of(4) {
                BOM.to_vec()
            } else {
                vec![]
            };
            let n = rng.next() % 40;
            for _ in 0..n {
                bytes.extend_from_slice(pieces[(rng.next() % pieces.len() as u64) as usize]);
            }
            let (text, fmt) = decode(&bytes).unwrap();
            let back = encode(&text, &fmt);
            if fmt.mixed {
                let norm = |b: &[u8]| {
                    String::from_utf8_lossy(b)
                        .replace("\r\n", "\n")
                        .replace('\r', "\n")
                };
                assert_eq!(norm(&back), norm(&bytes), "case {case}");
                assert_eq!(back.starts_with(BOM), bytes.starts_with(BOM), "case {case}");
            } else {
                assert_eq!(
                    back,
                    bytes,
                    "case {case}: {:?}",
                    String::from_utf8_lossy(&bytes)
                );
            }
        }
    }

    #[test]
    fn temp_names_are_recognized_and_nothing_else() {
        let name = temp_name("spec.md", 1234, 7);
        assert_eq!(name, ".spec.md.quire-1234-7.tmp");
        assert!(is_quire_temp(&name));
        for other in [
            "spec.md",
            ".spec.md.tmp",
            ".spec.md.quire-12.tmp",
            ".spec.md.quire-a-1.tmp",
            ".quire-1-2.tmp",
            "spec.md.quire-1-2.tmp",
            ".spec.md.quire-1-2-3.tmp",
        ] {
            assert!(!is_quire_temp(other), "{other}");
            assert!(!is_set_apart(other), "{other}");
        }
        // What a removal sets apart is told from the temporary files of a save.
        for apart in [".removing.quire-1-2.tmp", ".REMOVING.quire-1-2.tmp"] {
            assert!(is_quire_temp(apart) && is_set_apart(apart), "{apart}");
        }
        for save in [
            name.as_str(),
            ".removing.md.quire-1-2.tmp",
            ".x.removing.quire-1-2.tmp",
        ] {
            assert!(is_quire_temp(save) && !is_set_apart(save), "{save}");
        }
    }

    #[test]
    fn only_listed_markdown_files_of_the_folder_are_writable() {
        let dir = Path::new("spec-dir");
        let listed: Vec<String> = [
            "spec.md",
            "tasks.md",
            "gates.jsonl",
            "notes.txt",
            "Notes.MD",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(
            editable_path(dir, "spec.md", &listed),
            Ok(dir.join("spec.md"))
        );
        assert!(editable_path(dir, "Notes.MD", &listed).is_ok());
        for bad in [
            "gates.jsonl",
            "lessons.jsonl",
            "notes.txt",
            "../x.md",
            "a/b.md",
            "a\\b.md",
            "..",
            ".",
            "",
            "missing.md",
            ".spec.md.quire-1-2.tmp",
        ] {
            assert!(
                matches!(
                    editable_path(dir, bad, &listed),
                    Err(WriteError::Refused(_))
                ),
                "{bad}"
            );
        }
    }

    // ---------------------------------------------------------------- pipeline on disk

    fn tmpdir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect()
    }

    #[test]
    fn save_replaces_the_content_and_leaves_no_temp() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"old").unwrap();
        let fp = save(&f, b"new content", Expect::Existing, &NoGuard).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"new content");
        assert_eq!(fp, Fingerprint::of(&f).unwrap().unwrap());
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn a_large_file_is_saved_whole() {
        let d = tmpdir();
        let f = d.path().join("big.md");
        let big: Vec<u8> = (0..EDIT_LIMIT_BYTES)
            .map(|i| b"abcdefgh\n"[i % 9])
            .collect();
        fs::write(&f, b"x").unwrap();
        save(&f, &big, Expect::Existing, &NoGuard).unwrap();
        assert_eq!(fs::read(&f).unwrap(), big);
    }

    #[test]
    fn create_only_when_absent_and_never_over_an_existing_file() {
        let d = tmpdir();
        let f = d.path().join("copy.md");
        save(&f, b"first", Expect::Absent, &NoGuard).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"first");
        // The fingerprint of the conflict is read through the scope reader of the guard.
        let within = Within {
            worktree: d.path(),
            inner: &NoGuard,
        };
        assert_eq!(
            save(&f, b"second", Expect::Absent, &within),
            Err(WriteError::Conflict {
                disk: Some(Fingerprint::of_bytes(b"first"))
            })
        );
        assert_eq!(fs::read(&f).unwrap(), b"first");
        // Replacing a file that vanished is a conflict, not a silent re-creation (CNF-07).
        let gone = d.path().join("gone.md");
        assert_eq!(
            save(&gone, b"x", Expect::Existing, &NoGuard),
            Err(WriteError::Conflict { disk: None })
        );
        assert!(!gone.exists());
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn read_only_files_are_refused_and_untouched() {
        let d = tmpdir();
        let f = d.path().join("ro.md");
        fs::write(&f, b"keep").unwrap();
        let mut p = fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&f, p).unwrap();
        assert_eq!(
            save(&f, b"new", Expect::Existing, &NoGuard),
            Err(WriteError::ReadOnly)
        );
        assert_eq!(fs::read(&f).unwrap(), b"keep");
        assert!(leftovers(d.path()).is_empty());
        let mut p = fs::metadata(&f).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        fs::set_permissions(&f, p).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unix_mode_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir();
        for mode in [0o600, 0o644, 0o755, 0o640] {
            let f = d.path().join(format!("m{mode:o}.md"));
            fs::write(&f, b"x").unwrap();
            fs::set_permissions(&f, fs::Permissions::from_mode(mode)).unwrap();
            save(&f, b"y", Expect::Existing, &NoGuard).unwrap();
            assert_eq!(
                fs::metadata(&f).unwrap().permissions().mode() & 0o777,
                mode,
                "{mode:o}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_stays_a_link_and_its_target_gets_the_content() {
        let d = tmpdir();
        let real_dir = d.path().join("real");
        fs::create_dir(&real_dir).unwrap();
        let real = real_dir.join("spec.md");
        fs::write(&real, b"old").unwrap();
        let link = d.path().join("spec.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        save(&link, b"new", Expect::Existing, &NoGuard).unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&real).unwrap(), b"new");
        // The temporary file was made next to the target, and is gone.
        assert!(leftovers(&real_dir).is_empty() && leftovers(d.path()).is_empty());

        let broken = d.path().join("broken.md");
        std::os::unix::fs::symlink(d.path().join("nowhere.md"), &broken).unwrap();
        assert_eq!(
            save(&broken, b"x", Expect::Existing, &NoGuard),
            Err(WriteError::BrokenLink)
        );
        assert!(
            fs::symlink_metadata(&broken)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn checkpoints_run_in_order_and_can_stop_the_write() {
        struct Stop(Checkpoint, std::cell::RefCell<Vec<Checkpoint>>);
        impl Guard for Stop {
            fn check(&self, at: Checkpoint, _: &Path) -> Result<(), WriteError> {
                self.1.borrow_mut().push(at);
                if at == self.0 {
                    Err(WriteError::Conflict { disk: None })
                } else {
                    Ok(())
                }
            }
        }
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"agent").unwrap();
        for at in [Checkpoint::BeforeTemp, Checkpoint::BeforeRename] {
            let g = Stop(at, Default::default());
            assert!(matches!(
                save(&f, b"mine", Expect::Existing, &g),
                Err(WriteError::Conflict { .. })
            ));
            assert_eq!(fs::read(&f).unwrap(), b"agent");
            assert!(leftovers(d.path()).is_empty(), "{at:?}");
        }
        let all = Stop(Checkpoint::BeforeTemp, Default::default());
        let _ = save(&f, b"mine", Expect::Existing, &all);
        assert_eq!(*all.1.borrow(), vec![Checkpoint::BeforeTemp]);
    }

    /// Fails one step of the pipeline; everything else is the real file system.
    struct Failing(Step);
    impl Fs for Failing {
        fn create_new(&self, path: &Path) -> std::io::Result<File> {
            if self.0 == Step::CreateTemp {
                return Err(std::io::Error::other("injected: no space left"));
            }
            RealFs.create_new(path)
        }
        fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
            if self.0 == Step::WriteTemp {
                // Half of the bytes reach the temporary file, then the disk is full.
                file.write_all(&bytes[..bytes.len() / 2])?;
                return Err(std::io::Error::other("injected: disk full"));
            }
            RealFs.write_all(file, bytes)
        }
        fn set_permissions(&self, path: &Path, perm: fs::Permissions) -> std::io::Result<()> {
            if self.0 == Step::Permissions {
                return Err(std::io::Error::other("injected: permission"));
            }
            RealFs.set_permissions(path, perm)
        }
        fn sync(&self, file: &File) -> std::io::Result<()> {
            if self.0 == Step::SyncTemp {
                return Err(std::io::Error::other("injected: I/O error on fsync"));
            }
            RealFs.sync(file)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            if self.0 == Step::Rename {
                return Err(std::io::Error::other("injected: rename failed"));
            }
            RealFs.rename(from, to)
        }
        fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            if self.0 == Step::Rename {
                return Err(std::io::Error::other("injected: link failed"));
            }
            RealFs.hard_link(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            RealFs.sync_dir(dir)
        }
        fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
            if self.0 == Step::Resolve {
                return Ok(false);
            }
            RealFs.same_owner(ours, theirs)
        }
    }

    /// The real file system, seen as another class (SAV-11).
    struct OnClass(FsClass);
    impl Fs for OnClass {
        fn create_new(&self, path: &Path) -> std::io::Result<File> {
            RealFs.create_new(path)
        }
        fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
            RealFs.write_all(file, bytes)
        }
        fn set_permissions(&self, path: &Path, perm: fs::Permissions) -> std::io::Result<()> {
            RealFs.set_permissions(path, perm)
        }
        fn sync(&self, file: &File) -> std::io::Result<()> {
            RealFs.sync(file)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            RealFs.rename(from, to)
        }
        fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            RealFs.hard_link(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            RealFs.sync_dir(dir)
        }
        fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
            RealFs.same_owner(ours, theirs)
        }
        fn fs_class(&self, _: &Path) -> FsClass {
            self.0
        }
    }

    #[test]
    fn an_export_is_created_or_replaced_atomically() {
        // EXP-04: a new file, then the same path again; no temporary file is left.
        let d = tmpdir();
        let f = d.path().join("ACME-142-tokens.html");
        save_export(&f, b"<!doctype html>one").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"<!doctype html>one");
        save_export(&f, b"<!doctype html>two").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"<!doctype html>two");
        assert!(leftovers(d.path()).is_empty());
        // A failure at any step keeps the previous export and leaves nothing behind.
        for step in [
            Step::CreateTemp,
            Step::WriteTemp,
            Step::SyncTemp,
            Step::Rename,
        ] {
            let r = save_with(&Failing(step), &f, b"broken", Expect::Replace, &NoGuard);
            assert!(matches!(r, Err(WriteError::Io { .. })), "{step:?}: {r:?}");
            assert_eq!(fs::read(&f).unwrap(), b"<!doctype html>two", "{step:?}");
            assert!(leftovers(d.path()).is_empty(), "{step:?}");
        }
        // Nor does a failure create a file that did not exist.
        let new = d.path().join("new.html");
        let r = save_with(
            &Failing(Step::WriteTemp),
            &new,
            b"x",
            Expect::Replace,
            &NoGuard,
        );
        assert!(r.is_err());
        assert!(!new.exists());
        // A destination on an unverified file system is refused before anything is written.
        for class in [FsClass::WslUnc, FsClass::DrvFs, FsClass::NineP] {
            let r = save_with(&OnClass(class), &f, b"x", Expect::Replace, &NoGuard);
            assert_eq!(r, Err(WriteError::UnreliableFs(class.as_str().to_owned())));
        }
        assert_eq!(fs::read(&f).unwrap(), b"<!doctype html>two");
        // A folder is never replaced.
        assert!(matches!(
            save_export(d.path(), b"x"),
            Err(WriteError::Refused(_))
        ));
    }

    #[test]
    fn writes_on_unverified_file_systems_are_refused_by_the_core() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"keep").unwrap();
        for class in [FsClass::WslUnc, FsClass::DrvFs, FsClass::NineP] {
            for expect in [Expect::Existing, Expect::Absent] {
                let target = if expect == Expect::Absent {
                    d.path().join("copy.md")
                } else {
                    f.clone()
                };
                let r = save_with(&OnClass(class), &target, b"new", expect, &NoGuard);
                assert_eq!(
                    r,
                    Err(WriteError::UnreliableFs(class.as_str().to_owned())),
                    "{class:?}"
                );
            }
        }
        assert_eq!(fs::read(&f).unwrap(), b"keep");
        assert!(!d.path().join("copy.md").exists());
        assert!(leftovers(d.path()).is_empty());
        save_with(
            &OnClass(FsClass::Local),
            &f,
            b"new",
            Expect::Existing,
            &NoGuard,
        )
        .unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"new");
    }

    #[test]
    fn a_failure_at_any_step_keeps_the_original_and_removes_the_temp() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        let original = "# original\r\nação\r\n".as_bytes();
        for step in [
            Step::CreateTemp,
            Step::WriteTemp,
            Step::Permissions,
            Step::SyncTemp,
            Step::Rename,
            Step::Resolve,
        ] {
            fs::write(&f, original).unwrap();
            let r = save_with(
                &Failing(step),
                &f,
                b"replacement that must never land",
                Expect::Existing,
                &NoGuard,
            );
            match step {
                Step::Resolve => assert_eq!(r, Err(WriteError::ForeignOwner)),
                _ => assert!(
                    matches!(&r, Err(WriteError::Io { step: s, .. }) if *s == step),
                    "{step:?}: {r:?}"
                ),
            }
            assert_eq!(fs::read(&f).unwrap(), original, "{step:?}");
            assert!(leftovers(d.path()).is_empty(), "{step:?}");
        }
    }

    /// One operation of a creation, as [`Creation`] sees it.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Op {
        Create,
        Write,
        Sync,
        Link,
        RenameNew,
        SyncDir,
    }

    /// Which ways of giving a new file its name the file system has (ATM-02).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Ways {
        Link,
        /// No hard links (FAT, exFAT, some network mounts): only the rename that never replaces.
        Rename,
        Neither,
    }

    /// The real file system with only some [`Ways`]. It logs each operation and looks at `dest`,
    /// as a reader would, at numbered points: before and after every step and in the middle of
    /// every write.
    struct Creation<'a> {
        dest: PathBuf,
        ways: Ways,
        /// Another program creates `dest` with these bytes right before that operation.
        race: Option<(Op, &'static [u8])>,
        /// That operation fails; a write fails with half of the bytes written.
        fail: Option<Op>,
        /// How many times the rename is refused as "in use".
        held: std::cell::Cell<usize>,
        at_point: Box<dyn Fn(usize) + 'a>,
        log: std::cell::RefCell<Vec<Op>>,
        seen: std::cell::RefCell<Vec<Option<Vec<u8>>>>,
    }
    impl Creation<'_> {
        fn new(dest: &Path, ways: Ways) -> Self {
            Self {
                dest: dest.to_path_buf(),
                ways,
                race: None,
                fail: None,
                held: std::cell::Cell::new(0),
                at_point: Box::new(|_| {}),
                log: Default::default(),
                seen: Default::default(),
            }
        }
        fn point(&self) {
            self.seen.borrow_mut().push(fs::read(&self.dest).ok());
            let n = self.seen.borrow().len();
            (self.at_point)(n);
        }
        fn step<T>(&self, op: Op, run: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
            if let Some((_, theirs)) = self.race.filter(|(at, _)| *at == op)
                && !self.dest.exists()
            {
                fs::write(&self.dest, theirs)?;
            }
            self.log.borrow_mut().push(op);
            self.point();
            if self.fail == Some(op) {
                return Err(std::io::Error::other("injected: the disk failed"));
            }
            let done = run();
            self.point();
            done
        }
        /// What a reader saw: nothing, or all of `whole`, and never a part of it.
        #[track_caller]
        fn assert_absent_or_whole(&self, whole: &[u8]) {
            for (i, seen) in self.seen.borrow().iter().enumerate() {
                assert!(
                    seen.as_deref().is_none_or(|b| b == whole),
                    "{:?}, point {}: a reader saw {:?}",
                    self.ways,
                    i + 1,
                    seen.as_deref().map(String::from_utf8_lossy)
                );
            }
        }
    }
    impl Fs for Creation<'_> {
        fn create_new(&self, path: &Path) -> std::io::Result<File> {
            self.step(Op::Create, || RealFs.create_new(path))
        }
        fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
            let (first, rest) = bytes.split_at(bytes.len() / 2);
            if self.fail == Some(Op::Write) {
                file.write_all(first)?;
            }
            self.step(Op::Write, || {
                file.write_all(first)?;
                self.point();
                file.write_all(rest)
            })
        }
        fn set_permissions(&self, _: &Path, _: fs::Permissions) -> std::io::Result<()> {
            panic!("a new file has no permissions to copy");
        }
        fn sync(&self, file: &File) -> std::io::Result<()> {
            self.step(Op::Sync, || RealFs.sync(file))
        }
        fn rename(&self, _: &Path, _: &Path) -> std::io::Result<()> {
            panic!("creating a new file must never rename over a name");
        }
        fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.step(Op::Link, || match self.ways {
                Ways::Link => RealFs.hard_link(from, to),
                // What Linux answers on FAT.
                _ => Err(std::io::ErrorKind::PermissionDenied.into()),
            })
        }
        fn rename_new(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.step(Op::RenameNew, || {
                if self.held.get() > 0 {
                    self.held.set(self.held.get() - 1);
                    return Err(std::io::Error::other(InjectedInUse));
                }
                match self.ways {
                    Ways::Neither => Err(std::io::ErrorKind::Unsupported.into()),
                    _ => RealFs.rename_new(from, to),
                }
            })
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            self.step(Op::SyncDir, || RealFs.sync_dir(dir))
        }
        fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
            RealFs.same_owner(ours, theirs)
        }
        fn fs_class(&self, _: &Path) -> FsClass {
            FsClass::Local
        }
        fn in_use(&self, e: &std::io::Error) -> bool {
            e.get_ref().is_some_and(|i| i.is::<InjectedInUse>()) || in_use(e)
        }
        fn pause(&self, _: Duration) {}
    }

    const STAMP: &str = "20261116-120000";

    /// The three creations of the app (ATM-01): how each one is called, the name it gives and
    /// the bytes it writes in a spec folder.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Case {
        Template,
        ConflictCopy,
        Recreation,
    }
    impl Case {
        const ALL: [Case; 3] = [Case::Template, Case::ConflictCopy, Case::Recreation];

        fn name(self) -> &'static str {
            match self {
                Case::Template => "validation.md",
                Case::ConflictCopy => "spec.conflito-20261116-120000.md",
                Case::Recreation => "spec.md",
            }
        }
        fn bytes(self) -> Vec<u8> {
            match self {
                Case::Template => {
                    let preset = crate::preset::Preset::sdd();
                    crate::template::render(&preset.templates["validation.md"], "ACME-1", "Tokens")
                        .into_bytes()
                }
                _ => "# ACME-1 — Tokens\n\nação\n".as_bytes().to_vec(),
            }
        }
        /// Returns the name created.
        fn run(self, fs_ops: &dyn Fs, dir: &Path) -> Result<String, WriteError> {
            match self {
                Case::Template => crate::template::create_missing_with(
                    fs_ops,
                    dir,
                    dir,
                    &crate::preset::Preset::sdd(),
                    self.name(),
                    "ACME-1",
                    "Tokens",
                )
                .map(|_| self.name().to_owned()),
                Case::ConflictCopy => {
                    save_conflict_copy_with(fs_ops, dir, dir, "spec.md", &self.bytes(), STAMP)
                        .map(|(name, _)| name)
                }
                Case::Recreation => {
                    save_new_with(fs_ops, dir, &dir.join(self.name()), &self.bytes())
                        .map(|_| self.name().to_owned())
                }
            }
        }
    }

    #[test]
    fn atm01_template_conflict_copy_and_recreation_share_one_creation_path() {
        use Op::{Create, Link, RenameNew, Sync, SyncDir, Write};
        for (ways, steps) in [
            (Ways::Link, &[Create, Write, Sync, Link, SyncDir][..]),
            (
                Ways::Rename,
                &[Create, Write, Sync, Link, RenameNew, SyncDir],
            ),
        ] {
            for case in Case::ALL {
                let d = tmpdir();
                let dest = d.path().join(case.name());
                let fs_ops = Creation::new(&dest, ways);
                assert_eq!(case.run(&fs_ops, d.path()).as_deref(), Ok(case.name()));
                assert_eq!(fs::read(&dest).unwrap(), case.bytes(), "{case:?}");
                assert_eq!(*fs_ops.log.borrow(), steps, "{case:?} {ways:?}");
                assert!(leftovers(d.path()).is_empty());
            }
        }
    }

    #[test]
    fn atm02_a_reader_sees_no_file_or_the_whole_file_with_or_without_hard_links() {
        for ways in [Ways::Link, Ways::Rename] {
            for case in Case::ALL {
                let d = tmpdir();
                let dest = d.path().join(case.name());
                let fs_ops = Creation::new(&dest, ways);
                case.run(&fs_ops, d.path()).unwrap();
                fs_ops.assert_absent_or_whole(&case.bytes());
                assert_eq!(fs::read(&dest).unwrap(), case.bytes());
            }
        }
    }

    #[test]
    fn atm02_without_links_nor_the_rename_the_creation_is_refused_and_leaves_nothing() {
        for case in Case::ALL {
            let d = tmpdir();
            let dest = d.path().join(case.name());
            let fs_ops = Creation::new(&dest, Ways::Neither);
            let e = case.run(&fs_ops, d.path()).unwrap_err();
            assert!(matches!(e, WriteError::NoExclusiveCreate(_)), "{e:?}");
            assert_eq!(e.code(), "write_no_exclusive_create");
            // The name never existed, not even for a moment, and the folder is as it was.
            assert!(fs_ops.seen.borrow().iter().all(Option::is_none), "{case:?}");
            assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0, "{case:?}");
        }
    }

    #[test]
    fn atm02_a_failure_in_the_middle_never_creates_the_name() {
        for (ways, fail, step) in [
            (Ways::Link, Op::Create, Step::CreateTemp),
            (Ways::Link, Op::Write, Step::WriteTemp),
            (Ways::Link, Op::Sync, Step::SyncTemp),
            (Ways::Rename, Op::Write, Step::WriteTemp),
            (Ways::Rename, Op::Sync, Step::SyncTemp),
            (Ways::Rename, Op::RenameNew, Step::CreateNew),
        ] {
            for case in Case::ALL {
                let d = tmpdir();
                let dest = d.path().join(case.name());
                let mut fs_ops = Creation::new(&dest, ways);
                fs_ops.fail = Some(fail);
                let r = case.run(&fs_ops, d.path());
                assert!(
                    matches!(&r, Err(WriteError::Io { step: s, .. }) if *s == step),
                    "{case:?} {ways:?} {fail:?}: {r:?}"
                );
                assert!(fs_ops.seen.borrow().iter().all(Option::is_none), "{fail:?}");
                assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0, "{fail:?}");
            }
        }
    }

    #[test]
    fn atm02_a_new_file_held_by_another_program_is_tried_again() {
        // Windows: a scanner that opens the temporary file refuses its rename for a moment.
        let d = tmpdir();
        let dest = d.path().join("spec.md");
        let fs_ops = Creation::new(&dest, Ways::Rename);
        fs_ops.held.set(2);
        Case::Recreation.run(&fs_ops, d.path()).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), Case::Recreation.bytes());
        // Held for good: reported as in use, with nothing created.
        fs::remove_file(&dest).unwrap();
        fs_ops.held.set(usize::MAX);
        let r = Case::Recreation.run(&fs_ops, d.path());
        assert_eq!(r, Err(WriteError::InUse));
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }

    #[test]
    fn atm03_a_second_author_that_comes_first_keeps_its_bytes() {
        const THEIRS: &[u8] = b"\xEF\xBB\xBF# from the agent\r\n\xff no newline";
        for (ways, at) in [
            (Ways::Link, Op::Link),
            (Ways::Rename, Op::Link),
            (Ways::Rename, Op::RenameNew),
            (Ways::Neither, Op::Link),
        ] {
            for case in Case::ALL {
                let d = tmpdir();
                let dest = d.path().join(case.name());
                let mut fs_ops = Creation::new(&dest, ways);
                fs_ops.race = Some((at, THEIRS));
                let r = case.run(&fs_ops, d.path());
                match case {
                    _ if ways == Ways::Neither => {
                        assert!(matches!(r, Err(WriteError::NoExclusiveCreate(_))), "{r:?}");
                    }
                    // The conflict copy moves on to the next free name.
                    Case::ConflictCopy => {
                        let next = conflict_copy_name("spec.md", STAMP, 2).unwrap();
                        assert_eq!(fs::read(d.path().join(&next)).unwrap(), case.bytes());
                        assert_eq!(r, Ok(next));
                    }
                    _ => assert_eq!(
                        r,
                        Err(WriteError::Conflict {
                            disk: Some(Fingerprint::of_bytes(THEIRS))
                        })
                    ),
                }
                assert_eq!(fs::read(&dest).unwrap(), THEIRS, "{case:?} {ways:?} {at:?}");
                fs_ops.assert_absent_or_whole(THEIRS);
                assert!(leftovers(d.path()).is_empty());
            }
        }
    }

    #[test]
    fn atm03_of_authors_at_the_same_time_one_wins_with_its_whole_content() {
        const AUTHORS: u8 = 4;
        // Larger than one write of any file system, so a partial file would show.
        let content = |author: u8| vec![b'a' + author; 300_000];
        let whole = |b: &[u8]| (0..AUTHORS).any(|a| b == content(a));
        for ways in [Ways::Link, Ways::Rename] {
            for _ in 0..20 {
                let d = tmpdir();
                let dest = d.path().join("spec.md");
                let start = std::sync::Barrier::new(usize::from(AUTHORS) + 1);
                let done = std::sync::atomic::AtomicBool::new(false);
                let results: Vec<_> = std::thread::scope(|s| {
                    let reader = s.spawn(|| {
                        start.wait();
                        while !done.load(Ordering::Acquire) {
                            if let Ok(b) = fs::read(&dest) {
                                assert!(whole(&b), "{ways:?}: a reader saw {} bytes", b.len());
                            }
                        }
                    });
                    let authors: Vec<_> = (0..AUTHORS)
                        .map(|a| {
                            let (dest, start) = (&dest, &start);
                            s.spawn(move || {
                                let fs_ops = Creation::new(dest, ways);
                                start.wait();
                                save_with(&fs_ops, dest, &content(a), Expect::Absent, &NoGuard)
                            })
                        })
                        .collect();
                    let results = authors.into_iter().map(|t| t.join().unwrap()).collect();
                    done.store(true, Ordering::Release);
                    reader.join().unwrap();
                    results
                });
                let winners: Vec<_> = results.iter().flatten().collect();
                assert_eq!(winners.len(), 1, "{ways:?}: {results:?}");
                let disk = fs::read(&dest).unwrap();
                assert_eq!(Fingerprint::of_bytes(&disk), *winners[0]);
                for r in &results {
                    assert!(
                        matches!(r, Ok(_) | Err(WriteError::Conflict { .. })),
                        "{r:?}"
                    );
                }
            }
        }
    }

    const KILL_DIR: &str = "QUIRE_TEST_CREATE_DIR";
    const KILL_WAYS: &str = "QUIRE_TEST_CREATE_WAYS";
    const KILL_POINT: &str = "QUIRE_TEST_CREATE_POINT";
    const REACHED: &str = "quire-test: point reached";

    /// Runs only as the child of `atm04_…`: creates `spec.md` and, at the point asked for, waits
    /// to be killed.
    #[test]
    #[ignore]
    fn atm04_child() {
        let Some(dir) = std::env::var_os(KILL_DIR).map(PathBuf::from) else {
            return;
        };
        let ways = match std::env::var(KILL_WAYS).unwrap().as_str() {
            "Link" => Ways::Link,
            _ => Ways::Rename,
        };
        let stop: usize = std::env::var(KILL_POINT).unwrap().parse().unwrap();
        let mut fs_ops = Creation::new(&dir.join("spec.md"), ways);
        fs_ops.at_point = Box::new(move |n| {
            if n == stop {
                println!("{REACHED}");
                std::thread::sleep(Duration::from_secs(60));
                std::process::exit(1);
            }
        });
        Case::Recreation.run(&fs_ops, &dir).unwrap();
    }

    /// A child process killed at every point of a creation, one after the other (ATM-04): no
    /// cleanup code runs, as in a crash.
    #[test]
    fn atm04_a_creation_killed_at_any_point_leaves_no_file_or_the_whole_file() {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let whole = Case::Recreation.bytes();
        for ways in [Ways::Link, Ways::Rename] {
            let (mut absent, mut complete) = (0, 0);
            for point in 1.. {
                let d = tmpdir();
                let mut child = Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--ignored",
                        "--exact",
                        "write::tests::atm04_child",
                        "--nocapture",
                        "--test-threads=1",
                    ])
                    .env(KILL_DIR, d.path())
                    .env(KILL_WAYS, format!("{ways:?}"))
                    .env(KILL_POINT, point.to_string())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                let reached = std::io::BufReader::new(child.stdout.take().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .any(|l| l.contains(REACHED));
                let _ = child.kill();
                let status = child.wait().unwrap();
                let dest = d.path().join("spec.md");
                let disk = fs::read(&dest).ok();
                assert!(
                    disk.as_ref().is_none_or(|b| *b == whole),
                    "{ways:?}, killed at point {point}: {:?}",
                    disk.as_deref().map(String::from_utf8_lossy)
                );
                if !reached {
                    // Past the last point: the child finished by itself.
                    assert!(status.success() && disk.is_some(), "{status:?}");
                    break;
                }
                // What is left is a temporary file the app knows and offers to remove (SAV-10);
                // removing it does not touch the new file, and the name can still be created.
                for tmp in orphan_temps(d.path(), d.path()).unwrap() {
                    let token = tmp.token.as_deref().unwrap();
                    remove_orphan_temp(d.path(), d.path(), &tmp.name, token).unwrap();
                }
                if disk.is_some() {
                    complete += 1;
                } else {
                    absent += 1;
                    save_new(d.path(), &dest, &whole).unwrap();
                }
                assert_eq!(fs::read(&dest).unwrap(), whole);
                assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
            }
            assert!(absent >= 8 && complete >= 2, "{absent} {complete}");
        }
    }

    #[test]
    fn rename_new_gives_the_name_and_never_replaces() {
        let d = tmpdir();
        // Longer than the 260 characters a Windows call takes without the `\\?\` form.
        let deep = d.path().join("a".repeat(120)).join("b".repeat(120));
        for dir in [d.path(), &deep] {
            fs::create_dir_all(dir).unwrap();
            let (from, to) = (dir.join(temp_name("spec.md", 1, 1)), dir.join("spec.md"));
            fs::write(&from, b"mine").unwrap();
            RealFs.rename_new(&from, &to).unwrap();
            assert!(!from.exists());
            assert_eq!(fs::read(&to).unwrap(), b"mine");
            fs::write(&from, b"second").unwrap();
            let e = RealFs.rename_new(&from, &to).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{e:?}");
            // Both files stay as they were: the pipeline removes its own.
            assert_eq!(fs::read(&to).unwrap(), b"mine");
            assert_eq!(fs::read(&from).unwrap(), b"second");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_has_the_usual_mode_however_it_gets_its_name() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode();
        let plain = d.path().join("plain.md");
        fs::write(&plain, b"x").unwrap();
        for ways in [Ways::Link, Ways::Rename] {
            let f = d.path().join(format!("{ways:?}.md"));
            save_with(&Creation::new(&f, ways), &f, b"x", Expect::Absent, &NoGuard).unwrap();
            assert_eq!(mode(&f), mode(&plain), "{ways:?}");
        }
    }

    #[test]
    fn orphan_temps_are_listed_and_removed_only_by_name() {
        let d = tmpdir();
        let orphan = temp_name("spec.md", 99, 1);
        fs::write(d.path().join("spec.md"), b"x").unwrap();
        fs::write(d.path().join(&orphan), b"partial").unwrap();
        fs::write(d.path().join(".other.tmp"), b"not ours").unwrap();
        fs::create_dir(d.path().join(temp_name("folder.md", 99, 1))).unwrap();
        let listed = orphan_temps(d.path(), d.path()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, orphan);
        let token = listed[0].token.as_deref().unwrap();
        let remove = |name: &str| remove_orphan_temp(d.path(), d.path(), name, token);
        for name in ["spec.md", "../.spec.md.quire-1-1.tmp"] {
            assert!(matches!(remove(name), Err(WriteError::Refused(_))));
        }
        remove(&orphan).unwrap();
        assert!(orphan_temps(d.path(), d.path()).unwrap().is_empty());
        assert!(d.path().join("spec.md").exists() && d.path().join(".other.tmp").exists());
    }

    /// ESC-02: what took the place of the temporary file after its check is put back, or is named
    /// by the error; a crash in between leaves a name that is listed, and only listed.
    #[cfg(unix)]
    #[test]
    fn esc_02_a_file_that_takes_the_place_of_a_temporary_is_never_removed() {
        use crate::scope::swap_hook;
        for taken_again in [false, true] {
            let d = tmpdir();
            let orphan = d.path().join(temp_name("spec.md", 99, 1));
            fs::write(&orphan, b"partial").unwrap();
            let listed = orphan_temps(d.path(), d.path()).unwrap().remove(0);
            let (at, kept) = (orphan.clone(), d.path().join("kept"));
            let hook = swap_hook::install(move |path, n| match n {
                1 => {
                    fs::rename(&at, &kept).unwrap();
                    fs::write(&at, b"of the user").unwrap();
                }
                2 => {
                    // What a crash here would leave: the notice lists every file named so.
                    let name = path.file_name().unwrap().to_str().unwrap();
                    assert!(path.is_file() && is_set_apart(name), "{name}");
                    if taken_again {
                        fs::write(&at, b"another").unwrap();
                    }
                }
                _ => {}
            });
            let token = listed.token.as_deref().unwrap();
            let r = remove_orphan_temp(d.path(), d.path(), &listed.name, token);
            drop(hook);
            let e = r.unwrap_err();
            let user = if taken_again {
                assert_eq!(e.code(), "write_left");
                assert_eq!(fs::read(&orphan).unwrap(), b"another");
                let mut left = orphan_temps(d.path(), d.path()).unwrap();
                left.retain(|t| t.name != listed.name);
                assert!(e.to_string().contains(&left[0].name), "{e}");
                d.path().join(&left[0].name)
            } else {
                assert_eq!(e, WriteError::Replaced);
                assert_eq!(e.code(), "write_replaced");
                orphan
            };
            assert_eq!(fs::read(user).unwrap(), b"of the user");
            assert_eq!(fs::read(d.path().join("kept")).unwrap(), b"partial");
        }
    }

    /// The token an entry of `dir` has, whatever its name: what a listing that offered it gave.
    fn token_of(dir: &Path, name: &str) -> String {
        let dir = Dir::open(dir, dir).unwrap();
        dir.token(name.as_ref()).unwrap().unwrap()
    }

    /// `name` is listed without a token, and is refused, whole, with the token it would have.
    fn only_recoverable(dir: &Path, name: &str, bytes: &[u8]) {
        for _ in 0..2 {
            let listed = orphan_temps(dir, dir).unwrap();
            let item = listed.iter().find(|t| t.name == name).expect("listed");
            assert_eq!(item.token, None, "{name}");
            let r = remove_orphan_temp(dir, dir, name, &token_of(dir, name));
            assert!(matches!(r, Err(WriteError::Refused(_))), "{name}: {r:?}");
            assert_eq!(fs::read(dir.join(name)).unwrap(), bytes, "{name}");
        }
    }

    /// ESC-02: a file of the person that was set apart and could not be put back is listed again,
    /// never offered for removal, and the core refuses to remove it.
    #[cfg(unix)]
    #[test]
    fn esc_02_a_file_that_could_not_be_put_back_is_only_recoverable() {
        let d = tmpdir();
        let user = b"of the user\r\n\0\xff".as_slice();
        let orphan = d.path().join(temp_name("spec.md", 99, 1));
        fs::write(&orphan, b"partial").unwrap();
        let listed = orphan_temps(d.path(), d.path()).unwrap().remove(0);
        let at = orphan.clone();
        let hook = crate::scope::swap_hook::install(move |_, n| match n {
            1 => fs::write(&at, user).unwrap(),
            2 => fs::write(&at, b"another").unwrap(),
            _ => {}
        });
        let token = listed.token.unwrap();
        let r = remove_orphan_temp(d.path(), d.path(), &listed.name, &token);
        drop(hook);
        assert!(matches!(r, Err(WriteError::Left(_))), "{r:?}");

        let all = orphan_temps(d.path(), d.path()).unwrap();
        assert_eq!(all.len(), 2, "{all:?}");
        let apart = all.iter().find(|t| t.name != listed.name).unwrap();
        only_recoverable(d.path(), &apart.name, user);

        // The temporary file beside it is still offered, and goes alone.
        let token = token_of(d.path(), &listed.name);
        remove_orphan_temp(d.path(), d.path(), &listed.name, &token).unwrap();
        assert!(!orphan.exists());
        only_recoverable(d.path(), &apart.name, user);
    }

    /// ESC-02: the app stopped in the middle of a removal, here or on another system: the name is
    /// already in the folder. A folder or link of that name, which has no token, is listed too.
    #[test]
    fn esc_02_what_a_crash_left_set_apart_is_only_recoverable() {
        let d = tmpdir();
        let apart = ".removing.quire-4294967295-18446744073709551615.tmp";
        fs::write(d.path().join(apart), b"of the user").unwrap();
        let folder = ".removing.quire-1-2.tmp";
        fs::create_dir(d.path().join(folder)).unwrap();
        // Temporary files of a save, one of them of a file that is called `removing.md`.
        let saves = [".removing.md.quire-1-2.tmp", ".spec.md.quire-1-2.tmp"];
        for name in saves {
            fs::write(d.path().join(name), b"partial").unwrap();
        }
        only_recoverable(d.path(), apart, b"of the user");
        for listed in orphan_temps(d.path(), d.path()).unwrap() {
            let save = saves.contains(&listed.name.as_str());
            assert_eq!(listed.token.is_some(), save, "{listed:?}");
            if let Some(token) = listed.token {
                remove_orphan_temp(d.path(), d.path(), &listed.name, &token).unwrap();
            }
        }
        let mut left: Vec<_> = orphan_temps(d.path(), d.path()).unwrap();
        left.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = left.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, [folder, apart]);
        assert!(saves.iter().all(|name| !d.path().join(name).exists()));
        assert!(d.path().join(folder).is_dir());
    }

    // ---------------------------------------------------------------- conflicts (T13)

    /// Writes as an agent would at one checkpoint, then lets `Unchanged` check.
    struct AgentAt<'a>(Checkpoint, &'static [u8], Unchanged<'a>);
    impl Guard for AgentAt<'_> {
        fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
            if at == self.0 {
                fs::write(target, self.1).unwrap();
            }
            self.2.check(at, target)
        }
    }

    #[test]
    fn an_outside_write_before_the_save_is_a_conflict_and_survives() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"loaded").unwrap();
        let base = Fingerprint::of(&f).unwrap().unwrap();
        fs::write(&f, b"agent wrote this").unwrap();
        let r = save_over(d.path(), &f, b"mine", &base);
        assert!(
            matches!(&r, Err(WriteError::Conflict { disk: Some(d) }) if *d == Fingerprint::of_bytes(b"agent wrote this")),
            "{r:?}"
        );
        assert_eq!(fs::read(&f).unwrap(), b"agent wrote this");
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn an_outside_write_between_the_temp_and_the_rename_is_caught() {
        for at in [Checkpoint::BeforeTemp, Checkpoint::BeforeRename] {
            let d = tmpdir();
            let f = d.path().join("spec.md");
            fs::write(&f, b"loaded").unwrap();
            let base = Fingerprint::of(&f).unwrap().unwrap();
            let r = save(
                &f,
                b"mine",
                Expect::Existing,
                &AgentAt(
                    at,
                    b"agent",
                    Unchanged {
                        base,
                        source: Source::Worktree(d.path()),
                    },
                ),
            );
            assert!(
                matches!(r, Err(WriteError::Conflict { .. })),
                "{at:?}: {r:?}"
            );
            assert_eq!(fs::read(&f).unwrap(), b"agent", "{at:?}");
            assert!(leftovers(d.path()).is_empty(), "{at:?}");
        }
    }

    #[test]
    fn same_mtime_with_other_content_is_a_conflict_and_the_reverse_is_not() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"aaaa").unwrap();
        let base = Fingerprint::of(&f).unwrap().unwrap();
        let mtime = fs::metadata(&f).unwrap().modified().unwrap();
        // Same size, same mtime, other bytes (a tool that preserves mtime).
        fs::write(&f, b"bbbb").unwrap();
        File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), mtime);
        assert!(matches!(
            save_over(d.path(), &f, b"mine", &base),
            Err(WriteError::Conflict { .. })
        ));
        assert_eq!(fs::read(&f).unwrap(), b"bbbb");
        // Same bytes, new mtime (touch): not a conflict.
        fs::write(&f, b"aaaa").unwrap();
        let later = mtime + Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let new = save_over(d.path(), &f, b"mine", &base).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"mine");
        assert_eq!(new, Fingerprint::of_bytes(b"mine"));
    }

    #[test]
    fn the_returned_fingerprint_is_the_next_base() {
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"v1").unwrap();
        let b1 = Fingerprint::of(&f).unwrap().unwrap();
        let b2 = save_over(d.path(), &f, b"v2", &b1).unwrap();
        let b3 = save_over(d.path(), &f, b"v3", &b2).unwrap();
        assert_eq!(Fingerprint::of(&f).unwrap(), Some(b3));
        // The old base no longer matches.
        assert!(matches!(
            save_over(d.path(), &f, b"v4", &b1),
            Err(WriteError::Conflict { .. })
        ));
    }

    #[test]
    fn conflict_copies_take_a_free_name_and_never_overwrite() {
        let d = tmpdir();
        fs::write(d.path().join("spec.md"), b"disk").unwrap();
        let stamp = "20261116-143005";
        let (n1, _) =
            save_conflict_copy(d.path(), d.path(), "spec.md", b"buffer 1", stamp).unwrap();
        assert_eq!(n1, "spec.conflito-20261116-143005.md");
        let (n2, _) =
            save_conflict_copy(d.path(), d.path(), "spec.md", b"buffer 2", stamp).unwrap();
        assert_eq!(n2, "spec.conflito-20261116-143005-2.md");
        // A file someone else created with the next name is kept.
        fs::write(
            d.path().join("spec.conflito-20261116-143005-3.md"),
            b"theirs",
        )
        .unwrap();
        let (n4, _) =
            save_conflict_copy(d.path(), d.path(), "spec.md", b"buffer 3", stamp).unwrap();
        assert_eq!(n4, "spec.conflito-20261116-143005-4.md");
        assert_eq!(fs::read(d.path().join(&n1)).unwrap(), b"buffer 1");
        assert_eq!(
            fs::read(d.path().join("spec.conflito-20261116-143005-3.md")).unwrap(),
            b"theirs"
        );
        assert_eq!(fs::read(d.path().join("spec.md")).unwrap(), b"disk");
        assert!(leftovers(d.path()).is_empty());
        for bad in [
            "",
            "2026-11-16",
            "20261116_143005",
            "2026111a-143005",
            "../x",
        ] {
            assert!(
                matches!(
                    conflict_copy_name("spec.md", bad, 1),
                    Err(WriteError::Refused(_))
                ),
                "{bad}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_without_delete_sharing_is_reported_in_use_after_a_second() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        let d = tmpdir();
        let f = d.path().join("spec.md");
        fs::write(&f, b"agent").unwrap();
        let held = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&f)
            .unwrap();
        let t = std::time::Instant::now();
        let r = save(&f, b"mine", Expect::Existing, &NoGuard);
        let waited = t.elapsed();
        drop(held);
        assert_eq!(r, Err(WriteError::InUse), "{r:?}");
        assert!(waited >= IN_USE_WAIT, "{waited:?}");
        assert!(waited < IN_USE_WAIT * 3, "{waited:?}");
        assert_eq!(fs::read(&f).unwrap(), b"agent");
        assert!(leftovers(d.path()).is_empty());
    }

    // ---------------------------------------------------------------- retries (C3, T21)

    /// What happened, in order, during one save with a held file.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Ev {
        Check(Checkpoint),
        Rename,
        Pause,
    }
    use Ev::{Pause, Rename};
    const TEMP: Ev = Ev::Check(Checkpoint::BeforeTemp);
    const CHECK: Ev = Ev::Check(Checkpoint::BeforeRename);

    /// Marks the "in use" refusals injected by [`Held`]: Linux never refuses a rename for that.
    #[derive(Debug)]
    struct InjectedInUse;
    impl std::fmt::Display for InjectedInUse {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("injected: the file is in use")
        }
    }
    impl std::error::Error for InjectedInUse {}

    /// The real file system while another program holds the file (RTY-05): the first `refusals`
    /// renames are refused as "in use", and `during_wait` runs at each pause, with its index,
    /// instead of sleeping. Real refusals (Windows) are recognized as well.
    struct Held<'a> {
        refusals: std::cell::Cell<usize>,
        during_wait: std::cell::RefCell<Box<dyn FnMut(usize) + 'a>>,
        log: &'a std::cell::RefCell<Vec<Ev>>,
        renamed: std::cell::Cell<usize>,
        waited: std::cell::Cell<Duration>,
    }
    impl<'a> Held<'a> {
        fn new(
            refusals: usize,
            log: &'a std::cell::RefCell<Vec<Ev>>,
            during_wait: impl FnMut(usize) + 'a,
        ) -> Self {
            Self {
                refusals: std::cell::Cell::new(refusals),
                during_wait: std::cell::RefCell::new(Box::new(during_wait)),
                log,
                renamed: std::cell::Cell::new(0),
                waited: std::cell::Cell::new(Duration::ZERO),
            }
        }
    }
    impl Fs for Held<'_> {
        fn create_new(&self, path: &Path) -> std::io::Result<File> {
            RealFs.create_new(path)
        }
        fn write_all(&self, file: &mut File, bytes: &[u8]) -> std::io::Result<()> {
            RealFs.write_all(file, bytes)
        }
        fn set_permissions(&self, path: &Path, perm: fs::Permissions) -> std::io::Result<()> {
            RealFs.set_permissions(path, perm)
        }
        fn sync(&self, file: &File) -> std::io::Result<()> {
            RealFs.sync(file)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.log.borrow_mut().push(Rename);
            let left = self.refusals.get();
            if left > 0 {
                self.refusals.set(left - 1);
                return Err(std::io::Error::other(InjectedInUse));
            }
            RealFs.rename(from, to)?;
            self.renamed.set(self.renamed.get() + 1);
            Ok(())
        }
        fn hard_link(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            RealFs.hard_link(from, to)
        }
        fn sync_dir(&self, dir: &Path) -> std::io::Result<()> {
            RealFs.sync_dir(dir)
        }
        fn same_owner(&self, ours: &Path, theirs: &Path) -> std::io::Result<bool> {
            RealFs.same_owner(ours, theirs)
        }
        fn fs_class(&self, _: &Path) -> FsClass {
            FsClass::Local
        }
        fn in_use(&self, e: &std::io::Error) -> bool {
            e.get_ref().is_some_and(|i| i.is::<InjectedInUse>()) || in_use(e)
        }
        fn pause(&self, d: Duration) {
            let n = self.log.borrow().iter().filter(|e| **e == Pause).count();
            self.log.borrow_mut().push(Pause);
            self.waited.set(self.waited.get() + d);
            (self.during_wait.borrow_mut())(n);
        }
    }

    /// Logs every check into the same log as [`Held`], then runs `inner`.
    struct Logged<'a> {
        log: &'a std::cell::RefCell<Vec<Ev>>,
        inner: &'a dyn Guard,
    }
    impl Guard for Logged<'_> {
        fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
            self.log.borrow_mut().push(Ev::Check(at));
            self.inner.check(at, target)
        }
    }

    /// A spec file as the editor loaded it, and the base of that load.
    fn loaded(d: &tempfile::TempDir) -> (PathBuf, Fingerprint) {
        let f = d.path().join("spec.md");
        fs::write(&f, b"# loaded\n").unwrap();
        let base = Fingerprint::of(&f).unwrap().unwrap();
        (f, base)
    }

    /// The guard of `save_over`: inside the worktree and unchanged since `base`.
    fn save_over_with(
        fs_ops: &Held<'_>,
        worktree: &Path,
        target: &Path,
        bytes: &[u8],
        base: Fingerprint,
    ) -> Result<Fingerprint, WriteError> {
        let unchanged = Unchanged {
            base,
            source: Source::Worktree(worktree),
        };
        let within = Within {
            worktree,
            inner: &unchanged,
        };
        let logged = Logged {
            log: fs_ops.log,
            inner: &within,
        };
        save_with(fs_ops, target, bytes, Expect::Existing, &logged)
    }

    #[test]
    fn rty01_an_edit_during_the_wait_is_a_conflict_and_stays_on_disk() {
        let d = tmpdir();
        let (f, base) = loaded(&d);
        let log = std::cell::RefCell::new(Vec::new());
        // First attempt refused; the agent writes while Quire waits; then the file is released.
        let held = Held::new(1, &log, |_| {
            fs::write(&f, b"# agent wrote during the wait\n").unwrap()
        });
        let r = save_over_with(&held, d.path(), &f, b"# mine\n", base);
        let agent = Fingerprint::of_bytes(b"# agent wrote during the wait\n");
        assert!(
            matches!(&r, Err(WriteError::Conflict { disk: Some(disk) }) if *disk == agent),
            "{r:?}"
        );
        // The code the editor turns into the conflict dialog, with its buffer kept.
        assert_eq!(r.unwrap_err().code(), "write_conflict");
        assert_eq!(fs::read(&f).unwrap(), b"# agent wrote during the wait\n");
        assert_eq!(held.renamed.get(), 0);
        assert_eq!(*log.borrow(), [TEMP, CHECK, Rename, Pause, CHECK]);
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn rty02_a_release_without_an_edit_replaces_exactly_once() {
        let d = tmpdir();
        let (f, base) = loaded(&d);
        let log = std::cell::RefCell::new(Vec::new());
        let held = Held::new(2, &log, |_| {});
        let fp = save_over_with(&held, d.path(), &f, b"# mine\n", base).unwrap();
        assert_eq!(fp, Fingerprint::of_bytes(b"# mine\n"));
        assert_eq!(fs::read(&f).unwrap(), b"# mine\n");
        assert_eq!(held.renamed.get(), 1);
        assert_eq!(
            *log.borrow(),
            [
                TEMP, CHECK, Rename, Pause, CHECK, Rename, Pause, CHECK, Rename
            ]
        );
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn rty03_a_file_held_for_good_is_still_in_use() {
        let d = tmpdir();
        let (f, base) = loaded(&d);
        let log = std::cell::RefCell::new(Vec::new());
        let held = Held::new(usize::MAX, &log, |_| {});
        let r = save_over_with(&held, d.path(), &f, b"# mine\n", base);
        assert_eq!(r, Err(WriteError::InUse));
        // The same code and message as before T21.
        assert_eq!(WriteError::InUse.code(), "write_in_use");
        assert_eq!(
            WriteError::InUse.to_string(),
            "the file is in use by another program"
        );
        assert_eq!(fs::read(&f).unwrap(), b"# loaded\n");
        assert_eq!(held.renamed.get(), 0);
        assert!(leftovers(d.path()).is_empty());
        // About one second of pauses (10+20+40+80+160+4x200 ms), then it gives up: 10 attempts.
        let waited = held.waited.get();
        assert!(
            waited >= IN_USE_WAIT && waited < IN_USE_WAIT * 2,
            "{waited:?}"
        );
        let log = log.borrow();
        let renames = log.iter().filter(|e| **e == Rename).count();
        let pauses = log.iter().filter(|e| **e == Pause).count();
        assert_eq!((renames, pauses), (10, 9));
        // Every attempt came right after a check (RTY-04).
        for (i, e) in log.iter().enumerate() {
            if *e == Rename {
                assert_eq!(log[i - 1], CHECK, "attempt at {i}");
            }
        }
    }

    #[test]
    fn rty03_a_file_held_so_it_cannot_be_read_is_in_use_and_never_renamed() {
        // A guard that cannot read the held file answers `InUse`: the save waits like a refused
        // rename and gives up with the same error, without a rename the check did not clear.
        struct Unreadable;
        impl Guard for Unreadable {
            fn check(&self, at: Checkpoint, _: &Path) -> Result<(), WriteError> {
                match at {
                    Checkpoint::BeforeTemp => Ok(()),
                    Checkpoint::BeforeRename => Err(WriteError::InUse),
                }
            }
        }
        let d = tmpdir();
        let (f, _) = loaded(&d);
        let log = std::cell::RefCell::new(Vec::new());
        let held = Held::new(0, &log, |_| {});
        let r = save_with(
            &held,
            &f,
            b"# mine\n",
            Expect::Existing,
            &Logged {
                log: &log,
                inner: &Unreadable,
            },
        );
        assert_eq!(r, Err(WriteError::InUse));
        assert!(!log.borrow().contains(&Rename));
        assert!(held.waited.get() >= IN_USE_WAIT);
        assert_eq!(fs::read(&f).unwrap(), b"# loaded\n");
        assert!(leftovers(d.path()).is_empty());
    }

    #[test]
    fn rty04_the_disk_is_checked_right_before_each_attempt() {
        // The agent writes during the k-th wait: the check of the attempt after it catches the
        // edit, whatever the number of refusals before.
        for k in 0..5 {
            let d = tmpdir();
            let (f, base) = loaded(&d);
            let log = std::cell::RefCell::new(Vec::new());
            let held = Held::new(k + 1, &log, |n| {
                if n == k {
                    fs::write(&f, b"# agent\n").unwrap();
                }
            });
            let r = save_over_with(&held, d.path(), &f, b"# mine\n", base);
            assert!(matches!(r, Err(WriteError::Conflict { .. })), "{k}: {r:?}");
            assert_eq!(fs::read(&f).unwrap(), b"# agent\n", "{k}");
            assert_eq!(held.renamed.get(), 0, "{k}");
            let mut expected = vec![TEMP];
            for _ in 0..=k {
                expected.extend([CHECK, Rename, Pause]);
            }
            expected.push(CHECK);
            assert_eq!(*log.borrow(), expected, "{k}");
            assert!(leftovers(d.path()).is_empty(), "{k}");
        }
        // An edit that puts back the loaded bytes is no conflict (content, not mtime).
        let d = tmpdir();
        let (f, base) = loaded(&d);
        let log = std::cell::RefCell::new(Vec::new());
        let held = Held::new(1, &log, |_| fs::write(&f, b"# loaded\n").unwrap());
        save_over_with(&held, d.path(), &f, b"# mine\n", base).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"# mine\n");
        assert_eq!(held.renamed.get(), 1);
    }

    /// RTY-01, RTY-02 and RTY-05 with the native lock of Windows: another handle holds the file
    /// without FILE_SHARE_DELETE, so the real rename is refused; during the first wait the holder
    /// writes through its handle (or not) and closes it. Runs only on Windows (CI).
    #[cfg(windows)]
    #[test]
    fn rty05_a_native_lock_released_during_the_wait() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        for agent_writes in [true, false] {
            let d = tmpdir();
            let (f, base) = loaded(&d);
            let holder = OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(FILE_SHARE_READ)
                .open(&f)
                .unwrap();
            let slot = std::cell::RefCell::new(Some(holder));
            let log = std::cell::RefCell::new(Vec::new());
            let held = Held::new(0, &log, |_| {
                // The handle is taken (and so released) whether or not the agent writes.
                if let Some(mut h) = slot.borrow_mut().take()
                    && agent_writes
                {
                    h.set_len(0).unwrap();
                    h.write_all(b"# agent\n").unwrap();
                    h.sync_all().unwrap();
                }
            });
            let r = save_over_with(&held, d.path(), &f, b"# mine\n", base);
            drop(slot.borrow_mut().take());
            // The first rename really was refused by the lock.
            assert_eq!(
                log.borrow()[..4],
                [TEMP, CHECK, Rename, Pause],
                "{agent_writes}"
            );
            if agent_writes {
                assert!(matches!(r, Err(WriteError::Conflict { .. })), "{r:?}");
                assert_eq!(fs::read(&f).unwrap(), b"# agent\n");
                assert_eq!(held.renamed.get(), 0);
            } else {
                assert_eq!(r, Ok(Fingerprint::of_bytes(b"# mine\n")));
                assert_eq!(fs::read(&f).unwrap(), b"# mine\n");
                assert_eq!(held.renamed.get(), 1);
            }
            assert!(leftovers(d.path()).is_empty(), "{agent_writes}");
        }
    }

    /// C4a, SCP-02 and SCP-03: a link that leads out of the worktree is never written through,
    /// a broken link is never followed, and a link that stays inside works as today.
    #[cfg(unix)]
    #[test]
    fn writes_through_links_stay_inside_the_worktree() {
        use std::os::unix::fs::symlink;
        let d = tmpdir();
        let work = d.path().join("work");
        let away = d.path().join("away");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&away).unwrap();
        fs::write(work.join("real.md"), b"inside").unwrap();
        fs::write(away.join("secret.md"), b"outside").unwrap();
        symlink(work.join("real.md"), work.join("internal.md")).unwrap();
        symlink(away.join("secret.md"), work.join("external.md")).unwrap();
        symlink(work.join("nothing.md"), work.join("broken.md")).unwrap();

        let base = Fingerprint::of(&work.join("external.md")).unwrap().unwrap();
        assert_eq!(
            save_over(&work, &work.join("external.md"), b"mine", &base),
            Err(WriteError::Outside)
        );
        assert_eq!(fs::read(away.join("secret.md")).unwrap(), b"outside");
        assert!(leftovers(&away).is_empty());

        let base = Fingerprint::of_bytes(b"x");
        assert_eq!(
            save_over(&work, &work.join("broken.md"), b"mine", &base),
            Err(WriteError::BrokenLink)
        );
        assert!(!work.join("nothing.md").exists());

        // A new file in a folder that is a link out of the worktree is refused too.
        symlink(&away, work.join("assets")).unwrap();
        assert_eq!(
            save_new(&work, &work.join("assets/new.md"), b"mine"),
            Err(WriteError::Outside)
        );
        assert!(!away.join("new.md").exists());

        let base = Fingerprint::of(&work.join("internal.md")).unwrap().unwrap();
        save_over(&work, &work.join("internal.md"), b"mine", &base).unwrap();
        assert_eq!(fs::read(work.join("real.md")).unwrap(), b"mine");
        assert!(
            fs::symlink_metadata(work.join("internal.md"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    /// C4b, SCU-02: editing an external destination needs the choice for that destination.
    /// The chosen write goes to the target and keeps the link; a link repointed after the
    /// choice is refused at both checkpoints, and the new target is untouched.
    #[cfg(unix)]
    #[test]
    fn writes_to_a_chosen_destination_need_the_same_destination() {
        use crate::scope::destination;
        use std::os::unix::fs::symlink;
        let d = tmpdir();
        let work = d.path().join("work");
        let away = d.path().join("away");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&away).unwrap();
        fs::write(away.join("shared.md"), b"shared").unwrap();
        fs::write(away.join("other.md"), b"other").unwrap();
        fs::write(work.join("real.md"), b"inside").unwrap();
        let l = work.join("external.md");
        symlink(away.join("shared.md"), &l).unwrap();

        let chosen = destination(&work, &l).unwrap();
        let base = Fingerprint::of(&l).unwrap().unwrap();
        // Without the choice the plain save is refused (SCU-05).
        assert_eq!(
            save_over(&work, &l, b"mine", &base),
            Err(WriteError::Outside)
        );
        let fp = save_over_chosen(&work, &l, b"mine", &base, &chosen).unwrap();
        assert_eq!(fs::read(away.join("shared.md")).unwrap(), b"mine");
        assert!(fs::symlink_metadata(&l).unwrap().file_type().is_symlink());
        assert!(leftovers(&away).is_empty());

        // The replacement gave the destination a new identity: the old choice is void, a new
        // one for the same path works.
        assert_eq!(
            save_over_chosen(&work, &l, b"again", &fp, &chosen),
            Err(WriteError::Repointed)
        );
        let chosen = destination(&work, &l).unwrap();

        // Repointed to another external file, or to a file inside: refused, nothing written.
        for to in [away.join("other.md"), work.join("real.md")] {
            fs::remove_file(&l).unwrap();
            symlink(&to, &l).unwrap();
            let base = Fingerprint::of(&l).unwrap().unwrap();
            assert_eq!(
                save_over_chosen(&work, &l, b"again", &base, &chosen),
                Err(WriteError::Repointed)
            );
        }
        assert_eq!(fs::read(away.join("other.md")).unwrap(), b"other");
        assert_eq!(fs::read(work.join("real.md")).unwrap(), b"inside");

        // Repointed between the temporary file and the rename: the second check refuses it.
        fs::remove_file(&l).unwrap();
        symlink(away.join("shared.md"), &l).unwrap();
        let base = Fingerprint::of(&l).unwrap().unwrap();
        struct Swap<'a>(&'a Path, &'a Path);
        impl Guard for Swap<'_> {
            fn check(&self, at: Checkpoint, _: &Path) -> Result<(), WriteError> {
                if at == Checkpoint::BeforeRename {
                    fs::remove_file(self.0).unwrap();
                    symlink(self.1, self.0).unwrap();
                }
                Ok(())
            }
        }
        /// Runs the swap, then the guard under test.
        struct Then<'a>(&'a dyn Guard, &'a dyn Guard);
        impl Guard for Then<'_> {
            fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
                self.0.check(at, target)?;
                self.1.check(at, target)
            }
        }
        let other = away.join("other.md");
        let unchanged = Unchanged {
            base,
            source: Source::Chosen {
                worktree: &work,
                origin: &l,
                destination: &chosen,
            },
        };
        let chosen_guard = Chosen {
            worktree: &work,
            origin: &l,
            destination: &chosen,
            inner: &unchanged,
        };
        let r = save(
            &l,
            b"late",
            Expect::Existing,
            &Then(&Swap(&l, &other), &chosen_guard),
        );
        assert_eq!(r, Err(WriteError::Repointed));
        assert_eq!(fs::read(away.join("shared.md")).unwrap(), b"mine");
        assert_eq!(fs::read(away.join("other.md")).unwrap(), b"other");
        assert!(leftovers(&away).is_empty());

        // A broken link is never followed, chosen or not (SCU-04).
        fs::remove_file(&l).unwrap();
        symlink(away.join("nothing.md"), &l).unwrap();
        assert_eq!(
            save_over_chosen(&work, &l, b"x", &base, &chosen),
            Err(WriteError::BrokenLink)
        );
        assert!(!away.join("nothing.md").exists());
    }

    // ------------------------------------------- what a save reads (C4a, SCP-05)

    /// A worktree and a folder out of it, both resolved (the scope reader compares resolved
    /// paths).
    #[cfg(unix)]
    fn work_and_away(d: &tempfile::TempDir) -> (PathBuf, PathBuf) {
        let root = d.path().canonicalize().unwrap();
        let (work, away) = (root.join("work"), root.join("away"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&away).unwrap();
        (work, away)
    }

    /// Runs `swap` on the `nth` scoped read of `watched` on this thread, until dropped.
    #[cfg(unix)]
    fn swap_on_read(
        watched: &Path,
        nth: usize,
        swap: impl Fn() + 'static,
    ) -> crate::scope::swap_hook::Installed {
        let watched = watched.to_path_buf();
        let mut seen = 0;
        crate::scope::swap_hook::install(move |path, _| {
            if path == watched {
                seen += 1;
                if seen == nth {
                    swap();
                }
            }
        })
    }

    /// The normal save: `spec.md` is swapped for a link to a file out of the worktree that holds
    /// exactly the loaded bytes, between the open and the check of the read. The guard never
    /// takes those bytes for "unchanged", and the save is refused with nothing written.
    #[cfg(unix)]
    #[test]
    fn a_save_never_compares_a_file_swapped_out_of_the_worktree() {
        use std::os::unix::fs::symlink;
        let d = tmpdir();
        let (work, away) = work_and_away(&d);
        let (f, twin) = (work.join("spec.md"), away.join("twin.md"));
        fs::write(&f, b"# loaded\n").unwrap();
        fs::write(&twin, b"# loaded\n").unwrap();
        let base = Fingerprint::of_bytes(b"# loaded\n");
        let swap = {
            let (f, twin) = (f.clone(), twin.clone());
            move || {
                fs::remove_file(&f).unwrap();
                symlink(&twin, &f).unwrap();
            }
        };
        let swapped = |f: &Path| fs::symlink_metadata(f).unwrap().file_type().is_symlink();

        // The guard of `save_over`, swapped on its read.
        let unchanged = Unchanged {
            base,
            source: Source::Worktree(&work),
        };
        let within = Within {
            worktree: &work,
            inner: &unchanged,
        };
        {
            let _hook = swap_on_read(&f, 1, swap.clone());
            assert_eq!(
                within.check(Checkpoint::BeforeTemp, &f),
                Err(WriteError::Outside)
            );
        }
        assert!(swapped(&f), "the hook ran");

        // The whole save, swapped on the read of the second check, right before the rename.
        fs::remove_file(&f).unwrap();
        fs::write(&f, b"# loaded\n").unwrap();
        {
            let _hook = swap_on_read(&f, 2, swap);
            assert_eq!(
                save_over(&work, &f, b"# mine\n", &base),
                Err(WriteError::Outside)
            );
        }
        assert!(swapped(&f), "the hook ran");
        assert_eq!(fs::read(&twin).unwrap(), b"# loaded\n");
        assert!(leftovers(&work).is_empty() && leftovers(&away).is_empty());
    }

    /// The save the user allowed for an external destination (C4b): another file with exactly
    /// the loaded bytes takes the place of the destination while it is read. The guard never
    /// takes it for the chosen file, and the save is refused with nothing written.
    #[cfg(unix)]
    #[test]
    fn a_chosen_save_never_compares_a_file_swapped_for_the_destination() {
        use crate::scope::destination;
        use std::os::unix::fs::symlink;
        let d = tmpdir();
        let (work, away) = work_and_away(&d);
        let shared = away.join("shared.md");
        fs::write(&shared, b"# loaded\n").unwrap();
        let l = work.join("external.md");
        symlink(&shared, &l).unwrap();
        let base = Fingerprint::of_bytes(b"# loaded\n");
        // Same path, same bytes, another file.
        let swap = {
            let (away, shared) = (away.clone(), shared.clone());
            move || {
                fs::write(away.join("twin.md"), b"# loaded\n").unwrap();
                fs::rename(away.join("twin.md"), &shared).unwrap();
            }
        };

        // The guard of `save_over_chosen`, swapped on its read.
        let chosen = destination(&work, &l).unwrap();
        let unchanged = Unchanged {
            base,
            source: Source::Chosen {
                worktree: &work,
                origin: &l,
                destination: &chosen,
            },
        };
        let guard = Chosen {
            worktree: &work,
            origin: &l,
            destination: &chosen,
            inner: &unchanged,
        };
        {
            let _hook = swap_on_read(&l, 1, swap.clone());
            assert_eq!(
                guard.check(Checkpoint::BeforeTemp, &chosen.path),
                Err(WriteError::Repointed)
            );
        }
        assert_ne!(destination(&work, &l).unwrap(), chosen, "the hook ran");

        // The whole save, swapped on the read of the second check, right before the rename.
        let chosen = destination(&work, &l).unwrap();
        {
            let _hook = swap_on_read(&l, 2, swap);
            assert_eq!(
                save_over_chosen(&work, &l, b"# mine\n", &base, &chosen),
                Err(WriteError::Repointed)
            );
        }
        assert_ne!(destination(&work, &l).unwrap(), chosen, "the hook ran");
        assert_eq!(fs::read(&shared).unwrap(), b"# loaded\n");
        assert!(leftovers(&away).is_empty() && leftovers(&work).is_empty());
    }

    /// A name a new file cannot take (conflict copy, re-creation) is a conflict whose fingerprint
    /// is read through the scope reader: a file out of the worktree there, reached through a
    /// folder link, swapped in during the read or linked right after the last check, gives no
    /// fingerprint, and nothing of it is hashed or written.
    #[cfg(unix)]
    #[test]
    fn a_conflict_never_carries_the_fingerprint_of_a_file_out_of_the_worktree() {
        use std::os::unix::fs::symlink;
        let d = tmpdir();
        let (work, away) = work_and_away(&d);
        let secret = away.join("secret.md");
        fs::write(&secret, b"# secret\n").unwrap();
        let none = Err(WriteError::Conflict { disk: None });

        // Through a folder link out of the worktree.
        symlink(&away, work.join("assets")).unwrap();
        assert_eq!(
            save_new(&work, &work.join("assets/secret.md"), b"# mine\n"),
            none
        );

        // A name taken inside, swapped for a link out while the conflict reads it.
        let copy = work.join("copy.md");
        fs::write(&copy, b"# copy\n").unwrap();
        {
            let (c, s) = (copy.clone(), secret.clone());
            let _hook = swap_on_read(&copy, 1, move || {
                fs::remove_file(&c).unwrap();
                symlink(&s, &c).unwrap();
            });
            assert_eq!(save_new(&work, &copy, b"# mine\n"), none);
        }
        assert_eq!(fs::read_link(&copy).unwrap(), secret, "the hook ran");

        // A link out appears at the name right after the last check: the final step finds the
        // name taken (`create_new_name`).
        struct LinkAfter<'a> {
            within: Within<'a>,
            to: &'a Path,
        }
        impl Guard for LinkAfter<'_> {
            fn check(&self, at: Checkpoint, target: &Path) -> Result<(), WriteError> {
                self.within.check(at, target)?;
                if at == Checkpoint::BeforeRename {
                    symlink(self.to, target).unwrap();
                }
                Ok(())
            }
            fn disk(&self, target: &Path) -> Option<Fingerprint> {
                self.within.disk(target)
            }
        }
        let late = work.join("late.md");
        let guard = LinkAfter {
            within: Within {
                worktree: &work,
                inner: &NoGuard,
            },
            to: &secret,
        };
        assert_eq!(save(&late, b"# mine\n", Expect::Absent, &guard), none);
        assert_eq!(fs::read_link(&late).unwrap(), secret);

        assert_eq!(fs::read(&secret).unwrap(), b"# secret\n");
        assert!(leftovers(&work).is_empty() && leftovers(&away).is_empty());
    }
}
