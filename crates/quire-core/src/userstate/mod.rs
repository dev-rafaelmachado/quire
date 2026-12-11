//! Local, disposable state of the user (A3a): where the reader was (`navigation.json`) and what
//! they have seen (`seen.sqlite`). It lives next to the index, never in a repository or a spec
//! folder (USR-01, P3): the desktop shell refuses a custom index whose resolved location is in
//! either. Deleting it loses no spec and no setting.
//!
//! Nothing here writes the text of a seen version to a log or an error: errors name the file
//! and, at most, the identity of the spec file (USR-04).

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub mod changes;
pub mod navigation;
pub mod reading;
pub mod resume;
pub mod seen;

pub use changes::{ChangeStats, ChangeTracker, ChangedFile, CopyChanges, DiffSource, NoDiff};
pub use navigation::{Layout, Navigation, NavigationPatch, NavigationStore, Recent};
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

/// Creates the folder, readable only by its owner on Unix (`0700`, USR-04). On Windows it
/// inherits the ACL of the user's profile folder; the desktop shell refuses a custom index
/// outside the profile, so a custom location gets the same ACL as the default one.
pub fn ensure_dir(dir: &Path) -> Result<(), UserStateError> {
    let fail = |e: io::Error| UserStateError::from_io("user-state", &e);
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
    #[cfg(not(unix))]
    fs::create_dir_all(dir).map_err(fail)?;
    Ok(())
}

/// Opens a new file readable only by its owner (`0600` on Unix), failing if it exists.
pub(crate) fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Narrows an existing file to its owner (`0600` on Unix): a file left by an older version or
/// copied in keeps no wider permission.
pub(crate) fn make_private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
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
            (Self::Other, Op::Read) => "read failed",
            (Self::Other, Op::Write) => "write failed",
        }
    }
}

impl UserStateError {
    pub fn code(&self) -> &'static str {
        match self.failure {
            Failure::Full => "user_state_full",
            Failure::Denied => "user_state_denied",
            Failure::Other => "user_state_failed",
        }
    }

    pub(crate) fn from_io(file: &'static str, e: &io::Error) -> Self {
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
