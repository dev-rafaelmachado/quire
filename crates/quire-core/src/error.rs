//! Typed errors of the core library.

use std::path::{Path, PathBuf};

use crate::scope::{Refusal, ScopeError};

/// Why a scan path could not be scanned (DSC-05). Reported per path; other paths go on.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ScanError {
    #[error("path does not exist: {0}")]
    NotFound(PathBuf),
    #[error("path is not a directory: {0}")]
    NotADirectory(PathBuf),
    #[error("permission denied: {0}")]
    PermissionDenied(PathBuf),
    #[error("cannot read {path}: {message}")]
    Io { path: PathBuf, message: String },
    /// A folder of a project that is not listed: `path` is the one asked for, never where it
    /// leads (ESC-03).
    #[error("{reason}: {path}", reason = refusal_en(*why))]
    Refused { path: PathBuf, why: Refusal },
}

fn refusal_en(why: Refusal) -> &'static str {
    match why {
        Refusal::Outside => "the folder leads out of the worktree and was not read",
        Refusal::Broken => "the folder is a link to a missing folder",
        Refusal::Changed => "the folder kept changing and was not read",
    }
}

impl ScanError {
    /// Stable code for the UI, which translates it (DEB-02).
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "path_not_found",
            Self::NotADirectory(_) => "path_not_directory",
            Self::PermissionDenied(_) => "path_permission_denied",
            Self::Io { .. } => "path_io",
            Self::Refused { why, .. } => why.code(),
        }
    }

    /// Why the folder `path` of a project could not be listed. `None` when there is nothing to
    /// say: no folder there.
    pub(crate) fn from_scope(path: &Path, e: &ScopeError) -> Option<Self> {
        match e {
            ScopeError::Io(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            ScopeError::Io(e) => Some(Self::from_io(path.to_path_buf(), e)),
            e => e.refusal().map(|why| Self::Refused {
                path: path.to_path_buf(),
                why,
            }),
        }
    }

    pub(crate) fn from_io(path: PathBuf, err: &std::io::Error) -> Self {
        match err.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound(path),
            std::io::ErrorKind::PermissionDenied => Self::PermissionDenied(path),
            std::io::ErrorKind::NotADirectory => Self::NotADirectory(path),
            _ => Self::Io {
                path,
                message: err.to_string(),
            },
        }
    }
}

/// Failure of a call to the system `git` binary (TD-03). Callers fall back to folder names.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum GitError {
    #[error("git is not installed or not on PATH")]
    NotInstalled,
    #[error("folder is not inside a git repository")]
    NotARepository,
    #[error("could not run git: {0}")]
    Spawn(String),
    #[error("git {args} timed out after {secs} s")]
    Timeout { args: String, secs: u64 },
    #[error("git {args} failed ({code:?}): {stderr}")]
    Failed {
        args: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("unexpected output from git {0}")]
    UnexpectedOutput(String),
}

/// Invalid or unreadable `config.toml`. Positions are 1-based.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ConfigError {
    #[error("config.toml line {line}, column {column}: {message}")]
    Parse {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("config.toml line {line}, column {column}: {message}")]
    Invalid {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("cannot read {path}: {message}")]
    Io { path: PathBuf, message: String },
}

impl ConfigError {
    /// Stable code for the UI, which translates it (DEB-02).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "config_parse",
            Self::Invalid { .. } => "config_invalid",
            Self::Io { .. } => "config_io",
        }
    }
}

/// Failure of the SQLite cache. The cache is disposable: callers may delete it and rescan.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum IndexError {
    #[error("sqlite: {0}")]
    Sqlite(String),
    /// Another connection (another Quire process, an external tool) kept the cache locked
    /// past the busy timeout. Transient: the cache is intact and the next scan tries again.
    #[error("index busy: {0}")]
    Busy(String),
    #[error("cache schema version {found}, expected {expected}")]
    SchemaMismatch { found: i64, expected: i64 },
    #[error("cannot use {path}: {message}")]
    Io { path: PathBuf, message: String },
}

impl IndexError {
    /// SQLite's `SQLITE_BUSY` and `SQLITE_LOCKED` ("database is locked") become [`Self::Busy`];
    /// any other failure is [`Self::Sqlite`].
    pub fn from_sqlite(e: &rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::{DatabaseBusy, DatabaseLocked};
        match e.sqlite_error_code() {
            Some(DatabaseBusy | DatabaseLocked) => Self::Busy(e.to_string()),
            _ => Self::Sqlite(e.to_string()),
        }
    }

    /// Stable code for the UI, which translates it (DEB-02).
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy(_) => "index_busy",
            Self::Sqlite(_) | Self::SchemaMismatch { .. } | Self::Io { .. } => "index",
        }
    }
}

/// The file watcher could not start.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum WatchError {
    #[error("cannot start the file watcher: {0}")]
    Start(String),
}
