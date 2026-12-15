//! A folder that has to stay the one it was (MCP-03): `quire mcp` and `quire status` read only
//! the folders of their start, not another one that takes the same name later, not even for the
//! time of one read.
//!
//! [`Pin::new`] keeps which folder is at a path. While the pin lives, every open of a file or
//! folder at or under that path, by any thread ([`open_checked`](super::open_checked),
//! [`Dir`](super::Dir)), is compared with it:
//!
//! - **Unix**: the pin holds the folder open, so its inode is not given to another, and what is
//!   under it is opened from there, one name at a time, following no link. Whatever takes the path
//!   meanwhile, what is read is of the folder of the start.
//! - **Windows**: the folder is not held open, because that would keep the person from renaming
//!   the folders above it; its identity has a counter, so a new folder never has the one of a
//!   deleted folder. What is opened by path is kept open while the pin is looked at. Windows
//!   renames no folder that has something open in it, so both are of the same folder.
//!
//! A pin that once found another folder stays lost, and every open under it refused, until
//! [`Pin::renew`]: who asks at the end learns of a change that was undone before.
//!
//! What goes only by path, and reads no file: where links lead ([`check`](super::check)), and the
//! listing with which a scan looks for `.specs`.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock, Weak};

use super::dir::sys;
use super::{FileId, ScopeError};

static PINS: RwLock<Vec<Weak<Pin>>> = RwLock::new(Vec::new());

/// The attempt [`between_hook`](super::between_hook) gets before an open under a pin.
pub(super) const BEFORE: usize = usize::MAX;

/// See the module documentation.
#[derive(Debug)]
pub struct Pin {
    path: PathBuf,
    /// `None` when the file system does not tell its folders apart: then only a path that leads
    /// to no folder is noticed.
    id: Option<FileId>,
    #[cfg(unix)]
    handle: File,
    lost: AtomicBool,
}

impl Pin {
    /// Pins the folder `path` leads to now, until the last copy of the result is dropped.
    pub fn new(path: &Path) -> io::Result<Arc<Self>> {
        let path = path.canonicalize()?;
        let handle = sys::stand(&path)?;
        let pin = Arc::new(Self {
            id: sys::folder_id(&handle)?,
            path,
            #[cfg(unix)]
            handle,
            lost: AtomicBool::new(false),
        });
        let mut pins = PINS.write().unwrap_or_else(PoisonError::into_inner);
        pins.retain(|p| p.strong_count() > 0);
        pins.push(Arc::downgrade(&pin));
        Ok(pin)
    }

    /// Whether the folder is at its path, and was every time it was looked at since the last
    /// [`Pin::renew`].
    pub fn kept(&self) -> bool {
        let here = sys::stand(&self.path)
            .and_then(|now| sys::folder_id(&now))
            .is_ok_and(|id| id == self.id);
        if !here {
            self.lost.store(true, Ordering::SeqCst);
        }
        !self.lost.load(Ordering::SeqCst)
    }

    /// Forgets that the folder was found missing, for a new reading.
    pub fn renew(&self) {
        self.lost.store(false, Ordering::SeqCst);
    }
}

/// The pins over one path. None in the app, which pins nothing.
pub(super) struct Held(Vec<Arc<Pin>>);

/// The pins over `path` or over its `worktree`.
pub(super) fn over(worktree: &Path, path: &Path) -> Held {
    let pins = PINS.read().unwrap_or_else(PoisonError::into_inner);
    Held(
        pins.iter()
            .filter_map(Weak::upgrade)
            .filter(|p| path.starts_with(&p.path) || worktree.starts_with(&p.path))
            .collect(),
    )
}

impl Held {
    pub(super) fn any(&self) -> bool {
        !self.0.is_empty()
    }

    /// Refuses when one of the folders is not the one of its pin. What was opened is still open
    /// when this is called (see the module documentation, Windows).
    pub(super) fn confirm(&self) -> Result<(), ScopeError> {
        // Every one is looked at, so each keeps what it saw.
        let lost = self.0.iter().filter(|p| !p.kept()).count();
        if lost == 0 {
            Ok(())
        } else {
            Err(ScopeError::Changed)
        }
    }

    /// `opened`, only under pins that hold. What kept changing under a pin may have been the
    /// pinned folder itself, so it counts as lost.
    pub(super) fn judge<T>(&self, opened: Result<T, ScopeError>) -> Result<T, ScopeError> {
        if matches!(opened, Err(ScopeError::Changed)) {
            for pin in &self.0 {
                pin.lost.store(true, Ordering::SeqCst);
            }
        }
        self.confirm()?;
        opened
    }

    /// The pin nearest to `real`. An error when there are pins and it is under none: the path led
    /// out of them.
    fn nearest(&self, real: &Path) -> io::Result<Option<(&Pin, PathBuf)>> {
        let under = |p: &'_ Arc<Pin>| real.strip_prefix(&p.path).ok().map(Path::to_path_buf);
        let near = self
            .0
            .iter()
            .filter_map(|p| Some((p.as_ref(), under(p)?)))
            .min_by_key(|(_, rest)| rest.components().count());
        if near.is_none() && self.any() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(near)
    }

    /// Opens the folder `real` (resolved, inside `root`).
    pub(super) fn folder(&self, root: &Path, real: &Path) -> io::Result<File> {
        match self.nearest(real)? {
            #[cfg(unix)]
            Some((pin, rest)) => sys::open_folder_under(&pin.handle, &rest),
            _ => sys::open(root, real),
        }
    }

    /// Opens the file `real` (resolved) for reading, without waiting.
    pub(super) fn file(&self, real: &Path) -> io::Result<File> {
        match self.nearest(real)? {
            #[cfg(unix)]
            Some((pin, rest)) => sys::open_file_under(&pin.handle, &rest),
            _ => super::open_nonblocking(real),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::{Dir, Plain, open_checked, read_to_string, swap_hook};
    use std::ffi::OsStr;
    use std::fs;

    /// `root` and `new`, with files of the same names.
    fn tree() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        for (folder, text) in [("root", "old"), ("new", "NEW")] {
            let sub = base.join(folder).join("sub");
            fs::create_dir_all(&sub).unwrap();
            fs::write(sub.join("a.md"), text).unwrap();
            fs::write(sub.join(format!("{text}.md")), text).unwrap();
        }
        (tmp, base)
    }

    fn swap(base: &Path) {
        fs::rename(base.join("root"), base.join("aside")).unwrap();
        fs::rename(base.join("new"), base.join("root")).unwrap();
    }

    fn back(base: &Path) {
        fs::rename(base.join("root"), base.join("new")).unwrap();
        fs::rename(base.join("aside"), base.join("root")).unwrap();
    }

    #[test]
    fn another_folder_at_the_path_is_refused_until_the_first_is_back() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        let file = root.join("sub/a.md");
        let pin = Pin::new(&root).unwrap();
        assert_eq!(read_to_string(&root, &file).as_deref(), Some("old"));
        swap(&base);
        assert!(matches!(
            open_checked(&root, &file),
            Err(ScopeError::Changed)
        ));
        assert!(matches!(
            Dir::open(&root, &root.join("sub")),
            Err(ScopeError::Changed)
        ));
        back(&base);
        // The change was undone, and is still known.
        assert!(!pin.kept());
        assert_eq!(read_to_string(&root, &file), None);
        pin.renew();
        assert!(pin.kept());
        assert_eq!(read_to_string(&root, &file).as_deref(), Some("old"));
    }

    #[test]
    fn a_folder_made_again_with_the_same_name_is_another_one() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        let pin = Pin::new(&root).unwrap();
        fs::remove_dir_all(&root).unwrap();
        fs::create_dir_all(&root).unwrap();
        assert!(!pin.kept());
    }

    #[test]
    fn without_a_pin_nothing_is_refused() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        drop(Pin::new(&root).unwrap());
        swap(&base);
        let text = read_to_string(&root, &root.join("sub/a.md"));
        assert_eq!(text.as_deref(), Some("NEW"));
    }

    /// The other folder is at the path just while the file or the folder is opened: before the
    /// path is resolved and gone again before the last look at it.
    #[test]
    fn a_folder_that_only_visits_the_path_is_not_read() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        let pin = Pin::new(&root).unwrap();
        let visit = |base: PathBuf| {
            swap_hook::install(move |_, attempt| {
                if attempt == BEFORE {
                    swap(&base);
                } else {
                    // Windows refuses it while what was opened is open; then it is seen.
                    let _ = fs::rename(base.join("root"), base.join("new"))
                        .and_then(|()| fs::rename(base.join("aside"), base.join("root")));
                }
            })
        };
        let settle = || {
            if base.join("aside").exists() {
                back(&base);
            }
            pin.renew();
        };

        let hook = visit(base.clone());
        let read = read_to_string(&root, &root.join("sub/a.md"));
        drop(hook);
        assert_ne!(read.as_deref(), Some("NEW"));
        settle();

        let hook = visit(base.clone());
        let names = Dir::open(&root, &root.join("sub")).map(|d| d.entries().unwrap());
        drop(hook);
        if let Ok(names) = names {
            assert!(names.iter().all(|(n, _)| n != OsStr::new("NEW.md")));
        }
        settle();
    }

    /// The scan runs on threads of its own, so it is looked at here, where the hook works.
    #[test]
    fn a_scan_never_tells_of_a_folder_that_visits_the_path() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        for (folder, spec) in [("root", "old-1"), ("new", "NEW-1")] {
            let spec = base.join(folder).join(".specs/features").join(spec);
            fs::create_dir_all(&spec).unwrap();
            fs::write(spec.join("spec.md"), "# x").unwrap();
        }
        let pin = Pin::new(&root).unwrap();
        let scan = || format!("{:?}", crate::scan::specs_in(&root, &|_| true));
        let before = scan();
        assert!(before.contains("old-1"));
        let mut swaps = 0;
        for (at, stay) in (0..20).flat_map(|at| [(at, 1), (at, 2), (at, 3)]) {
            let (at_base, mut moment) = (base.clone(), 0);
            let hook = swap_hook::install(move |_, _| {
                let [root, new, aside] = ["root", "new", "aside"].map(|n| at_base.join(n));
                if moment == at && fs::rename(&root, &aside).is_ok() {
                    fs::rename(&new, &root).unwrap();
                } else if moment >= at + stay && aside.exists() && fs::rename(&root, &new).is_ok() {
                    fs::rename(&aside, &root).unwrap();
                }
                moment += 1;
            });
            let found = scan();
            drop(hook);
            let kept = pin.kept();
            swaps += usize::from(!kept);
            if base.join("aside").exists() {
                back(&base);
            }
            assert!(!found.contains("NEW-1"), "{at} {stay}: {found}");
            assert!(!kept || found == before, "{at} {stay}: {found}");
            pin.renew();
        }
        assert!(swaps > 0);
    }

    /// Were the folder put back before the look that follows the open, nothing would show it.
    #[cfg(unix)]
    #[test]
    fn what_is_opened_under_a_pin_is_of_the_pinned_folder() {
        use std::io::Read;

        let (_tmp, base) = tree();
        let root = base.join("root");
        let _pin = Pin::new(&root).unwrap();
        let (sub, file) = (root.join("sub"), root.join("sub/a.md"));
        swap(&base);
        let held = over(&root, &file);
        let mut text = String::new();
        held.file(&file).unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, "old");
        let id = |f: File| sys::folder_id(&f).unwrap();
        let old = id(File::open(base.join("aside/sub")).unwrap());
        assert_eq!(id(held.folder(&root, &sub).unwrap()), old);
        let old = id(File::open(base.join("aside")).unwrap());
        assert_eq!(id(held.folder(&root, &root).unwrap()), old);
        // Out of every pin: the path led elsewhere.
        assert!(held.file(&base.join("aside/sub/a.md")).is_err());
    }

    #[test]
    fn what_is_opened_from_a_folder_already_open_notes_the_change() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        let pin = Pin::new(&root).unwrap();
        let dir = Dir::open(&root, &root).unwrap();
        // Windows does not rename a folder that is open, so there is nothing to note.
        if fs::rename(&root, base.join("aside")).is_err() {
            return;
        }
        fs::rename(base.join("new"), &root).unwrap();
        if let Ok(Some(Plain::Folder(sub))) = dir.plain(OsStr::new("sub")) {
            let names = sub.entries().unwrap();
            assert!(names.iter().all(|(n, _)| n != OsStr::new("NEW.md")));
        }
        back(&base);
        assert!(!pin.kept());
        pin.renew();
        assert!(dir.child(OsStr::new("sub")).is_ok());
        swap(&base);
        assert!(dir.child(OsStr::new("sub")).is_err());
    }

    #[test]
    fn where_a_path_leads_notes_the_change() {
        let (_tmp, base) = tree();
        let root = base.join("root");
        let pin = Pin::new(&root).unwrap();
        swap(&base);
        crate::scope::check(&root, &root.join("sub/a.md"));
        back(&base);
        assert!(!pin.kept());
    }
}
