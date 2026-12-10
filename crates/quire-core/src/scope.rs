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

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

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
            Self::Io(_) => "io",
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
    match path.canonicalize() {
        Ok(real) if real.starts_with(&root) => Scope::Inside(real),
        Ok(_) => Scope::Outside,
        // The path itself is a link (or a junction) that leads nowhere, or into a loop.
        Err(_) if fs::symlink_metadata(path).is_ok() => Scope::Broken,
        Err(_) => Scope::Missing,
    }
}

/// Opens `path` for reading only when it is inside `worktree`, and only the file that was
/// checked (SCP-04). Returns the open file and its resolved path.
pub fn open_checked(worktree: &Path, path: &Path) -> Result<(File, PathBuf), ScopeError> {
    open_checked_with(worktree, path, |_| {})
}

/// `open_checked` with a hook between the open and the second check; the target-swap tests use it.
fn open_checked_with(
    worktree: &Path,
    path: &Path,
    mut between: impl FnMut(usize),
) -> Result<(File, PathBuf), ScopeError> {
    for attempt in 0..ATTEMPTS {
        let real = match check(worktree, path) {
            Scope::Inside(real) => real,
            Scope::Outside => return Err(ScopeError::Outside),
            Scope::Broken => return Err(ScopeError::Broken),
            Scope::Missing => return Err(ScopeError::Missing),
        };
        let file = match File::open(&real) {
            Ok(f) => f,
            // Removed or replaced between the check and the open: check again.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        between(attempt);
        if let Scope::Inside(now) = check(worktree, path) {
            let opened = Handle::from_file(file.try_clone()?)?;
            if Handle::from_path(&now).is_ok_and(|h| h == opened) {
                return Ok((file, now));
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

    /// A junction needs no privilege on Windows, unlike a symbolic link (SCP-06).
    #[cfg(windows)]
    fn junction(target: &Path, at: &Path) {
        // `cmd` reads a `/` in a path as a switch ("Invalid switch - features").
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(win(at))
            .arg(win(target))
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J failed: {out:?}");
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
        let (mut f, real) = open_checked_with(&t.work, &l, |_| {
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

    /// SCP-06 on Windows: a junction that leads out of the worktree makes its files outside;
    /// one that stays inside works as today.
    #[cfg(windows)]
    #[test]
    fn junctions_out_of_the_worktree_are_outside() {
        let t = tree();
        let dir = t.work.join(".specs/features/a");
        junction(&t.away, &dir.join("assets"));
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
        junction(&t.work.join("shared"), &dir.join("shared"));
        assert_eq!(
            read(&t.work, &dir.join("shared").join("note.md")).unwrap(),
            b"note"
        );

        // A junction whose target was removed is broken.
        fs::create_dir_all(t.away.join("gone")).unwrap();
        junction(&t.away.join("gone"), &dir.join("dangling"));
        fs::remove_dir(t.away.join("gone")).unwrap();
        assert_eq!(check(&t.work, &dir.join("dangling")), Scope::Broken);
    }
}
