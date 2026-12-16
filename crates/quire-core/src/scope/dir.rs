//! Folders of a worktree, listed and changed through an open handle (SKI-51, ESC-01 to ESC-04).
//!
//! Checking a folder by its path and then listing it by its path leaves a moment in which the
//! folder can become a link to somewhere else. So [`Dir::open`] opens the folder first, proves
//! that what it opened is inside the worktree, and everything after that (names, sizes, times,
//! removal) goes through that handle: it keeps meaning the same folder whatever its path leads
//! to later.
//!
//! The proof, with the root of the worktree resolved once:
//!
//! - **Unix**: the resolved path holds no link, so it is walked one name at a time with
//!   `O_NOFOLLOW`, on Linux from `/` and elsewhere from the root. A link put on the way makes the
//!   open fail instead of being followed.
//! - **Windows**: the system says where the open handle really is, and that must be the resolved
//!   path, inside the root.
//!
//! Then the path asked for must still lead to the folder that was opened; if not, it is tried
//! again and given up as [`ScopeError::Changed`].
//!
//! What remains: a folder moved out of the worktree *after* it was opened is still listed, with
//! what it held while inside. And on Unix a file is removed by name inside the open folder,
//! because there is no removal by file handle: [`Dir::remove`] gives it a name nobody knows
//! first, and says what is left.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{ATTEMPTS, FileId, Scope, ScopeError, between_hook, check_in, pin};
use crate::write::is_set_apart;

/// What an entry of a folder is, without following it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    /// A symbolic link or, on Windows, a junction.
    Link,
    /// A named pipe, socket or device: never opened (SKI-49).
    Special,
}

/// What an entry of a folder is to a spec: a link counts as what it leads to, when that is
/// inside the worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    File,
    Folder,
    Special,
    /// A link that leads out of the worktree. Nothing about its target is known.
    Outside,
    /// A link that leads nowhere.
    Broken,
    /// Gone since the listing.
    Missing,
}

/// An entry opened without following it ([`Dir::plain`]).
#[derive(Debug)]
pub enum Plain {
    Folder(Dir),
    /// A regular file, open for reading.
    File(File),
    /// A link, named pipe, socket or device. It was not opened, and where a link leads was not
    /// asked.
    Other,
}

/// Size and time of an entry, and which one it is.
#[derive(Debug, Clone, Copy)]
pub struct Stat {
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub kind: Kind,
    /// `None` when the file system does not tell its files apart.
    id: Option<FileId>,
}

/// Why [`Dir::remove`] left a file alone.
#[derive(Debug, thiserror::Error)]
pub enum RemoveError {
    /// The entry, or the folder, is not the one the token was made for, or the file system
    /// cannot tell.
    #[error("it is not the file that was listed")]
    Changed,
    /// The entry has the name an earlier removal gave it and stopped halfway, so it may be a file
    /// of the person: only the person removes it or gives its name back (ESC-02).
    #[error("an interrupted removal left this name, and it may be a file of yours: Quire keeps it")]
    SetApart,
    /// Unix: the file system cannot rename without the risk of replacing another file, so a file
    /// cannot be told from one that takes its place (ESC-02).
    #[error("this file system cannot set a file apart without risking another one")]
    Unsupported,
    /// Unix: nothing was removed, but an entry of the folder was left with a new name: the name it
    /// had was taken before it could be put back, or the system refused to remove it.
    #[error("nothing was removed, and an entry of the folder is now called {name} ({why})")]
    Left { name: String, why: String },
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// An open folder, proven to be inside a worktree (see the module documentation).
#[derive(Debug)]
pub struct Dir {
    handle: File,
    root: PathBuf,
    real: PathBuf,
}

impl Dir {
    /// Opens the folder `path` of `worktree`, or says why it is refused: out of the worktree, a
    /// broken link, not a folder, not readable, or changing while it was opened. A link to a
    /// folder of the same worktree is followed.
    pub fn open(worktree: &Path, path: &Path) -> Result<Self, ScopeError> {
        let held = pin::over(worktree, path);
        if held.any() {
            between_hook(path, pin::BEFORE);
        }
        let root = worktree.canonicalize().map_err(|_| ScopeError::Missing);
        held.judge(root.and_then(|root| Self::open_held(root, path, &held)))
    }

    /// [`Dir::open`] under a root that was resolved before, and is not resolved again: were it, or
    /// a folder above it, a link by now, what that leads to would pass for the root.
    pub(crate) fn open_in(root: &Path, path: &Path) -> Result<Self, ScopeError> {
        between_hook(path, pin::BEFORE);
        let held = pin::over(root, path);
        held.judge(Self::open_held(root.to_path_buf(), path, &held))
    }

    fn open_held(root: PathBuf, path: &Path, held: &pin::Held) -> Result<Self, ScopeError> {
        for attempt in 0..ATTEMPTS {
            let real = inside(&root, path)?;
            let handle = match held.folder(&root, &real) {
                Ok(handle) => handle,
                Err(e) => match fs::metadata(&real) {
                    Ok(m) if !m.is_dir() => return Err(ScopeError::NotAFolder),
                    // Removed, or a link now: look again at where the path leads.
                    _ if sys::moved(&e) => continue,
                    _ => return Err(e.into()),
                },
            };
            between_hook(path, attempt);
            if inside(&root, path)? == real && sys::is_at(&handle, &real)? {
                return Ok(Self { handle, root, real });
            }
        }
        Err(ScopeError::Changed)
    }

    /// Opens the folder `name` of this one. A link is refused, even one that stays inside: it
    /// is not the folder that was listed.
    pub fn child(&self, name: &OsStr) -> Result<Self, ScopeError> {
        let real = self.real.join(single(name)?);
        between_hook(&real, 0);
        let opened = sys::open_child(&self.handle, &real, name);
        pin::over(&self.root, &real).confirm()?;
        match opened {
            Ok(handle) => Ok(Self {
                handle,
                root: self.root.clone(),
                real,
            }),
            // A link by now, or gone: say which.
            Err(e) if sys::moved(&e) => {
                inside(&self.root, &real)?;
                Err(ScopeError::Changed)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Opens the entry `name` of this folder when it is a folder or a regular file itself, or
    /// `None` when there is none. A link is never followed, not even to say where it leads, so a
    /// target outside, or on another machine, is not asked for.
    pub fn plain(&self, name: &OsStr) -> io::Result<Option<Plain>> {
        let name = single(name)?;
        let at = self.real.join(name);
        between_hook(&at, 0);
        let opened = sys::open_plain(&self.handle, &at, name);
        // Only noted in the pin: what was opened is of the folder already open.
        let _ = pin::over(&self.root, &at).confirm();
        let opened = match opened {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            opened => opened?,
        };
        Ok(Some(match opened {
            Some((handle, real, true)) => Plain::Folder(Self {
                handle,
                root: self.root.clone(),
                real,
            }),
            Some((file, _, false)) => Plain::File(file),
            None => Plain::Other,
        }))
    }

    /// Where the folder is, with every link resolved.
    pub fn path(&self) -> &Path {
        &self.real
    }

    /// Where the link `name` of this folder leads, or the entry itself.
    pub fn check(&self, name: &OsStr) -> Scope {
        check_in(&self.root, &self.real.join(name))
    }

    /// The entries of the folder, sorted by name, read from the open folder.
    pub fn entries(&self) -> io::Result<Vec<(OsString, Kind)>> {
        #[cfg(test)]
        listed::note(&self.handle, &self.real);
        let mut out = sys::entries(&self.handle)?;
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// What the entry `name`, of kind `kind`, is to a spec.
    pub fn item(&self, name: &OsStr, kind: Kind) -> Item {
        match kind {
            Kind::File => Item::File,
            Kind::Folder => Item::Folder,
            Kind::Special => Item::Special,
            Kind::Link => match self.check(name) {
                Scope::Inside(real) => match fs::symlink_metadata(&real) {
                    Ok(m) if m.is_file() => Item::File,
                    Ok(m) if m.is_dir() => Item::Folder,
                    // Between the check and this look it became a link: not followed.
                    Ok(m) if m.is_symlink() => Item::Missing,
                    Ok(_) => Item::Special,
                    Err(_) => Item::Missing,
                },
                Scope::Outside => Item::Outside,
                Scope::Broken => Item::Broken,
                Scope::Missing => Item::Missing,
            },
        }
    }

    /// Size and time of the entry `name`, which is not followed.
    pub fn stat(&self, name: &OsStr) -> io::Result<Stat> {
        sys::stat(&self.handle, &self.real, single(name)?)
    }

    /// [`Dir::stat`] of the file `name`, or of the one the link `name` leads to inside the
    /// worktree, read from that file's own folder. `None` when it leads to no file.
    pub fn stat_file(&self, name: &OsStr) -> Option<Stat> {
        let stat = self.stat(name).ok()?;
        match stat.kind {
            Kind::File => Some(stat),
            Kind::Link => {
                let Scope::Inside(real) = self.check(name) else {
                    return None;
                };
                let target = Self::open_in(&self.root, real.parent()?)
                    .ok()?
                    .stat(real.file_name()?)
                    .ok()?;
                (target.kind == Kind::File).then_some(target)
            }
            Kind::Folder | Kind::Special => None,
        }
    }

    /// Identifies the regular file `name` of this folder for a later [`Dir::remove`]: the folder,
    /// the file, its size and its time. `None` when it is not a regular file, or when the file
    /// system cannot tell files apart.
    pub fn token(&self, name: &OsStr) -> io::Result<Option<String>> {
        let stat = self.stat(name)?;
        self.token_of(name, &stat)
    }

    fn token_of(&self, name: &OsStr, stat: &Stat) -> io::Result<Option<String>> {
        let (Some(folder), Some(id), Kind::File) =
            (sys::folder_id(&self.handle)?, stat.id, stat.kind)
        else {
            return Ok(None);
        };
        let mut s = std::collections::hash_map::DefaultHasher::new();
        (&self.real, folder, name, id, stat.len, stat.modified).hash(&mut s);
        Ok(Some(format!("{:016x}", s.finish())))
    }

    /// Removes the regular file `name` of this folder, only when it is still the one `token` was
    /// made for ([`Dir::token`]). A link is never followed nor removed.
    ///
    /// On Windows the file is opened, proven to be this one, and deleted by that handle. Unix has
    /// no such call, only a removal by name, so the entry is first renamed, never over another
    /// one, to a new random name of the pipeline's temporary files; it is checked again by that
    /// name, and only then removed:
    ///
    /// - something else that had taken the place gets its name back ([`RemoveError::Changed`]), or
    ///   keeps the new one when the old is taken by now ([`RemoveError::Left`]);
    /// - a crash in between leaves the new name;
    /// - a system or a file system without that rename refuses ([`RemoveError::Unsupported`]).
    ///
    /// Whatever is left with the new name may be a file of the person, and the name says nothing
    /// about what it was. So an entry that already has such a name ([`is_set_apart`]) is refused
    /// here, on every system and with any token ([`RemoveError::SetApart`]).
    ///
    /// What is left: whoever lists the folder in that instant, sees the random name and puts
    /// another file or link under it between the second check and the removal has that one
    /// removed. It can only be an entry of this same folder: a link is removed itself, never what
    /// it leads to, and a folder never is.
    pub fn remove(&self, name: &OsStr, token: &str) -> Result<(), RemoveError> {
        let name = single(name)?;
        if is_set_apart(&name.to_string_lossy()) {
            return Err(RemoveError::SetApart);
        }
        between_hook(&self.real.join(name), 0);
        sys::remove(&self.handle, &self.real, name, |stat| {
            Ok(self.token_of(name, stat)?.as_deref() == Some(token))
        })
    }
}

/// Every folder listed through [`Dir::entries`], for the tests that prove which ones never are:
/// where the open folder really was, as the system says it, not the path it was asked by.
#[cfg(test)]
pub(crate) mod listed {
    use std::fs::File;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    static LISTED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    pub(super) fn note(handle: &File, real: &Path) {
        #[cfg(target_os = "linux")]
        let at = {
            use std::os::fd::AsRawFd;
            std::fs::read_link(format!("/proc/self/fd/{}", handle.as_raw_fd()))
        };
        #[cfg(windows)]
        let at = quire_win_acl::folder::final_path(handle);
        #[cfg(not(any(target_os = "linux", windows)))]
        let at = {
            let _ = handle;
            Ok::<_, std::io::Error>(real.to_owned())
        };
        LISTED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(at.unwrap_or_else(|_| real.to_owned()));
    }

    /// The folders listed so far, by any thread, that are `at` or under it.
    pub(crate) fn under(at: &Path) -> Vec<PathBuf> {
        let all = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().filter(|p| p.starts_with(at)).cloned().collect()
    }
}

/// The resolved form of `path`, when it is inside `root` (already resolved).
fn inside(root: &Path, path: &Path) -> Result<PathBuf, ScopeError> {
    match check_in(root, path) {
        Scope::Inside(real) => Ok(real),
        Scope::Outside => Err(ScopeError::Outside),
        Scope::Broken => Err(ScopeError::Broken),
        Scope::Missing => Err(ScopeError::Missing),
    }
}

/// `name` when it is one plain name: no separator, not `..`.
fn single(name: &OsStr) -> io::Result<&OsStr> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(std::path::Component::Normal(only)), None) if only == name => Ok(name),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not the name of an entry",
        )),
    }
}

#[cfg(unix)]
pub(super) mod sys {
    use super::{ATTEMPTS, FileId, Kind, RemoveError, Stat, between_hook};
    use crate::write::{SET_APART, rename_new_in, temp_name};
    use std::ffi::{OsStr, OsString};
    use std::fs::File;
    use std::hash::{BuildHasher, Hasher, RandomState};
    use std::io;
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use rustix::fs::{AtFlags, FileType, Mode, OFlags};

    const FOLDER: OFlags = OFlags::DIRECTORY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::CLOEXEC);

    /// For the folders on the way: on Linux they need no read permission, only to be passed.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const PASS: OFlags = FOLDER.union(OFlags::PATH);
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const PASS: OFlags = FOLDER;

    /// For a file. It does not wait on a named pipe put there since the last look.
    const READ: OFlags = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);

    /// Opens `real` (resolved, inside `root`), following no link. On Linux not even above `root`:
    /// it starts at `/`. Elsewhere it starts at `root`, because passing a folder would ask for the
    /// permission to read it.
    pub(in crate::scope) fn open(root: &Path, real: &Path) -> io::Result<File> {
        let mut names = real.strip_prefix(root).map_err(io::Error::other)?;
        let mut top = root;
        if cfg!(any(target_os = "linux", target_os = "android"))
            && let Ok(all) = real.strip_prefix("/")
        {
            (top, names) = (Path::new("/"), all);
        }
        let names: Vec<&OsStr> = names.iter().collect();
        let flags = |last: bool| if last { FOLDER } else { PASS };
        let mut at = rustix::fs::open(top, flags(names.is_empty()), Mode::empty())?;
        for (i, name) in names.iter().enumerate() {
            at = rustix::fs::openat(&at, *name, flags(i + 1 == names.len()), Mode::empty())?;
        }
        Ok(File::from(at))
    }

    /// Opens the folder `at` itself, only to know which one it is and to open what is in it.
    pub(in crate::scope) fn stand(at: &Path) -> io::Result<File> {
        Ok(rustix::fs::open(at, PASS, Mode::empty())?.into())
    }

    /// Opens the folder `rest`, from the folder `top` down, following no link. Empty is `top`.
    pub(in crate::scope) fn open_folder_under(top: &File, rest: &Path) -> io::Result<File> {
        under(top, rest, FOLDER)
    }

    /// Opens the file `rest`, as [`open_folder_under`], without waiting on a named pipe.
    pub(in crate::scope) fn open_file_under(top: &File, rest: &Path) -> io::Result<File> {
        under(top, rest, READ)
    }

    fn under(top: &File, rest: &Path, last: OFlags) -> io::Result<File> {
        let name = rest.file_name().unwrap_or(OsStr::new("."));
        let mut way: Option<File> = None;
        for folder in rest.parent().unwrap_or(Path::new("")) {
            let at = way.as_ref().unwrap_or(top);
            way = Some(rustix::fs::openat(at, folder, PASS, Mode::empty())?.into());
        }
        let at = way.as_ref().unwrap_or(top);
        Ok(rustix::fs::openat(at, name, last, Mode::empty())?.into())
    }

    pub(super) fn open_child(dir: &File, _: &Path, name: &OsStr) -> io::Result<File> {
        Ok(rustix::fs::openat(dir, name, FOLDER, Mode::empty())?.into())
    }

    /// Opens the entry `name`, at `at`, and says whether it is a folder. `None` for a link and for
    /// what is neither a folder nor a regular file, which are not opened.
    pub(super) fn open_plain(
        dir: &File,
        at: &Path,
        name: &OsStr,
    ) -> io::Result<Option<(File, PathBuf, bool)>> {
        let flags = match stat(dir, at, name)?.kind {
            Kind::Folder => FOLDER,
            Kind::File => READ,
            Kind::Link | Kind::Special => return Ok(None),
        };
        let file = match rustix::fs::openat(dir, name, flags, Mode::empty()) {
            Ok(fd) => File::from(fd),
            Err(e) => {
                let e = io::Error::from(e);
                // A link by now.
                let link = matches!(e.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR));
                return if link { Ok(None) } else { Err(e) };
            }
        };
        let m = file.metadata()?;
        Ok((m.is_dir() || m.is_file()).then(|| (file, at.to_path_buf(), m.is_dir())))
    }

    /// Whether an open failed because the folder is gone, or is something else now.
    pub(super) fn moved(e: &io::Error) -> bool {
        matches!(
            e.raw_os_error(),
            Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP)
        )
    }

    /// Whether the open folder is the one at `real` now.
    pub(super) fn is_at(dir: &File, real: &Path) -> io::Result<bool> {
        let open = dir.metadata()?;
        Ok(std::fs::symlink_metadata(real)
            .is_ok_and(|now| (now.dev(), now.ino()) == (open.dev(), open.ino())))
    }

    pub(in crate::scope) fn folder_id(dir: &File) -> io::Result<Option<FileId>> {
        let m = dir.metadata()?;
        Ok((m.ino() != 0).then(|| FileId(m.dev(), m.ino())))
    }

    fn kind(t: FileType) -> Kind {
        match t {
            FileType::RegularFile => Kind::File,
            FileType::Directory => Kind::Folder,
            FileType::Symlink => Kind::Link,
            _ => Kind::Special,
        }
    }

    pub(super) fn entries(dir: &File) -> io::Result<Vec<(OsString, Kind)>> {
        let mut out = Vec::new();
        for entry in rustix::fs::Dir::read_from(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            let name = OsString::from_vec(name.to_vec());
            let kind = match entry.file_type() {
                // Some file systems do not say it in the listing.
                FileType::Unknown => match stat(dir, Path::new(""), &name) {
                    Ok(s) => s.kind,
                    Err(_) => continue,
                },
                t => kind(t),
            };
            out.push((name, kind));
        }
        Ok(out)
    }

    // The width and sign of these fields differ between systems.
    #[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
    pub(super) fn stat(dir: &File, _: &Path, name: &OsStr) -> io::Result<Stat> {
        let s = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let nanos = Duration::from_nanos(s.st_mtime_nsec as u64);
        let seconds = s.st_mtime as i64;
        let whole = Duration::from_secs(seconds.unsigned_abs());
        let modified = if seconds >= 0 {
            SystemTime::UNIX_EPOCH.checked_add(whole)
        } else {
            SystemTime::UNIX_EPOCH.checked_sub(whole)
        }
        .and_then(|t| t.checked_add(nanos));
        Ok(Stat {
            len: u64::try_from(s.st_size).unwrap_or(0),
            modified,
            kind: kind(FileType::from_raw_mode(s.st_mode)),
            id: (s.st_ino != 0).then_some(FileId(s.st_dev as u64, s.st_ino as u64)),
        })
    }

    /// See [`super::Dir::remove`].
    pub(super) fn remove(
        dir: &File,
        real: &Path,
        name: &OsStr,
        is_it: impl Fn(&Stat) -> io::Result<bool>,
    ) -> Result<(), RemoveError> {
        remove_with(dir, real, name, is_it, |from, to| {
            rename_new_in(dir, from.as_ref(), to.as_ref())
        })
    }

    /// [`remove`] with the rename that never replaces; a test gives one that a file system lacks.
    pub(super) fn remove_with(
        dir: &File,
        real: &Path,
        name: &OsStr,
        is_it: impl Fn(&Stat) -> io::Result<bool>,
        rename: impl Fn(&OsStr, &OsStr) -> io::Result<()>,
    ) -> Result<(), RemoveError> {
        if !is_it(&stat(dir, real, name)?)? {
            return Err(RemoveError::Changed);
        }
        between_hook(&real.join(name), 1);
        let apart = set_apart(name, &rename)?;
        between_hook(&real.join(&apart), 2);
        let left = |e: io::Error| match e.kind() {
            // Somebody moved it away: there is nothing of ours in the folder.
            io::ErrorKind::NotFound => RemoveError::Changed,
            _ => RemoveError::Left {
                name: apart.to_string_lossy().into_owned(),
                why: e.to_string(),
            },
        };
        if !matches!(stat(dir, real, &apart).and_then(|s| is_it(&s)), Ok(true)) {
            return Err(match rename(&apart, name) {
                Ok(()) => RemoveError::Changed,
                Err(e) => left(e),
            });
        }
        between_hook(&real.join(&apart), 3);
        rustix::fs::unlinkat(dir, &apart, AtFlags::empty()).map_err(|e| left(e.into()))
    }

    /// Renames `name` to a name that is new and cannot be guessed, and returns it.
    fn set_apart(
        name: &OsStr,
        rename: impl Fn(&OsStr, &OsStr) -> io::Result<()>,
    ) -> Result<OsString, RemoveError> {
        // `RandomState` takes its keys from the system's random source.
        let word = || RandomState::new().build_hasher().finish();
        let mut tries = 0;
        loop {
            let apart = OsString::from(temp_name(SET_APART, word() as u32, word()));
            match rename(name, &apart) {
                Ok(()) => return Ok(apart),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < ATTEMPTS => {
                    tries += 1;
                }
                Err(e) if e.kind() == io::ErrorKind::Unsupported => {
                    return Err(RemoveError::Unsupported);
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

#[cfg(windows)]
pub(super) mod sys {
    use super::{FileId, Kind, RemoveError, Stat};
    use quire_win_acl::folder::{self, ItemKind};
    use std::ffi::{OsStr, OsString};
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    const FILE_LIST_DIRECTORY: u32 = 0x0001;
    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    const DELETE: u32 = 0x0001_0000;
    /// Needed to open a folder.
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    /// Opens a link itself, not what it leads to.
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    fn gone() -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, "the folder is somewhere else now")
    }

    /// Opens the folder at `real` and proves with the handle that it is that one: a junction put
    /// on the way takes the open elsewhere, and the system says where.
    pub(in crate::scope) fn open(root: &Path, real: &Path) -> io::Result<File> {
        let dir = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS)
            .open(real)?;
        let there = folder::final_path(&dir)? == real;
        if !real.starts_with(root) || !there || !dir.metadata()?.is_dir() {
            return Err(gone());
        }
        Ok(dir)
    }

    /// Opens the folder `at` itself, only to know which one it is. A link is an error.
    pub(in crate::scope) fn stand(at: &Path) -> io::Result<File> {
        let dir = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(at)?;
        if dir.metadata()?.is_dir() {
            Ok(dir)
        } else {
            Err(gone())
        }
    }

    pub(super) fn open_child(_: &File, real: &Path, _: &OsStr) -> io::Result<File> {
        open(real, real)
    }

    /// Opens the entry `name` and says where it is and whether it is a folder. `None` for a link.
    /// The entry itself is opened, never what a link leads to, and the system has to place it in
    /// the open folder under this name, whatever its upper and lower case.
    pub(super) fn open_plain(
        dir: &File,
        _: &Path,
        name: &OsStr,
    ) -> io::Result<Option<(File, PathBuf, bool)>> {
        let folder = folder::final_path(dir)?;
        // The right to list a folder is the one to read a file.
        let file = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(folder.join(name))?;
        let m = file.metadata()?;
        if m.is_symlink() {
            return Ok(None);
        }
        let there = folder::final_path(&file)?;
        let lower = |n: &OsStr| n.to_string_lossy().to_lowercase();
        let here = there.parent() == Some(folder.as_path())
            && there.file_name().is_some_and(|n| lower(n) == lower(name));
        Ok(here.then(|| (file, there, m.is_dir())))
    }

    pub(super) fn moved(e: &io::Error) -> bool {
        matches!(
            e.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        )
    }

    /// Whether the open folder is the one at `real` now: the system still places it there, and
    /// what is there has the same identity.
    pub(super) fn is_at(dir: &File, real: &Path) -> io::Result<bool> {
        if folder::final_path(dir)? != real {
            return Ok(false);
        }
        let now = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(real);
        match now {
            Ok(now) => Ok(id(&now)? == id(dir)?),
            Err(e) if moved(&e) => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn id(file: &File) -> io::Result<Option<FileId>> {
        Ok(folder::identity(file)?.map(|(volume, index)| FileId(u64::from(volume), index)))
    }

    pub(in crate::scope) fn folder_id(dir: &File) -> io::Result<Option<FileId>> {
        id(dir)
    }

    pub(super) fn entries(dir: &File) -> io::Result<Vec<(OsString, Kind)>> {
        Ok(folder::list_open(dir)?
            .into_iter()
            .map(|(name, kind)| {
                let kind = match kind {
                    ItemKind::File => Kind::File,
                    ItemKind::Folder => Kind::Folder,
                    ItemKind::Link => Kind::Link,
                };
                (name, kind)
            })
            .collect())
    }

    /// Opens the entry `name` itself (a link is not followed) and proves it is in the open
    /// folder, wherever the path of the folder leads by now.
    fn open_entry(dir: &File, name: &OsStr, access: u32) -> io::Result<File> {
        let at = folder::final_path(dir)?.join(name);
        let file = OpenOptions::new()
            .access_mode(access | FILE_READ_ATTRIBUTES)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(&at)?;
        if folder::final_path(&file)? != at {
            return Err(gone());
        }
        Ok(file)
    }

    /// Read from the open entry: the one in the listing can carry the size and time of before
    /// the last write.
    fn stat_open(file: &File) -> io::Result<Stat> {
        let m = file.metadata()?;
        Ok(Stat {
            len: m.len(),
            modified: m.modified().ok(),
            kind: if m.is_symlink() {
                Kind::Link
            } else if m.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            },
            id: id(file)?,
        })
    }

    pub(super) fn stat(dir: &File, _: &Path, name: &OsStr) -> io::Result<Stat> {
        stat_open(&open_entry(dir, name, 0)?)
    }

    pub(super) fn remove(
        dir: &File,
        _: &Path,
        name: &OsStr,
        is_it: impl Fn(&Stat) -> io::Result<bool>,
    ) -> Result<(), RemoveError> {
        let file = open_entry(dir, name, DELETE)?;
        if !is_it(&stat_open(&file)?)? {
            return Err(RemoveError::Changed);
        }
        folder::delete_open(&file)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::{folder_link, swap_hook};
    use std::cell::Cell;

    struct Tree {
        _tmp: tempfile::TempDir,
        work: PathBuf,
        spec: PathBuf,
        away: PathBuf,
    }

    /// A worktree with the spec folder `a` (`spec.md`, `.quire.tmp`), and a folder elsewhere with
    /// files of the same names plus `secret.md`.
    fn tree() -> Tree {
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join("work");
        let spec = work.join(".specs/features/a");
        let away = tmp.path().join("away");
        fs::create_dir_all(&spec).unwrap();
        fs::create_dir_all(&away).unwrap();
        for dir in [&spec, &away] {
            fs::write(dir.join("spec.md"), "# a").unwrap();
            fs::write(dir.join(".quire.tmp"), "rest").unwrap();
        }
        fs::write(away.join("secret.md"), "secret").unwrap();
        Tree {
            _tmp: tmp,
            work,
            spec,
            away,
        }
    }

    fn names(dir: &Dir) -> Vec<String> {
        dir.entries()
            .unwrap()
            .into_iter()
            .map(|(n, _)| n.to_string_lossy().into_owned())
            .collect()
    }

    const TMP: &str = ".quire.tmp";

    fn token(dir: &Dir) -> String {
        dir.token(TMP.as_ref()).unwrap().expect("a token")
    }

    #[test]
    fn a_plain_folder_is_listed_with_what_each_entry_is() {
        let t = tree();
        fs::create_dir(t.spec.join("z.md")).unwrap();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        assert_eq!(
            dir.entries().unwrap(),
            [
                (TMP.into(), Kind::File),
                ("spec.md".into(), Kind::File),
                ("z.md".into(), Kind::Folder),
            ]
        );
        let stat = dir.stat("spec.md".as_ref()).unwrap();
        let meta = fs::metadata(t.spec.join("spec.md")).unwrap();
        assert_eq!((stat.len, stat.modified), (3, meta.modified().ok()));
    }

    /// ESC-04: a link to a folder of the same worktree keeps working.
    #[test]
    fn esc_04_a_link_inside_the_worktree_is_followed() {
        let t = tree();
        let l = t.work.join(".specs/features/b");
        folder_link::make(&t.spec, &l);
        assert_eq!(names(&Dir::open(&t.work, &l).unwrap()), [TMP, "spec.md"]);
    }

    /// ESC-01: the folder, or one on the way, leads out of the worktree.
    #[test]
    fn esc_01_a_folder_out_of_the_worktree_is_refused() {
        let t = tree();
        let l = t.work.join(".specs/features/out");
        folder_link::make(&t.away, &l);
        assert!(matches!(Dir::open(&t.work, &l), Err(ScopeError::Outside)));
        fs::create_dir(t.away.join("deep")).unwrap();
        let deep = l.join("deep");
        assert!(matches!(
            Dir::open(&t.work, &deep),
            Err(ScopeError::Outside)
        ));
    }

    #[test]
    fn a_missing_folder_a_file_and_a_dead_link_each_say_what_they_are() {
        let t = tree();
        let open = |p: &Path| Dir::open(&t.work, p).map(|_| ());
        assert!(matches!(open(&t.spec.join("no")), Err(ScopeError::Missing)));
        let file = t.spec.join("spec.md");
        assert!(matches!(open(&file), Err(ScopeError::NotAFolder)));
        let gone = t.work.join("gone");
        fs::create_dir(&gone).unwrap();
        let l = t.spec.join("dead");
        folder_link::make(&gone, &l);
        fs::remove_dir(&gone).unwrap();
        assert!(matches!(open(&l), Err(ScopeError::Broken)));
    }

    /// ESC-01: the folder becomes a link to outside between the open and the second look.
    #[test]
    fn esc_01_a_folder_swapped_while_it_is_opened_is_refused() {
        let t = tree();
        let (spec, away, done) = (t.spec.clone(), t.away.clone(), Cell::new(false));
        let _hook = swap_hook::install(move |_, _| {
            if !done.replace(true) {
                folder_link::swap(&away, &spec);
            }
        });
        assert!(matches!(
            Dir::open(&t.work, &t.spec),
            Err(ScopeError::Outside)
        ));
    }

    /// ESC-01, M1: the path was resolved, and the root, a folder above it or one below it is a
    /// link by the time it is opened. Nothing is opened through the link.
    #[test]
    fn esc_01_nothing_is_opened_through_a_link_not_even_above_the_root() {
        for level in ["", "up", "up/work", "up/work/sub", "up/work/sub/deep"] {
            let tmp = tempfile::tempdir().unwrap();
            let base = tmp.path().canonicalize().unwrap().join("base");
            let root = base.join("up").join("work");
            let real = root.join("sub").join("deep");
            fs::create_dir_all(&real).unwrap();
            assert!(sys::open(&root, &real).is_ok());
            // The folder moved aside is laid out as the one that was there.
            let at: PathBuf = base.join(level).components().collect();
            let aside = base.with_file_name("aside");
            fs::rename(&at, &aside).unwrap();
            folder_link::make(&aside, &at);
            assert!(fs::metadata(&real).unwrap().is_dir());
            assert!(sys::open(&root, &real).is_err(), "{level:?}");
        }
    }

    /// M1: a link inside the project is measured in the project that was opened, not in what its
    /// root leads to by then.
    #[cfg(unix)]
    #[test]
    fn esc_01_a_file_link_is_not_measured_under_a_root_swapped_meanwhile() {
        let t = tree();
        let work = t.work.canonicalize().unwrap();
        fs::create_dir(work.join("notes")).unwrap();
        fs::write(work.join("notes/a.md"), "in").unwrap();
        std::os::unix::fs::symlink(work.join("notes/a.md"), t.spec.join("l.md")).unwrap();
        fs::create_dir(t.away.join("notes")).unwrap();
        fs::write(t.away.join("notes/a.md"), "outside").unwrap();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        assert_eq!(dir.stat_file("l.md".as_ref()).map(|s| s.len), Some(2));
        let (at, away, done) = (work.clone(), t.away.clone(), Cell::new(false));
        let _hook = swap_hook::install(move |path, _| {
            if path.ends_with("notes") && !done.replace(true) {
                folder_link::swap(&away, &at);
            }
        });
        assert!(dir.stat_file("l.md".as_ref()).is_none());
    }

    /// ESC-01: the names come from the folder that was opened, whatever its path leads to later.
    #[test]
    fn esc_01_a_folder_swapped_after_it_was_opened_is_still_the_one_listed() {
        let t = tree();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        folder_link::swap(&t.away, &t.spec);
        assert_eq!(names(&dir), [TMP, "spec.md"]);
    }

    /// A folder that is another one on every look is given up.
    #[test]
    fn a_folder_that_never_settles_is_refused() {
        let t = tree();
        let spec = t.spec.clone();
        let _hook = swap_hook::install(move |_, n| {
            fs::rename(&spec, spec.with_file_name(format!("old-{n}"))).unwrap();
            fs::create_dir(&spec).unwrap();
        });
        let r = Dir::open(&t.work, &t.spec).map(|d| (d.path().to_owned(), names(&d)));
        assert!(matches!(r, Err(ScopeError::Changed)), "{r:?}");
    }

    /// ESC-01: the listing said "folder", and it is a link when it is opened.
    #[test]
    fn esc_01_a_child_folder_swapped_after_the_listing_is_refused() {
        let t = tree();
        let features = Dir::open(&t.work, t.spec.parent().unwrap()).unwrap();
        assert_eq!(features.entries().unwrap(), [("a".into(), Kind::Folder)]);
        folder_link::swap(&t.away, &t.spec);
        assert!(matches!(
            features.child("a".as_ref()),
            Err(ScopeError::Outside)
        ));
        assert!(matches!(
            features.child("../a".as_ref()),
            Err(ScopeError::Io(_))
        ));
    }

    /// ESC-03: what a link leads to outside is never measured.
    #[test]
    fn esc_03_nothing_is_known_about_an_entry_that_leads_outside() {
        let t = tree();
        folder_link::make(&t.away, &t.spec.join("out"));
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        assert_eq!(dir.item("out".as_ref(), Kind::Link), Item::Outside);
        assert!(dir.stat_file("out".as_ref()).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn files_behind_links_are_measured_only_inside() {
        let t = tree();
        let l = |target: &Path, name: &str| {
            std::os::unix::fs::symlink(target, t.spec.join(name)).unwrap();
        };
        l(&t.spec.join("spec.md"), "in.md");
        l(&t.away.join("secret.md"), "out.md");
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        assert_eq!(dir.stat_file("in.md".as_ref()).map(|s| s.len), Some(3));
        assert!(dir.stat_file("out.md".as_ref()).is_none());
    }

    /// An unreadable folder is a failure of the system, not an empty one.
    #[cfg(unix)]
    #[test]
    fn a_folder_without_permission_is_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let t = tree();
        let mode = |m| fs::set_permissions(&t.spec, fs::Permissions::from_mode(m)).unwrap();
        mode(0);
        let r = Dir::open(&t.work, &t.spec).map(|_| ());
        let root = fs::read_dir(&t.spec).is_ok();
        mode(0o755);
        assert!(root || matches!(r, Err(ScopeError::Io(_))), "{r:?}");
    }

    #[test]
    fn esc_02_the_file_listed_is_removed_and_nothing_else() {
        let t = tree();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        dir.remove(TMP.as_ref(), &token(&dir)).unwrap();
        assert_eq!(names(&dir), ["spec.md"]);
        assert!(t.away.join(TMP).exists());
    }

    /// ESC-02: the folder is swapped between the validation and the removal. The removal goes to
    /// the folder that was opened; the file of the same name outside stays.
    #[test]
    fn esc_02_a_folder_swapped_before_the_removal_never_takes_it_outside() {
        let t = tree();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        let token = token(&dir);
        let (spec, away) = (t.spec.clone(), t.away.clone());
        let _hook = swap_hook::install(move |_, n| {
            if n == 0 {
                folder_link::swap(&away, &spec);
            }
        });
        let _ = dir.remove(TMP.as_ref(), &token);
        assert_eq!(fs::read_to_string(t.away.join(TMP)).unwrap(), "rest");
        assert!(t.away.join("secret.md").exists());
    }

    /// ESC-02: the file is another one by now, or a link.
    #[test]
    fn esc_02_a_file_swapped_after_the_listing_is_not_removed() {
        let t = tree();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        let old = token(&dir);
        let at = t.spec.join(TMP);
        fs::rename(&at, t.spec.join("kept")).unwrap();
        fs::write(&at, "rest").unwrap();
        assert!(matches!(
            dir.remove(TMP.as_ref(), &old),
            Err(RemoveError::Changed)
        ));
        fs::remove_file(&at).unwrap();
        folder_link::make(&t.away, &at);
        assert!(dir.token(TMP.as_ref()).unwrap().is_none());
        assert!(matches!(
            dir.remove(TMP.as_ref(), &old),
            Err(RemoveError::Changed)
        ));
        assert!(fs::symlink_metadata(&at).is_ok() && t.away.join("secret.md").exists());
    }

    /// Moves the file at `at` aside, as `taken`, and puts something of the user in its place.
    #[cfg(unix)]
    fn take_the_place(t: &Tree, what: &str, at: &Path) {
        let _ = fs::rename(at, t.spec.join("taken"));
        match what {
            "file" => fs::write(at, "of the user").unwrap(),
            "folder" => {
                fs::create_dir(at).unwrap();
                fs::write(at.join("notes.md"), "of the user").unwrap();
            }
            "link to a file" => folder_link::make(&t.away.join("secret.md"), at),
            "link to a folder" => folder_link::make(&t.away, at),
            _ => unreachable!("{what}"),
        }
    }

    /// What [`take_the_place`] put at `at` is there, whole.
    #[cfg(unix)]
    fn in_place(t: &Tree, what: &str, at: &Path) -> bool {
        match what {
            "file" => fs::read_to_string(at).is_ok_and(|s| s == "of the user"),
            "folder" => fs::read_to_string(at.join("notes.md")).is_ok_and(|s| s == "of the user"),
            "link to a file" => fs::read_link(at).is_ok_and(|to| to == t.away.join("secret.md")),
            _ => fs::read_link(at).is_ok_and(|to| to == t.away),
        }
    }

    #[cfg(unix)]
    const PLACES: [&str; 4] = ["file", "folder", "link to a file", "link to a folder"];

    #[cfg(unix)]
    fn outside_is_whole(t: &Tree) -> bool {
        let read = |name: &str| fs::read_to_string(t.away.join(name)).unwrap_or_default();
        read("spec.md") == "# a" && read(TMP) == "rest" && read("secret.md") == "secret"
    }

    /// Removes [`TMP`], with `act` run once at each step from `1` on: the file was checked (1),
    /// was moved to a new name (2), was checked by that name (3). `act` gets the step and the
    /// path the file has in it.
    #[cfg(unix)]
    fn remove_while(t: &Tree, act: impl Fn(usize, &Path) + 'static) -> Result<(), RemoveError> {
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        let token = token(&dir);
        let _hook = swap_hook::install(move |path, n| {
            if n > 0 {
                act(n, path);
            }
        });
        dir.remove(TMP.as_ref(), &token)
    }

    /// The names of the spec folder now.
    #[cfg(unix)]
    fn left(t: &Tree) -> Vec<String> {
        names(&Dir::open(&t.work, &t.spec).unwrap())
    }

    /// ESC-02: something else takes the name after the file was checked. It is not removed, and
    /// keeps its name.
    #[cfg(unix)]
    #[test]
    fn esc_02_what_takes_the_place_after_the_check_is_not_removed() {
        for what in PLACES {
            let t = std::rc::Rc::new(tree());
            let in_hook = t.clone();
            let r = remove_while(&t, move |n, at| {
                if n == 1 {
                    take_the_place(&in_hook, what, at);
                }
            });
            assert!(matches!(r, Err(RemoveError::Changed)), "{what}: {r:?}");
            assert!(in_place(&t, what, &t.spec.join(TMP)), "{what}");
            assert_eq!(left(&t), [TMP, "spec.md", "taken"], "{what}");
            assert!(outside_is_whole(&t), "{what}");
        }
    }

    /// ESC-02: as above, and the name is taken again before what was there can be put back. Both
    /// are kept, and the error says the new name.
    #[cfg(unix)]
    #[test]
    fn esc_02_what_cannot_be_put_back_is_kept_under_the_new_name() {
        for what in PLACES {
            let t = std::rc::Rc::new(tree());
            let in_hook = t.clone();
            let r = remove_while(&t, move |n, at| match n {
                1 => take_the_place(&in_hook, what, at),
                _ => fs::write(in_hook.spec.join(TMP), "another").unwrap(),
            });
            let Err(RemoveError::Left { name, .. }) = &r else {
                panic!("{what}: {r:?}");
            };
            assert!(is_set_apart(name), "{name}");
            assert!(r.as_ref().unwrap_err().to_string().contains(name.as_str()));
            assert!(in_place(&t, what, &t.spec.join(name)), "{what}");
            let at = fs::read_to_string(t.spec.join(TMP)).unwrap();
            assert_eq!(at, "another", "{what}");
            assert_eq!(left(&t).len(), 4, "{what}: {:?}", left(&t));
            assert!(outside_is_whole(&t), "{what}");
        }
    }

    /// ESC-02: the name is taken while the right file is already set apart. The file goes, and
    /// what took the name stays.
    #[cfg(unix)]
    #[test]
    fn esc_02_what_takes_the_name_during_the_removal_is_kept() {
        for step in [2, 3] {
            for what in PLACES {
                let t = std::rc::Rc::new(tree());
                let in_hook = t.clone();
                let r = remove_while(&t, move |n, _| {
                    if n == step {
                        take_the_place(&in_hook, what, &in_hook.spec.join(TMP));
                    }
                });
                assert!(r.is_ok(), "{what}: {r:?}");
                assert!(in_place(&t, what, &t.spec.join(TMP)), "{what}");
                assert_eq!(left(&t), [TMP, "spec.md"], "{what}");
                assert!(outside_is_whole(&t), "{what}");
            }
        }
    }

    /// ESC-02: something else is put under the new name before it is checked: it is not removed.
    #[cfg(unix)]
    #[test]
    fn esc_02_what_takes_the_new_name_before_the_check_is_not_removed() {
        for what in PLACES {
            let t = std::rc::Rc::new(tree());
            let in_hook = t.clone();
            let r = remove_while(&t, move |n, at| {
                if n == 2 {
                    take_the_place(&in_hook, what, at);
                }
            });
            assert!(matches!(r, Err(RemoveError::Changed)), "{what}: {r:?}");
            assert!(in_place(&t, what, &t.spec.join(TMP)), "{what}");
            assert_eq!(left(&t), [TMP, "spec.md", "taken"], "{what}");
            assert!(outside_is_whole(&t), "{what}");
        }
        // Moved away, with nothing in its place.
        let t = tree();
        let aside = t.spec.join("taken");
        let r = remove_while(&t, move |n, at| {
            if n == 2 {
                fs::rename(at, &aside).unwrap();
            }
        });
        assert!(matches!(r, Err(RemoveError::Changed)), "{r:?}");
        assert_eq!(left(&t), ["spec.md", "taken"]);
    }

    /// ESC-02: an entry already set apart may be a file of the person: it is refused here, on every
    /// system, whoever asks and with the right token, also in the letters of a file system that
    /// ignores case.
    #[test]
    fn esc_02_what_was_set_apart_is_never_removed() {
        for name in [
            ".removing.quire-1-2.tmp",
            ".Removing.quire-1-3.tmp",
            ".removing.QUIRE-1-4.TMP",
        ] {
            let t = tree();
            fs::write(t.spec.join(name), "of the user").unwrap();
            let dir = Dir::open(&t.work, &t.spec).unwrap();
            let token = dir.token(name.as_ref()).unwrap().unwrap();
            let r = dir.remove(name.as_ref(), &token);
            assert!(matches!(r, Err(RemoveError::SetApart)), "{name}: {r:?}");
            assert_eq!(names(&dir).len(), 3, "{name}");
            let kept = fs::read_to_string(t.spec.join(name)).unwrap();
            assert_eq!(kept, "of the user", "{name}");
        }
    }

    /// The limit that remains on Unix: what is put under the random name after the last check. A
    /// file or a link there is removed, the link and not what it leads to; a folder is not.
    #[cfg(unix)]
    #[test]
    fn esc_02_the_last_instant_reaches_one_name_of_the_folder_and_nothing_outside() {
        for what in PLACES {
            let t = std::rc::Rc::new(tree());
            let in_hook = t.clone();
            let r = remove_while(&t, move |n, at| {
                if n == 3 {
                    take_the_place(&in_hook, what, at);
                }
            });
            if what == "folder" {
                let Err(RemoveError::Left { name, .. }) = &r else {
                    panic!("{r:?}");
                };
                assert!(in_place(&t, what, &t.spec.join(name)));
            } else {
                assert!(r.is_ok(), "{what}: {r:?}");
                assert_eq!(left(&t), ["spec.md", "taken"], "{what}");
            }
            assert_eq!(fs::read_to_string(t.spec.join("taken")).unwrap(), "rest");
            assert_eq!(fs::read_to_string(t.spec.join("spec.md")).unwrap(), "# a");
            assert!(outside_is_whole(&t), "{what}");
        }
    }

    /// ESC-02: without the rename that never replaces nothing is removed; a random name that is
    /// taken is tried again, a few times.
    #[cfg(unix)]
    #[test]
    fn esc_02_a_file_that_cannot_be_set_apart_is_not_removed() {
        let t = tree();
        let dir = Dir::open(&t.work, &t.spec).unwrap();
        let remove = |fails: usize, kind: io::ErrorKind| {
            let seen = std::cell::RefCell::new(std::collections::BTreeSet::new());
            let r = sys::remove_with(
                &dir.handle,
                &dir.real,
                TMP.as_ref(),
                |_| Ok(true),
                |from, to| {
                    assert!(seen.borrow_mut().insert(to.to_owned()), "a new name");
                    if seen.borrow().len() <= fails {
                        return Err(kind.into());
                    }
                    crate::write::rename_new_in(&dir.handle, from.as_ref(), to.as_ref())
                },
            );
            (r, names(&dir))
        };
        let (r, names) = remove(usize::MAX, io::ErrorKind::Unsupported);
        assert!(matches!(r, Err(RemoveError::Unsupported)), "{r:?}");
        assert_eq!(names, [TMP, "spec.md"]);
        let (r, names) = remove(usize::MAX, io::ErrorKind::AlreadyExists);
        assert!(matches!(r, Err(RemoveError::Io(_))), "{r:?}");
        assert_eq!(names, [TMP, "spec.md"]);
        let (r, names) = remove(1, io::ErrorKind::AlreadyExists);
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(names, ["spec.md"]);
    }
}
