//! The way from the volume to the folder of the state, judged one folder at a time with the
//! rules in [`crate::policy`], and held open while the state is in use. Safe code over the
//! functions of `win`, compiled on Windows only.
//!
//! **By identity.** Each folder is opened by name once, without following a redirection; what
//! is judged, narrowed and compared afterwards is that open object, not the name. A [`Route`]
//! keeps every folder of the way open and does not share deleting: as long as it lives, opening
//! one of them to delete or rename it fails ("the sharing check",
//! <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fsa/8c0e3f4f-0729-49f4-a14d-7f7add593819>;
//! a rename needs `DELETE`,
//! <https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-fsa/87f86c9b-6c2a-4803-84b7-131a74a434fa>),
//! so the names SQLite and `std` use later lead to the folders judged here.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_TRAVERSE, READ_CONTROL, WRITE_DAC,
};

use crate::policy::{self, Place};
use crate::win::{self, Identity, Security, User};
use crate::{Exposure, not_private, shared};

/// What reading the attributes, owner and list of an object takes. An open with these rights
/// alone takes no part in the sharing check, so it disturbs nobody.
const LOOK: u32 = READ_CONTROL | FILE_READ_ATTRIBUTES;
const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// How a folder of the state passes its entry on (a file passes nothing on).
const FOLDER: u8 = policy::OBJECT_INHERIT | policy::CONTAINER_INHERIT;

/// The folder of the state and every folder above it, judged and held open.
#[derive(Debug)]
pub struct Route {
    dir: PathBuf,
    id: Identity,
    /// From the volume root to the folder itself. Never read: what counts is that they are open.
    _held: Vec<File>,
}

impl Route {
    /// Judges the way to `dir` from its volume down and makes what is missing, private from the
    /// start. An existing `dir` and what is in it are narrowed to the user, unless an account
    /// outside the policy could have changed them.
    ///
    /// Everything that exists is judged before anything is made or changed, so a refusal
    /// ([`crate::Shared`], or [`crate::NotPrivate`] for what cannot be read) leaves the disk as
    /// it was.
    pub fn open(dir: &Path) -> io::Result<Self> {
        let user = User::current().map_err(not_private)?;
        let full = std::path::absolute(dir).map_err(not_private)?;
        let (drive, names) = split(&full).ok_or_else(|| shared(Exposure::Volume))?;
        let Some((state, above)) = names.split_last() else {
            return Err(shared(Exposure::Volume));
        };

        // Before anything is opened there: a share is not even connected to.
        policy::judge_drive(win::drive_type(&drive).map_err(not_private)?).map_err(shared)?;
        let mut path = verbatim(&drive);
        let root = hold(&path).map_err(unreadable)?;
        judge_volume(&path, &root)?;
        judge(&root, &user, Place::Ancestor, None)?;
        let volume = win::identity(&root).map_err(not_private)?.volume;
        let mut held = vec![root];
        for name in above {
            path.push(name);
            held.push(link(&path, &user, volume)?);
        }

        path.push(state);
        match narrow(&path, &user, volume) {
            // Missing. Made exclusively: `false` is one someone else made meanwhile.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !win::create_dir(&path, &user)? {
                    narrow(&path, &user, volume)?;
                }
            }
            done => done?,
        }
        let folder = hold(&path).map_err(unreadable)?;
        private(&folder, &user, Some(volume), FOLDER)?;
        let id = win::identity(&folder).map_err(not_private)?;
        held.push(folder);
        let route = Self {
            dir: dir.to_path_buf(),
            id,
            _held: held,
        };
        route.verify()?;
        Ok(route)
    }

    /// Whether the name of the folder, followed as SQLite and `std` follow it, still leads to
    /// the folder judged and held. Refused ([`Exposure::Redirected`]) when it does not.
    pub fn verify(&self) -> io::Result<()> {
        let now = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(SHARE_ALL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&self.dir)
            .and_then(|folder| win::identity(&folder))
            .map_err(not_private)?;
        if now != self.id {
            return Err(shared(Exposure::Redirected));
        }
        Ok(())
    }
}

/// Narrows the file at `path`, in the folder of a [`Route`], to the user: refused when its owner
/// or its list let an account outside the policy change it, or when it is a redirection;
/// nothing is done when it is private already.
pub fn protect(path: &Path) -> io::Result<()> {
    let user = User::current().map_err(not_private)?;
    let found = Found::at(path, &user, None).map_err(unreadable)?;
    found.narrow(&user).map_err(unreadable)
}

/// Makes the file at `path`, open for writing and private from the start. Fails when something
/// has that name already.
pub fn create_file(path: &Path) -> io::Result<File> {
    let user = User::current().map_err(not_private)?;
    let file = win::create_file(path, &user)?;
    // Read back through the new file itself: not every file system keeps the list it is given.
    if let Err(e) = private(&file, &user, None, 0) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(file)
}

/// What the access list of a path allows, as read back from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    /// The list does not take entries from the folder above.
    pub protected: bool,
    /// Number of entries in the list.
    pub entries: usize,
    /// Every entry allows, and only the user running the app (and there is at least one).
    pub owner_only: bool,
    /// The owner may own the state: the user, SYSTEM or Administrators.
    pub trusted_owner: bool,
}

/// The owner and access list of `path` (USR-04 checks).
pub fn access_of(path: &Path) -> io::Result<Access> {
    let user = User::current()?;
    let found = win::security(&open(path, LOOK, SHARE_ALL)?, &user)?;
    // No list at all gives everyone full access.
    let entries = found.entries.unwrap_or_default();
    Ok(Access {
        protected: found.protected,
        entries: entries.len(),
        owner_only: !entries.is_empty()
            && entries.iter().all(|e| {
                e.kind == policy::ACCESS_ALLOWED && e.principal == policy::Principal::User
            }),
        trusted_owner: policy::judge_owner(Place::Private, found.owner.as_ref()).is_ok(),
    })
}

/// The drive of an absolute path on a lettered disk (`C:\`) and the names below it. `None` for
/// any other path: a share (`\\server\…`, remote), a device or a volume without a letter.
fn split(full: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    let mut parts = full.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return None;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return None;
    };
    if parts.next() != Some(Component::RootDir) {
        return None;
    }
    let names = parts
        .map(|part| match part {
            Component::Normal(name) => Some(name.to_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some((
        PathBuf::from(format!("{}:\\", char::from(letter).to_ascii_uppercase())),
        names,
    ))
}

/// `drive` (`C:\`) in the form that takes names as they are and of any length (`\\?\C:\`).
fn verbatim(drive: &Path) -> PathBuf {
    let mut name = OsString::from(r"\\?\");
    name.push(drive);
    PathBuf::from(name)
}

/// The opened `root` of a fixed disk: under its own letter (a substituted drive passes for a
/// fixed one and leads elsewhere, through folders nobody judged), and one that keeps and
/// enforces access lists.
fn judge_volume(verbatim: &Path, root: &File) -> io::Result<()> {
    let same = win::final_path(root)
        .is_ok_and(|leads| leads.as_os_str().eq_ignore_ascii_case(verbatim.as_os_str()));
    if !same || !win::keeps_lists(root).map_err(not_private)? {
        return Err(shared(Exposure::Volume));
    }
    Ok(())
}

/// Opens `path` itself, also when it is a redirection, without changing it.
fn open(path: &Path, access: u32, share: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(access)
        .share_mode(share)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// [`open`], again for up to half a second while someone else has `path` open in a way that
/// excludes this one (a scanner, an indexer); then [`Exposure::InUse`].
fn open_alone(path: &Path, access: u32, share: u32) -> io::Result<File> {
    for _ in 0..10 {
        match open(path, access, share) {
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
    Err(shared(Exposure::InUse))
}

/// Opens a folder of the way so that it can be neither deleted nor renamed until closed.
/// `FILE_TRAVERSE` is what makes the open count in the sharing check.
fn hold(path: &Path) -> io::Result<File> {
    open_alone(
        path,
        FILE_TRAVERSE | LOOK,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
    )
}

/// The folder at `path`, above the state: judged, or made private when it is missing.
fn link(path: &Path, user: &User, volume: u64) -> io::Result<File> {
    let folder = match hold(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Exclusively: `false` is a folder someone else made meanwhile, judged as found.
            let made = win::create_dir(path, user)?;
            let folder = hold(path).map_err(unreadable)?;
            if made {
                private(&folder, user, Some(volume), FOLDER)?;
            }
            folder
        }
        other => other.map_err(unreadable)?,
    };
    if !folder.metadata().map_err(not_private)?.is_dir() {
        // A redirection says it is no folder: it is refused as what it is.
        judge(&folder, user, Place::Ancestor, Some(volume))?;
        return Err(io::ErrorKind::NotADirectory.into());
    }
    judge(&folder, user, Place::Ancestor, Some(volume))?;
    Ok(folder)
}

/// Judges an open object: a redirection, another volume than `volume`, or an owner or a list
/// that the rules for `place` refuse.
fn judge(file: &File, user: &User, place: Place, volume: Option<u64>) -> io::Result<Security> {
    let attributes = file.metadata().map_err(not_private)?.file_attributes();
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(shared(Exposure::Redirected));
    }
    if let Some(volume) = volume
        && win::identity(file).map_err(not_private)?.volume != volume
    {
        return Err(shared(Exposure::Volume));
    }
    let security = win::security(file, user).map_err(not_private)?;
    policy::judge_owner(place, security.owner.as_ref()).map_err(shared)?;
    policy::judge_list(place, security.entries.as_deref()).map_err(shared)?;
    Ok(security)
}

/// Whether an object has the list the app gives, taking nothing from the folder above.
fn is_settled(security: &Security, inherit: u8) -> bool {
    security.protected
        && security
            .entries
            .as_deref()
            .is_some_and(|entries| policy::is_owner_only(entries, inherit))
}

/// Judges an object of the state in use: private, and with the list the app gives.
fn private(file: &File, user: &User, volume: Option<u64>, inherit: u8) -> io::Result<()> {
    let security = judge(file, user, Place::Private, volume)?;
    if !is_settled(&security, inherit) {
        return Err(shared(Exposure::Entry));
    }
    Ok(())
}

/// An object of the state that was there already, judged and not yet narrowed.
struct Found {
    path: PathBuf,
    file: File,
    security: Security,
    inherit: u8,
}

impl Found {
    fn at(path: &Path, user: &User, volume: Option<u64>) -> io::Result<Self> {
        let file = open(path, LOOK, SHARE_ALL)?;
        let security = judge(&file, user, Place::Found, volume)?;
        let folder = file.metadata().map_err(not_private)?.is_dir();
        Ok(Self {
            path: path.to_path_buf(),
            file,
            security,
            inherit: if folder { FOLDER } else { 0 },
        })
    }

    /// Gives it the owner-only list, replacing whatever it had.
    ///
    /// A list only counts when an object is opened: whoever could read it may have it open, and
    /// would go on reading after it is narrowed. So one that others could read must be open
    /// nowhere else: refused ([`Exposure::InUse`]) otherwise.
    fn narrow(&self, user: &User) -> io::Result<()> {
        if is_settled(&self.security, self.inherit) {
            return Ok(());
        }
        let readable =
            policy::judge_list(Place::Private, self.security.entries.as_deref()).is_err();
        let access = FILE_READ_DATA | WRITE_DAC | LOOK;
        let alone = || open_alone(&self.path, access, 0);
        let file = if readable && self.inherit == 0 {
            // Held alone until it is narrowed.
            alone()?
        } else {
            // Setting the list of a folder opens it again, to pass its entry on: looked at
            // before and, as it can be opened until it is narrowed, after.
            if readable {
                alone()?;
            }
            open(&self.path, access, SHARE_ALL)?
        };
        self.is(&file)?;
        win::set_owner_only(&file, user, self.inherit).map_err(not_private)?;
        private(&file, user, None, self.inherit)?;
        drop(file);
        if readable && self.inherit != 0 {
            self.is(&alone()?)?;
        }
        Ok(())
    }

    /// Whether `file`, opened again by name, is the object judged.
    fn is(&self, file: &File) -> io::Result<()> {
        let id = |file| win::identity(file).map_err(not_private);
        if id(file)? != id(&self.file)? {
            return Err(shared(Exposure::Redirected));
        }
        Ok(())
    }
}

/// Narrows an existing folder of the state and what is in it, after judging all of it.
fn narrow(path: &Path, user: &User, volume: u64) -> io::Result<()> {
    let folder = Found::at(path, user, Some(volume)).map_err(unreadable)?;
    if folder.inherit != FOLDER {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let mut inside = vec![];
    for entry in fs::read_dir(path).map_err(not_private)? {
        let path = entry.map_err(not_private)?.path();
        match Found::at(&path, user, Some(volume)) {
            // Another instance of the app removed it (a journal, a temporary file).
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            found => inside.push(found.map_err(unreadable)?),
        }
    }
    folder.narrow(user).map_err(unreadable)?;
    for found in inside {
        match found.narrow(user) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            done => done.map_err(unreadable)?,
        }
    }
    Ok(())
}

/// An existing object that cannot be opened to be judged is [`crate::NotPrivate`]; a refusal
/// stays what it is.
fn unreadable(e: io::Error) -> io::Error {
    let judged = e
        .get_ref()
        .is_some_and(|inner| inner.is::<crate::Shared>() || inner.is::<crate::NotPrivate>());
    if judged { e } else { not_private(e) }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
