//! Where a file really is (C4a, SCP-01 to SCP-06): the one check that reading, writing, scan
//! and export share before they touch a file of a spec.
//!
//! A path is inside the worktree when its fully resolved form (links and, on Windows,
//! junctions followed) lies under the resolved worktree root. A link whose target lies
//! elsewhere is outside and is never read (SCP-02); a link whose target is missing is broken
//! and its target is not touched (SCP-03).
//!
//! The check and the use are two moments: a link can be pointed elsewhere between them.
//! [`open_checked`] opens the resolved path and then compares the identity of the open file
//! (device and inode on Unix, volume serial and file index on Windows) with what the path
//! resolves to now; when they differ the check runs again (SCP-04, TD-04).
//!
//! Only regular files are read. A named pipe, socket or device is refused before the open, and
//! the open itself does not wait (`O_NONBLOCK` on Unix), so a special file swapped in after the
//! check is refused too instead of blocking the reader.
//!
//! A folder is listed through [`Dir`]: it is opened first, the open folder is proven to be inside
//! the worktree, and the names come from it, never from a second look at the path (ESC-01).
//!
//! A folder can be pinned ([`Pin`]): then whatever is read under its path is of that same folder,
//! not of another one put in its place (MCP-03).

mod dir;
mod pin;
#[cfg(test)]
mod routes;

pub use dir::{Dir, Item, Kind, Plain, RemoveError, Stat};
pub use pin::Pin;

#[cfg(test)]
pub(crate) use dir::listed;

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[cfg(not(unix))]
use same_file::Handle;

/// Attempts of [`open_checked`] before it gives up on a target that keeps changing.
const ATTEMPTS: usize = 3;

/// Where a path leads, seen from a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Inside the worktree; the resolved path.
    Inside(PathBuf),
    /// A link (or a folder on the way) leads out of the worktree.
    Outside,
    /// A link whose target does not exist, or a loop of links.
    Broken,
    /// Nothing at this path.
    Missing,
}

/// Why a scoped read did not happen.
#[derive(Debug, thiserror::Error)]
pub enum ScopeError {
    #[error("the file is outside the worktree")]
    Outside,
    #[error("the link points to a missing file")]
    Broken,
    #[error("the file does not exist")]
    Missing,
    /// The target changed between the check and the open on every attempt (SCP-04).
    #[error("the file kept changing while it was opened")]
    Changed,
    /// A folder, named pipe, socket or device: only regular files are read.
    #[error("the path is not a regular file")]
    NotAFile,
    /// The folder to list is something else ([`Dir::open`]).
    #[error("the path is not a folder")]
    NotAFolder,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl ScopeError {
    /// Stable code for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Outside => "outside_worktree",
            Self::Broken => "broken_link",
            Self::Missing => "missing",
            Self::Changed => "changed",
            Self::NotAFile => "special_file",
            Self::NotAFolder => "not_a_folder",
            Self::Io(_) => "io",
        }
    }

    /// Why a file that is there was not read, for a screen: the code the UI translates when Quire
    /// is the one that refused it, else the words of the system.
    pub fn reason(&self) -> String {
        match self {
            Self::Io(e) => e.to_string(),
            refused => refused.code().to_owned(),
        }
    }

    /// The refusal behind the error, when the folder exists but is not listed. `None` for a
    /// missing folder, something that is no folder, and a failure of the system.
    pub fn refusal(&self) -> Option<Refusal> {
        match self {
            Self::Outside => Some(Refusal::Outside),
            Self::Broken => Some(Refusal::Broken),
            Self::Changed => Some(Refusal::Changed),
            Self::Missing | Self::NotAFile | Self::NotAFolder | Self::Io(_) => None,
        }
    }
}

/// Why a folder of a project is not listed (ESC-01, ESC-03). It says nothing about the target of
/// the link, and neither do the messages made from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Refusal {
    /// It leads out of the worktree.
    Outside,
    /// It is a link that leads nowhere.
    Broken,
    /// It kept changing while it was opened.
    Changed,
}

impl Refusal {
    /// Stable code for the UI, which translates it (DEB-02).
    pub fn code(self) -> &'static str {
        match self {
            Self::Outside => "folder_outside",
            Self::Broken => "folder_broken_link",
            Self::Changed => "folder_changed",
        }
    }
}

/// Why a file of a spec folder is left out of the spec (SCP-02, SCP-03).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Exclusion {
    /// "fora da worktree": the link leads out of the worktree.
    Outside,
    /// "link quebrado": the link points to nothing.
    Broken,
}

/// Where `path` leads, seen from `worktree`.
pub fn check(worktree: &Path, path: &Path) -> Scope {
    let Ok(root) = worktree.canonicalize() else {
        return Scope::Missing;
    };
    let found = check_in(&root, path);
    // Only noted in the pin: what is opened because of the answer is refused.
    let _ = pin::over(worktree, path).confirm();
    found
}

/// [`check`] against a root already resolved, so one operation looks at one worktree all along.
fn check_in(root: &Path, path: &Path) -> Scope {
    match path.canonicalize() {
        Ok(real) if real.starts_with(root) => Scope::Inside(real),
        Ok(_) => Scope::Outside,
        // The path itself is a link (or a junction) that leads nowhere, or into a loop.
        Err(_) if fs::symlink_metadata(path).is_ok() => Scope::Broken,
        Err(_) => Scope::Missing,
    }
}

/// Opens `path` for reading only when it is inside `worktree`, and only the file that was
/// checked (SCP-04), and only a regular file. Returns the open file and its resolved path.
pub fn open_checked(worktree: &Path, path: &Path) -> Result<(File, PathBuf), ScopeError> {
    open_checked_meta(worktree, path).map(|(file, real, _)| (file, real))
}

/// [`open_checked`], plus the metadata of the open file (size, type), so the caller needs no
/// second look at the path.
pub fn open_checked_meta(
    worktree: &Path,
    path: &Path,
) -> Result<(File, PathBuf, fs::Metadata), ScopeError> {
    open_checked_with(worktree, path, |attempt| between_hook(path, attempt))
}

/// Opens `path` for reading without waiting: on Unix with `O_NONBLOCK`, so opening a named pipe
/// returns at once instead of waiting for a writer. The flag stays on the open file; for a
/// regular file it changes nothing (reads of regular files never return `EAGAIN` on Linux,
/// macOS or the BSDs), and anything else is refused by the callers before a read.
fn open_nonblocking(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

#[cfg(not(any(test, feature = "test-hooks")))]
pub(crate) fn between_hook(_: &Path, _: usize) {}

#[cfg(any(test, feature = "test-hooks"))]
pub(crate) use swap_hook::run as between_hook;

/// Tests of the callers of [`open_checked`] (index, compare, save) move a target between the open
/// and the second check of every scoped read on their thread, as `open_checked_with` does here;
/// [`open_chosen`] runs the hook too, with attempt 0. The tests of `quire-cli` use it through the
/// feature `test-hooks`, which no program turns on.
#[cfg(any(test, feature = "test-hooks"))]
pub mod swap_hook {
    use std::cell::RefCell;
    use std::path::Path;

    type Hook = Box<dyn FnMut(&Path, usize)>;

    thread_local! {
        static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }

    /// Removes the hook when dropped.
    // The swap tests that use it build symlinks, so they are Unix-only.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub struct Installed;

    impl Drop for Installed {
        fn drop(&mut self) {
            HOOK.with(|h| h.borrow_mut().take());
        }
    }

    /// Runs `hook` with the path asked for and the attempt, on this thread, until dropped.
    #[cfg_attr(not(unix), allow(dead_code))]
    #[must_use]
    pub fn install(hook: impl FnMut(&Path, usize) + 'static) -> Installed {
        HOOK.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
        Installed
    }

    pub(crate) fn run(path: &Path, attempt: usize) {
        HOOK.with(|h| {
            if let Some(hook) = h.borrow_mut().as_mut() {
                hook(path, attempt);
            }
        });
    }
}

/// Named pipes for the tests of the scope reader and its callers: a reader that blocks on one
/// fails the test instead of hanging it.
#[cfg(all(test, unix))]
pub(crate) mod pipe {
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    /// Creates a named pipe at `at` (no writer ever opens it).
    pub(crate) fn make(at: &Path) {
        let status = std::process::Command::new("mkfifo")
            .arg(at)
            .status()
            .expect("mkfifo runs");
        assert!(status.success(), "mkfifo {}", at.display());
    }

    /// Runs `f` on its own thread and fails when it has not returned within five seconds.
    pub(crate) fn within<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("the read is still waiting on a named pipe after 5 s")
    }
}

/// Links to folders for the tests of [`Dir`] and its callers: a symbolic link on Unix, a junction
/// on Windows, which needs no privilege there (SCP-06).
#[cfg(test)]
pub(crate) mod folder_link {
    use std::fs;
    use std::path::Path;

    #[cfg(unix)]
    pub(crate) fn make(target: &Path, at: &Path) {
        std::os::unix::fs::symlink(target, at).unwrap();
    }

    #[cfg(windows)]
    pub(crate) fn make(target: &Path, at: &Path) {
        // `cmd` reads a `/` in a path as a switch ("Invalid switch - features"), and `mklink` is
        // given no verbatim prefix.
        let win = |p: &Path| {
            let p = p.to_string_lossy().replace('/', "\\");
            p.strip_prefix(r"\\?\").unwrap_or(&p).to_owned()
        };
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(win(at))
            .arg(win(target))
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J failed: {out:?}");
    }

    /// Moves the folder `at` aside (same name plus `-before`) and puts a link to `target` in its
    /// place.
    pub(crate) fn swap(target: &Path, at: &Path) {
        let mut aside = at.as_os_str().to_owned();
        aside.push("-before");
        fs::rename(at, &aside).unwrap();
        make(target, at);
    }
}

/// `open_checked` with a hook between the open and the second check; the target-swap tests use it.
fn open_checked_with(
    worktree: &Path,
    path: &Path,
    between: impl FnMut(usize),
) -> Result<(File, PathBuf, fs::Metadata), ScopeError> {
    let held = pin::over(worktree, path);
    if held.any() {
        between_hook(path, pin::BEFORE);
    }
    held.judge(open_held(worktree, path, &held, between))
}

fn open_held(
    worktree: &Path,
    path: &Path,
    held: &pin::Held,
    mut between: impl FnMut(usize),
) -> Result<(File, PathBuf, fs::Metadata), ScopeError> {
    for attempt in 0..ATTEMPTS {
        let real = match check(worktree, path) {
            Scope::Inside(real) => real,
            Scope::Outside => return Err(ScopeError::Outside),
            Scope::Broken => return Err(ScopeError::Broken),
            Scope::Missing => return Err(ScopeError::Missing),
        };
        // A folder or special file is not opened at all (a socket does not open, a device may
        // act on open); one swapped in after this look is refused after the open below.
        match fs::metadata(&real) {
            Ok(m) if !m.is_file() => return Err(ScopeError::NotAFile),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        }
        let file = match held.file(&real) {
            Ok(f) => f,
            // Removed or replaced between the check and the open: check again.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        between(attempt);
        if let Scope::Inside(now) = check(worktree, path) {
            // The identity of `now` comes from its metadata, not from opening it: a named pipe
            // swapped in after the open would block that second open.
            let opened = file_id(&file)?;
            if path_id(&now).is_ok_and(|(id, _)| id == opened) {
                let meta = file.metadata()?;
                if !meta.is_file() {
                    return Err(ScopeError::NotAFile);
                }
                return Ok((file, now, meta));
            }
        }
    }
    Err(ScopeError::Changed)
}

/// The bytes of `path`, read only when it is inside `worktree` (SCP-05).
pub fn read(worktree: &Path, path: &Path) -> Result<Vec<u8>, ScopeError> {
    let (mut file, _) = open_checked(worktree, path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// `read`, with a missing file as `None`.
pub fn read_if_present(worktree: &Path, path: &Path) -> Result<Option<Vec<u8>>, ScopeError> {
    match read(worktree, path) {
        Ok(b) => Ok(Some(b)),
        Err(ScopeError::Missing) => Ok(None),
        Err(e) => Err(e),
    }
}

/// `read` as text, for best-effort readers that treat any failure as "no text".
pub fn read_to_string(worktree: &Path, path: &Path) -> Option<String> {
    read(worktree, path)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
}

/// What a link says, as written in it, read from the link itself: the target is never touched
/// (SCU-01, SCU-04). `None` when `path` is not a link.
pub fn link_text(path: &Path) -> Option<PathBuf> {
    fs::read_link(path).ok()
}

/// The identity of a file: device and inode on Unix, the hash of volume serial and file index
/// on Windows (the identity `same-file` compares).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FileId(u64, u64);

/// Identity of the file `path` leads to, and whether it is a regular file. On Unix only the
/// metadata is read, so a FIFO is never opened.
#[cfg(unix)]
fn path_id(path: &Path) -> io::Result<(FileId, bool)> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(path)?;
    Ok((FileId(m.dev(), m.ino()), m.is_file()))
}

#[cfg(not(unix))]
fn path_id(path: &Path) -> io::Result<(FileId, bool)> {
    let m = fs::metadata(path)?;
    if !m.is_file() {
        return Ok((FileId(0, 0), false));
    }
    Ok((handle_id(&Handle::from_path(path)?), true))
}

#[cfg(unix)]
fn file_id(file: &File) -> io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok(FileId(m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn file_id(file: &File) -> io::Result<FileId> {
    Ok(handle_id(&Handle::from_file(file.try_clone()?)?))
}

#[cfg(not(unix))]
fn handle_id(h: &Handle) -> FileId {
    use std::hash::{Hash, Hasher};
    let mut s = std::collections::hash_map::DefaultHasher::new();
    h.hash(&mut s);
    FileId(s.finish(), 0)
}

/// The file a link of the worktree leads to when it leads out of the worktree (C4b): its
/// resolved path plus its identity. A choice made for one destination (open for reading, allow
/// editing) holds only while the link leads to this same file (SCU-02, C4a-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// The resolved path, absolute.
    pub path: PathBuf,
    id: FileId,
}

impl Destination {
    /// A short stable token of path and identity. The UI sends it back with a choice, so the
    /// backend refuses a choice made while looking at another destination.
    pub fn token(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut s = std::collections::hash_map::DefaultHasher::new();
        self.path.hash(&mut s);
        self.id.hash(&mut s);
        format!("{:016x}", s.finish())
    }
}

/// Why an external destination cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum ExternalError {
    /// The path resolves inside the worktree: no choice applies, the normal rules do.
    #[error("the file is inside the worktree")]
    NotExternal,
    #[error("the link points to a missing file")]
    Broken,
    #[error("the file does not exist")]
    Missing,
    /// The link leads to a folder or a special file; only regular files are offered.
    #[error("the link does not lead to a regular file")]
    NotAFile,
    /// The link now leads somewhere else than the destination that was chosen (SCU-02).
    #[error("the link now points to another file")]
    Repointed,
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl ExternalError {
    /// Stable code for the UI.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotExternal => "not_external",
            Self::Broken => "broken_link",
            Self::Missing => "missing",
            Self::NotAFile => "not_a_file",
            Self::Repointed => "external_changed",
            Self::Io(_) => "io",
        }
    }
}

/// Where the link `path` leads, when that is a regular file out of `worktree`. Nothing of the
/// destination is opened: only its path is resolved and its metadata read (SCU-01). A broken
/// link is reported without touching its target (SCU-04).
pub fn destination(worktree: &Path, path: &Path) -> Result<Destination, ExternalError> {
    let root = worktree
        .canonicalize()
        .map_err(|_| ExternalError::Missing)?;
    let real = match path.canonicalize() {
        Ok(real) => real,
        Err(_) if fs::symlink_metadata(path).is_ok() => return Err(ExternalError::Broken),
        Err(_) => return Err(ExternalError::Missing),
    };
    if real.starts_with(&root) {
        return Err(ExternalError::NotExternal);
    }
    let (id, regular) = match path_id(&real) {
        Ok(found) => found,
        // Removed between the resolution and the metadata: the link is broken now.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ExternalError::Broken),
        Err(e) => return Err(e.into()),
    };
    if !regular {
        return Err(ExternalError::NotAFile);
    }
    Ok(Destination { path: real, id })
}

/// Opens the external file `path` leads to, only when it is still `chosen` (SCU-01, SCU-02):
/// same resolved path, same identity, before and after the open. A link pointed elsewhere, even
/// to a file inside the worktree, is `Repointed`; the choice no longer applies.
pub fn open_chosen(
    worktree: &Path,
    path: &Path,
    chosen: &Destination,
) -> Result<File, ExternalError> {
    open_chosen_with(worktree, path, chosen, || between_hook(path, 0))
}

/// `open_chosen` with a hook between the open and the second check; the swap tests use it.
fn open_chosen_with(
    worktree: &Path,
    path: &Path,
    chosen: &Destination,
    between: impl FnOnce(),
) -> Result<File, ExternalError> {
    let same = |worktree: &Path| match destination(worktree, path) {
        Ok(now) if now == *chosen => Ok(()),
        Ok(_) | Err(ExternalError::NotExternal | ExternalError::NotAFile) => {
            Err(ExternalError::Repointed)
        }
        Err(e) => Err(e),
    };
    same(worktree)?;
    // Without waiting: a named pipe swapped in here has another identity and is refused below.
    let file = match open_nonblocking(&chosen.path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ExternalError::Repointed),
        Err(e) => return Err(e.into()),
    };
    between();
    if file_id(&file)? != chosen.id {
        return Err(ExternalError::Repointed);
    }
    same(worktree)?;
    Ok(file)
}

/// The bytes of the external file `path` leads to, only when it is still `chosen`.
pub fn read_chosen(
    worktree: &Path,
    path: &Path,
    chosen: &Destination,
) -> Result<Vec<u8>, ExternalError> {
    let mut file = open_chosen(worktree, path, chosen)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree {
        _tmp: tempfile::TempDir,
        work: PathBuf,
        away: PathBuf,
    }

    /// A worktree with `inside.md` and a folder elsewhere with `outside.md`.
    fn tree() -> Tree {
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join("work");
        let away = tmp.path().join("away");
        fs::create_dir_all(work.join(".specs/features/a")).unwrap();
        fs::create_dir_all(&away).unwrap();
        fs::write(work.join(".specs/features/a/inside.md"), "inside").unwrap();
        fs::write(away.join("outside.md"), "outside").unwrap();
        Tree {
            _tmp: tmp,
            work,
            away,
        }
    }

    #[cfg(unix)]
    fn link(target: &Path, at: &Path) {
        std::os::unix::fs::symlink(target, at).unwrap();
    }

    #[test]
    fn a_plain_file_inside_is_read_as_today() {
        let t = tree();
        let p = t.work.join(".specs/features/a/inside.md");
        assert!(matches!(check(&t.work, &p), Scope::Inside(_)));
        assert_eq!(read(&t.work, &p).unwrap(), b"inside");
    }

    #[test]
    fn a_missing_file_is_missing_not_broken() {
        let t = tree();
        let p = t.work.join(".specs/features/a/gone.md");
        assert_eq!(check(&t.work, &p), Scope::Missing);
        assert!(matches!(read(&t.work, &p), Err(ScopeError::Missing)));
        assert_eq!(read_if_present(&t.work, &p).unwrap(), None);
    }

    #[test]
    fn a_path_through_dot_dot_that_leaves_the_worktree_is_outside() {
        let t = tree();
        let p = t.work.join("../away/outside.md");
        assert_eq!(check(&t.work, &p), Scope::Outside);
        assert!(matches!(read(&t.work, &p), Err(ScopeError::Outside)));
    }

    #[cfg(unix)]
    #[test]
    fn links_inside_outside_and_broken_each_have_their_state() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        link(&dir.join("inside.md"), &dir.join("internal.md"));
        link(&t.away.join("outside.md"), &dir.join("external.md"));
        link(&t.away.join("outside.png"), &dir.join("external.png"));
        fs::write(t.away.join("outside.png"), [0x89, b'P', b'N', b'G']).unwrap();
        link(&dir.join("nothing.md"), &dir.join("broken.md"));

        // SCP-01: an internal link works as today.
        assert_eq!(read(&t.work, &dir.join("internal.md")).unwrap(), b"inside");
        // SCP-02: an external target is not read, Markdown or image.
        for name in ["external.md", "external.png"] {
            assert_eq!(check(&t.work, &dir.join(name)), Scope::Outside, "{name}");
            assert!(matches!(
                read(&t.work, &dir.join(name)),
                Err(ScopeError::Outside)
            ));
        }
        // SCP-03: a broken link has its own state and nothing is created at its target.
        assert_eq!(check(&t.work, &dir.join("broken.md")), Scope::Broken);
        assert!(matches!(
            read(&t.work, &dir.join("broken.md")),
            Err(ScopeError::Broken)
        ));
        assert!(!dir.join("nothing.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_link_out_of_the_worktree_makes_its_files_outside() {
        let t = tree();
        link(&t.away, &t.work.join(".specs/features/a/assets"));
        let p = t.work.join(".specs/features/a/assets/outside.md");
        assert_eq!(check(&t.work, &p), Scope::Outside);
    }

    #[cfg(unix)]
    #[test]
    fn a_loop_of_links_is_broken() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        link(&dir.join("b.md"), &dir.join("a.md"));
        link(&dir.join("a.md"), &dir.join("b.md"));
        assert_eq!(check(&t.work, &dir.join("a.md")), Scope::Broken);
    }

    /// SCP-04: the link is pointed out of the worktree after the check, before the use. The open
    /// file is not the one the path leads to now, so the read is refused.
    #[cfg(unix)]
    #[test]
    fn a_target_swapped_after_the_check_is_checked_again() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        let l = dir.join("moving.md");
        link(&dir.join("inside.md"), &l);
        let swap = |_| {
            fs::remove_file(&l).unwrap();
            link(&t.away.join("outside.md"), &l);
        };
        assert!(matches!(
            open_checked_with(&t.work, &l, swap),
            Err(ScopeError::Outside)
        ));

        // Swapped to another file inside: the second check sees a different identity, checks
        // again and opens the new target.
        fs::remove_file(&l).unwrap();
        link(&dir.join("inside.md"), &l);
        fs::write(dir.join("other.md"), "other").unwrap();
        let mut swapped = false;
        let (mut f, real, _) = open_checked_with(&t.work, &l, |_| {
            if !swapped {
                swapped = true;
                fs::remove_file(&l).unwrap();
                link(&dir.join("other.md"), &l);
            }
        })
        .unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        assert_eq!(s, "other");
        assert!(real.ends_with("other.md"));
    }

    /// A target that changes on every attempt is given up, never read.
    #[cfg(unix)]
    #[test]
    fn a_target_that_never_settles_is_refused() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        fs::write(dir.join("one.md"), "1").unwrap();
        fs::write(dir.join("two.md"), "2").unwrap();
        let l = dir.join("flip.md");
        link(&dir.join("one.md"), &l);
        let mut n = 0;
        let r = open_checked_with(&t.work, &l, |_| {
            n += 1;
            fs::remove_file(&l).unwrap();
            let next = if n % 2 == 1 { "two.md" } else { "one.md" };
            link(&dir.join(next), &l);
        });
        assert!(matches!(r, Err(ScopeError::Changed)));
    }

    /// A named pipe or a socket in a spec folder is refused at once: the open does not wait for a
    /// writer that never comes.
    #[cfg(unix)]
    #[test]
    fn a_named_pipe_or_socket_is_refused_without_waiting() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        pipe::make(&dir.join("pipe.md"));
        let _socket = std::os::unix::net::UnixListener::bind(dir.join("socket.md")).unwrap();
        link(&dir.join("pipe.md"), &dir.join("to-pipe.md"));
        for name in ["pipe.md", "socket.md", "to-pipe.md"] {
            let (work, p) = (t.work.clone(), dir.join(name));
            let r = pipe::within(move || read(&work, &p).map(|_| ()));
            assert!(matches!(r, Err(ScopeError::NotAFile)), "{name}: {r:?}");
        }
        assert!(matches!(read(&t.work, &dir), Err(ScopeError::NotAFile)));
    }

    /// A named pipe swapped in for the file after the open: the second check reads only its
    /// metadata, so it does not wait on it either, and the read is refused.
    #[cfg(unix)]
    #[test]
    fn a_named_pipe_swapped_in_after_the_open_is_refused_without_waiting() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        pipe::make(&dir.join("pipe.md"));
        let l = dir.join("moving.md");
        link(&dir.join("inside.md"), &l);
        let (work, pipe_at) = (t.work.clone(), dir.join("pipe.md"));
        let r = pipe::within(move || {
            open_checked_with(&work, &l, |_| {
                if fs::read_link(&l).is_ok_and(|to| to != pipe_at) {
                    fs::remove_file(&l).unwrap();
                    link(&pipe_at, &l);
                }
            })
            .map(|_| ())
        });
        assert!(matches!(r, Err(ScopeError::NotAFile)), "{r:?}");
    }

    /// SCU-01, SCU-04, SCU-05 (core): an internal link has no external destination; an external
    /// one has its destination resolved without being read, and is read only through the
    /// choice; a broken one has its own error and its target is not created.
    #[cfg(unix)]
    #[test]
    fn external_destinations_are_resolved_and_read_only_when_chosen() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        link(&dir.join("inside.md"), &dir.join("internal.md"));
        link(&t.away.join("outside.md"), &dir.join("external.md"));
        link(&dir.join("nothing.md"), &dir.join("broken.md"));

        assert!(matches!(
            destination(&t.work, &dir.join("internal.md")),
            Err(ExternalError::NotExternal)
        ));
        assert!(matches!(
            destination(&t.work, &dir.join("inside.md")),
            Err(ExternalError::NotExternal)
        ));

        let d = destination(&t.work, &dir.join("external.md")).unwrap();
        assert_eq!(d.path, t.away.join("outside.md").canonicalize().unwrap());
        assert_eq!(d.token(), d.clone().token());
        assert_eq!(
            link_text(&dir.join("external.md")).unwrap(),
            t.away.join("outside.md")
        );
        // The plain read still refuses it: only the chosen read opens it.
        assert!(matches!(
            read(&t.work, &dir.join("external.md")),
            Err(ScopeError::Outside)
        ));
        assert_eq!(
            read_chosen(&t.work, &dir.join("external.md"), &d).unwrap(),
            b"outside"
        );

        assert!(matches!(
            destination(&t.work, &dir.join("broken.md")),
            Err(ExternalError::Broken)
        ));
        assert_eq!(
            link_text(&dir.join("broken.md")).unwrap(),
            dir.join("nothing.md")
        );
        assert!(!dir.join("nothing.md").exists());
        assert!(matches!(
            destination(&t.work, &dir.join("gone.md")),
            Err(ExternalError::Missing)
        ));
        // A folder out of the worktree is not offered.
        link(&t.away, &dir.join("folder"));
        assert!(matches!(
            destination(&t.work, &dir.join("folder")),
            Err(ExternalError::NotAFile)
        ));
    }

    /// SCU-02 (core): a choice is for one destination. Repointing the link to another external
    /// file, to a file inside, or replacing the destination file (new identity at the same
    /// path) makes it invalid; a broken link stays broken.
    #[cfg(unix)]
    #[test]
    fn a_choice_does_not_follow_a_repointed_link() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        let l = dir.join("external.md");
        link(&t.away.join("outside.md"), &l);
        fs::write(t.away.join("other.md"), "other").unwrap();
        let chosen = destination(&t.work, &l).unwrap();

        let repoint = |to: &Path| {
            fs::remove_file(&l).unwrap();
            link(to, &l);
        };
        repoint(&t.away.join("other.md"));
        assert_ne!(destination(&t.work, &l).unwrap().token(), chosen.token());
        assert!(matches!(
            read_chosen(&t.work, &l, &chosen),
            Err(ExternalError::Repointed)
        ));
        repoint(&dir.join("inside.md"));
        assert!(matches!(
            read_chosen(&t.work, &l, &chosen),
            Err(ExternalError::Repointed)
        ));
        repoint(&t.away.join("missing.md"));
        assert!(matches!(
            read_chosen(&t.work, &l, &chosen),
            Err(ExternalError::Broken)
        ));

        // Same path, another file: the identity tells them apart.
        repoint(&t.away.join("outside.md"));
        assert!(read_chosen(&t.work, &l, &chosen).is_ok());
        // Written before the old one goes, so the inode cannot be reused.
        fs::write(t.away.join("replacement.md"), "new").unwrap();
        fs::rename(t.away.join("replacement.md"), t.away.join("outside.md")).unwrap();
        assert!(matches!(
            read_chosen(&t.work, &l, &chosen),
            Err(ExternalError::Repointed)
        ));
    }

    /// The link is repointed between the open and the second check: the chosen read refuses it.
    #[cfg(unix)]
    #[test]
    fn a_chosen_read_swapped_after_the_open_is_refused() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        let l = dir.join("external.md");
        link(&t.away.join("outside.md"), &l);
        fs::write(t.away.join("other.md"), "other").unwrap();
        let chosen = destination(&t.work, &l).unwrap();
        let r = open_chosen_with(&t.work, &l, &chosen, || {
            fs::remove_file(&l).unwrap();
            link(&t.away.join("other.md"), &l);
        });
        assert!(matches!(r, Err(ExternalError::Repointed)));
    }

    /// SCU-05 on Windows: a junction out of the worktree gives an external destination read only
    /// through the choice; a junction inside has none; a re-pointed junction voids the choice.
    #[cfg(windows)]
    #[test]
    fn junction_destinations_follow_the_same_policy() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        folder_link::make(&t.away, &dir.join("assets"));
        let p = dir.join("assets").join("outside.md");
        let chosen = destination(&t.work, &p).unwrap();
        assert!(matches!(read(&t.work, &p), Err(ScopeError::Outside)));
        assert_eq!(read_chosen(&t.work, &p, &chosen).unwrap(), b"outside");

        fs::create_dir_all(t.work.join("shared")).unwrap();
        fs::write(t.work.join("shared/outside.md"), "note").unwrap();
        folder_link::make(&t.work.join("shared"), &dir.join("shared"));
        assert!(matches!(
            destination(&t.work, &dir.join("shared").join("outside.md")),
            Err(ExternalError::NotExternal)
        ));

        fs::remove_dir(dir.join("assets")).unwrap();
        fs::create_dir_all(t.away.join("elsewhere")).unwrap();
        fs::write(t.away.join("elsewhere/outside.md"), "elsewhere").unwrap();
        folder_link::make(&t.away.join("elsewhere"), &dir.join("assets"));
        assert!(matches!(
            read_chosen(&t.work, &p, &chosen),
            Err(ExternalError::Repointed)
        ));

        fs::create_dir_all(t.away.join("gone")).unwrap();
        folder_link::make(&t.away.join("gone"), &dir.join("dangling"));
        fs::remove_dir(t.away.join("gone")).unwrap();
        assert!(matches!(
            destination(&t.work, &dir.join("dangling").join("x.md")),
            Err(ExternalError::Missing | ExternalError::Broken)
        ));
    }

    /// SCP-06 on Windows: a junction that leads out of the worktree makes its files outside;
    /// one that stays inside works as today.
    #[cfg(windows)]
    #[test]
    fn junctions_out_of_the_worktree_are_outside() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        folder_link::make(&t.away, &dir.join("assets"));
        assert_eq!(
            check(&t.work, &dir.join("assets").join("outside.md")),
            Scope::Outside
        );
        assert!(matches!(
            read(&t.work, &dir.join("assets").join("outside.md")),
            Err(ScopeError::Outside)
        ));

        fs::create_dir_all(t.work.join("shared")).unwrap();
        fs::write(t.work.join("shared/note.md"), "note").unwrap();
        folder_link::make(&t.work.join("shared"), &dir.join("shared"));
        assert_eq!(
            read(&t.work, &dir.join("shared").join("note.md")).unwrap(),
            b"note"
        );

        // A junction whose target was removed is broken.
        fs::create_dir_all(t.away.join("gone")).unwrap();
        folder_link::make(&t.away.join("gone"), &dir.join("dangling"));
        fs::remove_dir(t.away.join("gone")).unwrap();
        assert_eq!(check(&t.work, &dir.join("dangling")), Scope::Broken);
    }
}
