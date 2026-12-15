//! Local, disposable state of the user (A3a): where the reader was (`navigation.json`) and what
//! they have seen (`seen.sqlite`). It lives next to the index, never in a repository or a spec
//! folder (USR-01, P3): the desktop shell refuses a custom index whose resolved location is in
//! either. Deleting it loses no spec and no setting.
//!
//! Nothing here writes the text of a seen version to a log or an error: errors name the file
//! and, at most, the identity of the spec file (USR-04).

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

/// The Win32 side of USR-04 (`crates/quire-win-acl`, the workspace's one `unsafe` exception,
/// TD-07): owner-only access lists, and the refusal of a location other accounts control.
#[cfg(windows)]
pub use quire_win_acl as acl;
pub mod changes;
pub mod navigation;
pub mod reading;
pub mod resume;
pub mod seen;
#[cfg(test)]
#[cfg(windows)]
mod windows_tests;

pub use changes::{ChangeStats, ChangeTracker, ChangedFile, CopyChanges, DiffSource, NoDiff};
pub use navigation::{Layout, Navigation, NavigationPatch, NavigationStore, Recent, Saved};
pub use reading::{
    Bulk, BulkAction, Disk, OpenOrigin, Pair, PairInfo, Reading, SeenKey, SeenState, Shown,
};
pub use seen::{Limits, Mark, MarkInfo, NoBase, SeenEntry, SeenStore, Usage};

/// Folder of the state, inside the index's folder.
pub const DIR_NAME: &str = "user-state";
/// Largest Markdown file whose text is kept as the base of a diff (USR-03).
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Most text kept as bases, over all files (USR-03, approved 2026-12-10).
pub const BUDGET_BYTES: u64 = 64 * 1024 * 1024;

/// `<folder of the index>/user-state`, for an index at `index_path`.
pub fn dir_for(index_path: &Path) -> PathBuf {
    index_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(DIR_NAME)
}

/// The folder of the state, as [`ensure_dir`] left it: private to the user. On Windows it keeps
/// every folder from the volume root down to it open, so none of them can be renamed, removed or
/// replaced while a store uses it (the stores keep a copy of it for that).
#[derive(Debug, Clone)]
pub struct StateDir {
    path: PathBuf,
    #[cfg(windows)]
    route: std::sync::Arc<acl::Route>,
}

impl StateDir {
    /// Whether the name still leads to the folder made private (always, except on Windows,
    /// where the names the stores use are compared with the folder judged).
    pub(crate) fn verify(&self) -> Result<(), UserStateError> {
        #[cfg(windows)]
        self.route
            .verify()
            .map_err(|e| UserStateError::from_io(DIR_NAME, &e))?;
        Ok(())
    }
}

impl std::ops::Deref for StateDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for StateDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// Creates the folder, readable only by its owner (USR-04): `0700` on Unix; on Windows a
/// protected access list for the current user alone, inherited by the files made in it later,
/// and set again on every file already there (one copied in or left by an older version keeps
/// no wider access).
///
/// On Windows the whole way from the volume root is judged first, and nothing is written when it
/// is refused: [`Failure::Shared`] when another account could change a folder of the way or the
/// state itself (or a list has an entry that cannot be evaluated), [`Failure::NotLocal`] when
/// the volume is not a disk of this computer, [`Failure::Redirected`] when a link is on the way,
/// and [`Failure::NotPrivate`] when a list cannot be read or set.
/// The rules are in `crates/quire-win-acl`.
pub fn ensure_dir(dir: &Path) -> Result<StateDir, UserStateError> {
    let fail = |e: io::Error| UserStateError::from_io(DIR_NAME, &e);
    #[cfg(windows)]
    let route = std::sync::Arc::new(acl::Route::open(dir).map_err(fail)?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(fail)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(fail)?;
    }
    #[cfg(not(any(unix, windows)))]
    fs::create_dir_all(dir).map_err(fail)?;
    Ok(StateDir {
        path: dir.to_path_buf(),
        #[cfg(windows)]
        route,
    })
}

/// Opens a new file readable only by its owner from the start (`0600` on Unix, the owner-only
/// list on Windows), failing if it exists.
pub(crate) fn create_private(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    return acl::create_file(path);
    #[cfg(not(windows))]
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)
    }
}

/// Narrows an existing file to its owner (`0600` on Unix, the owner-only list on Windows): a
/// file left by an older version or copied in keeps no wider permission. On Windows a file
/// another account owns or could have changed is refused, as `ensure_dir` does. Callers must
/// not use the file when this fails.
pub(crate) fn make_private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(windows)]
    acl::protect(path)?;
    #[cfg(not(any(unix, windows)))]
    let _ = path;
    Ok(())
}

/// Flushes the folder entry of a rename or a removal (Unix; NTFS journals it).
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Removes `path`; a file already gone is fine.
pub(crate) fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Why the state could not be written. The previous version stays (USR-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The disk is full.
    Full,
    /// No permission on the folder or the file.
    Denied,
    /// Any other error of the system or of SQLite.
    Other,
    /// The access could not be limited to the user (Windows: a list cannot be read or set, or
    /// a file others could read is open elsewhere): nothing was written (USR-04).
    NotPrivate,
    /// The location is on a network, removable or unknown drive, or on one that keeps no access
    /// lists (Windows): refused, nothing was written (SKI-50).
    NotLocal,
    /// A link on the way leads the location somewhere else (Windows): refused, nothing was
    /// written (SKI-50).
    Redirected,
    /// Another account could change the location (Windows: it owns it or a folder above it, or
    /// its access list lets it): refused, nothing was written (USR-04, A3a).
    Shared,
}

/// What the app was doing with the state when it failed: a comparison only reads it, a mark
/// writes it. The message says which, so the app never says "not written" for a read (T15).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Op {
    Read,
    #[default]
    Write,
}

/// A failure of the local state. Carries the file and, for a mark, the identity of the spec
/// file; never the text of a version (USR-04).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("local state: cannot {} {file}{}: {}", op.verb(), identity.as_deref().map(|i| format!(" for {i}")).unwrap_or_default(), failure.describe(*op))]
pub struct UserStateError {
    pub file: &'static str,
    pub failure: Failure,
    pub identity: Option<String>,
    pub op: Op,
}

impl Op {
    fn verb(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

impl Failure {
    fn describe(self, op: Op) -> &'static str {
        match (self, op) {
            (Self::Full, _) => "disk full",
            (Self::Denied, _) => "no permission",
            (Self::NotPrivate, _) => "not private",
            (Self::NotLocal, _) => "not on a local disk",
            (Self::Redirected, _) => "reached through a link",
            (Self::Shared, _) => "shared with other users",
            (Self::Other, Op::Read) => "read failed",
            (Self::Other, Op::Write) => "write failed",
        }
    }
}

impl UserStateError {
    pub fn code(&self) -> &'static str {
        match self.failure {
            Failure::Full => "user_state_full",
            Failure::Denied
            | Failure::NotPrivate
            | Failure::NotLocal
            | Failure::Redirected
            | Failure::Shared => "user_state_denied",
            Failure::Other => "user_state_failed",
        }
    }

    pub(crate) fn from_io(file: &'static str, e: &io::Error) -> Self {
        #[cfg(windows)]
        {
            let refused = e.get_ref().and_then(|inner| {
                if let Some(refusal) = inner.downcast_ref::<acl::Shared>() {
                    Some(match refusal.0 {
                        acl::Exposure::Owner | acl::Exposure::Entry | acl::Exposure::NoList => {
                            Failure::Shared
                        }
                        acl::Exposure::Volume => Failure::NotLocal,
                        acl::Exposure::Redirected => Failure::Redirected,
                        acl::Exposure::InUse => Failure::NotPrivate,
                    })
                } else if inner.is::<acl::NotPrivate>() {
                    Some(Failure::NotPrivate)
                } else {
                    None
                }
            });
            if let Some(failure) = refused {
                return Self {
                    file,
                    failure,
                    identity: None,
                    op: Op::Write,
                };
            }
        }
        let failure = match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Failure::Full,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Failure::Denied,
            _ => Failure::Other,
        };
        Self {
            file,
            failure,
            identity: None,
            op: Op::Write,
        }
    }

    pub(crate) fn from_sql(file: &'static str, e: &rusqlite::Error) -> Self {
        use rusqlite::ErrorCode;
        let failure = match e.sqlite_error_code() {
            Some(ErrorCode::DiskFull) => Failure::Full,
            Some(ErrorCode::PermissionDenied | ErrorCode::ReadOnly | ErrorCode::CannotOpen) => {
                Failure::Denied
            }
            _ => Failure::Other,
        };
        Self {
            file,
            failure,
            identity: None,
            op: Op::Write,
        }
    }

    pub(crate) fn about(mut self, identity: &str) -> Self {
        self.identity = Some(identity.to_owned());
        self
    }

    /// The same failure, met while only reading the state.
    pub fn reading(mut self) -> Self {
        self.op = Op::Read;
        self
    }
}

/// Something the app records without content (USR-05): a file of the state was missing its
/// format, damaged or of an unknown version, and was started over empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recreated {
    pub file: &'static str,
}

impl std::fmt::Display for Recreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "local state recreated ({})", self.file)
    }
}
