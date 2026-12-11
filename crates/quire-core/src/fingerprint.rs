//! Identity of the content of a file (TD-13, A3): size and xxh3-128 of the raw bytes.
//!
//! Equality is by size and hash. `mtime` is kept for diagnostics only: an equal `mtime` does
//! not prove the content is the same (FAT/exFAT have 2 s granularity, tools preserve it), and a
//! different one does not prove it changed.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::scope::{self, ScopeError};

#[derive(Debug, Clone, Copy, Eq)]
pub struct Fingerprint {
    pub len: u64,
    /// Modification time in nanoseconds since the epoch, when read from disk.
    pub mtime_ns: Option<i128>,
    pub hash: u128,
}

impl PartialEq for Fingerprint {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.hash == other.hash
    }
}

impl Fingerprint {
    /// The fingerprint of bytes about to be written (no `mtime`).
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self {
            len: bytes.len() as u64,
            mtime_ns: None,
            hash: xxhash_rust::xxh3::xxh3_128(bytes),
        }
    }

    /// The fingerprint of an open file, read from where it stands to its end; `mtime` comes from
    /// the same open file. The save path gets that file from a scope reader, so what it compares
    /// is the file that was checked, never the one a name leads to a moment later (SCP-05).
    pub fn of_file(file: &mut File) -> io::Result<Self> {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let mtime_ns = file
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i128);
        Ok(Self {
            mtime_ns,
            ..Self::of_bytes(&bytes)
        })
    }

    /// The fingerprint of `path`, read only when it is inside `worktree`, from the file the scope
    /// reader opened and verified (C4a, SCP-05). `None` when it does not exist; a link out of the
    /// worktree, broken, or pointed elsewhere while it was opened is the reader's error, and no
    /// byte of it is hashed.
    pub fn of_checked(worktree: &Path, path: &Path) -> Result<Option<Self>, ScopeError> {
        match scope::open_checked(worktree, path) {
            Ok((mut file, _)) => Ok(Some(Self::of_file(&mut file)?)),
            Err(ScopeError::Missing) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Reads the file by name, following links: tests only. The app reads through
    /// [`Self::of_checked`] or [`Self::of_file`].
    #[cfg(test)]
    pub(crate) fn of(path: &Path) -> io::Result<Option<Self>> {
        match std::fs::File::open(path) {
            Ok(mut f) => Self::of_file(&mut f).map(Some),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Opaque text form for the UI, which hands it back on save: `<len>-<hash hex>`.
    pub fn token(&self) -> String {
        format!("{}-{:032x}", self.len, self.hash)
    }

    pub fn from_token(token: &str) -> Option<Self> {
        let (len, hash) = token.split_once('-')?;
        if hash.len() != 32 {
            return None;
        }
        Some(Self {
            len: len.parse().ok()?,
            mtime_ns: None,
            hash: u128::from_str_radix(hash, 16).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_is_content_not_time() {
        let a = Fingerprint::of_bytes(b"abc");
        let b = Fingerprint {
            mtime_ns: Some(42),
            ..a
        };
        assert_eq!(a, b);
        assert_ne!(a, Fingerprint::of_bytes(b"abd"));
        assert_ne!(a, Fingerprint::of_bytes(b"abc "));
    }

    #[test]
    fn token_round_trips_and_rejects_garbage() {
        let a = Fingerprint::of_bytes("ação\r\n".as_bytes());
        assert_eq!(Fingerprint::from_token(&a.token()), Some(a));
        for bad in ["", "1", "x-00", "3-zz", "3-0123"] {
            assert_eq!(Fingerprint::from_token(bad), None, "{bad}");
        }
    }

    #[test]
    fn of_reads_the_disk_and_none_means_missing() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.md");
        assert_eq!(Fingerprint::of(&f).unwrap(), None);
        std::fs::write(&f, b"hello").unwrap();
        let fp = Fingerprint::of(&f).unwrap().unwrap();
        assert_eq!(fp, Fingerprint::of_bytes(b"hello"));
        assert!(fp.mtime_ns.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn of_checked_reads_only_inside_the_worktree() {
        let d = tempfile::tempdir().unwrap();
        let (work, away) = (d.path().join("work"), d.path().join("away"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&away).unwrap();
        std::fs::write(work.join("a.md"), b"inside").unwrap();
        std::fs::write(away.join("b.md"), b"outside").unwrap();
        std::os::unix::fs::symlink(away.join("b.md"), work.join("b.md")).unwrap();
        let fp = Fingerprint::of_checked(&work, &work.join("a.md"))
            .unwrap()
            .unwrap();
        assert_eq!(fp, Fingerprint::of_bytes(b"inside"));
        assert!(fp.mtime_ns.is_some());
        assert!(matches!(
            Fingerprint::of_checked(&work, &work.join("gone.md")),
            Ok(None)
        ));
        assert!(matches!(
            Fingerprint::of_checked(&work, &work.join("b.md")),
            Err(ScopeError::Outside)
        ));
    }
}
