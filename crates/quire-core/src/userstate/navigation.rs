//! `navigation.json`: where the reader was (recent specs by identity, filters, collapsed
//! projects, recent palette items) and the columns they chose to collapse. Small; replaced as a
//! whole through a temporary file, `fsync` and `rename`, so a failed write leaves the previous
//! version (USR-01, USR-08).
//!
//! Version 2 (A2c) keeps each recent by its identity (R3: project, spec folder, copy), never by
//! an index row, so it survives a rebuilt index (RES-03). A version 1 file is migrated in place
//! when opened: its layout, filters and collapsed projects stay; its recents and last spec were
//! never written by the app and hold no identity, so they are dropped.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Recreated, UserStateError, create_private, make_private, remove_if_present, sync_dir};

pub const FILE: &str = "navigation.json";
/// Version of the file's format; another value is read as unknown and starts over (USR-05),
/// except version 1, migrated.
const VERSION: u32 = 2;

/// What `navigation.json` keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct Navigation {
    /// Specs opened, most recent first, one per spec (A2c). The first is "Continuar".
    pub recents: Vec<Recent>,
    /// Filters of the interface by name (`sidebar.text`, `queue.kind`…), as the app writes them.
    pub filters: BTreeMap<String, String>,
    /// Keys of the projects collapsed in the sidebar (the project identity, not its row).
    pub collapsed: Vec<String>,
    /// Recent items of the palette, most recent first, by ids that survive a rebuilt index.
    pub palette: Vec<String>,
    /// Columns collapsed by an explicit click (LAY-05). A narrow window shows them as panels
    /// without writing here. Absent in files written before it, read as both shown.
    pub layout: Layout,
}

/// A spec the reader opened, by identity (R3) and with the tab they were on (RES-01, RES-03).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct Recent {
    /// Project key (git common dir).
    pub project: String,
    /// Spec folder.
    pub spec: String,
    /// Path of the copy (instance) opened.
    pub copy: String,
    /// File (tab) shown; none for the spec's first file.
    pub file: Option<String>,
    /// When it was opened, in milliseconds since the Unix epoch.
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub at: i64,
}

/// Which columns of the window the reader collapsed on purpose (LAY-05).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    pub sidebar_collapsed: bool,
    pub right_collapsed: bool,
}

/// What the interface may replace in one write; `None` keeps the field. Recents are not here:
/// only a visit moves them (A2c), so a write of the layout never loses one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct NavigationPatch {
    pub filters: Option<BTreeMap<String, String>>,
    pub collapsed: Option<Vec<String>>,
    pub palette: Option<Vec<String>>,
    pub layout: Option<Layout>,
}

/// Most palette items kept.
pub const PALETTE_KEPT: usize = 8;

impl Navigation {
    /// `self` with what `patch` sets replaced.
    pub fn patched(&self, patch: NavigationPatch) -> Self {
        let mut next = self.clone();
        if let Some(f) = patch.filters {
            next.filters = f;
        }
        if let Some(c) = patch.collapsed {
            next.collapsed = c;
        }
        if let Some(p) = patch.palette {
            next.palette = p.into_iter().take(PALETTE_KEPT).collect();
        }
        if let Some(l) = patch.layout {
            next.layout = l;
        }
        next
    }
}

/// The version 1 format, read only to migrate it.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct V1 {
    filters: BTreeMap<String, String>,
    collapsed: Vec<String>,
    layout: Layout,
}

impl From<V1> for Navigation {
    fn from(v: V1) -> Self {
        Self {
            filters: v.filters,
            collapsed: v.collapsed,
            layout: v.layout,
            ..Self::default()
        }
    }
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    #[serde(flatten)]
    navigation: Navigation,
}

/// How the file read when opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loaded {
    /// Current version, or no file yet.
    Current,
    /// Version 1, converted.
    Migrated,
    /// Damaged or of an unknown version.
    Recreated,
}

/// The file in its folder. Holds no handle: each save replaces the file.
#[derive(Debug, Clone)]
pub struct NavigationStore {
    dir: PathBuf,
}

impl NavigationStore {
    /// The store in `dir` (made by `ensure_dir`), with what it held. Temporary files left by
    /// an interrupted save are removed; a damaged file or one of an unknown version starts over
    /// empty and is reported (USR-05).
    pub fn open(dir: &Path) -> (Self, Navigation, Option<Recreated>) {
        let store = Self {
            dir: dir.to_path_buf(),
        };
        store.remove_temps();
        let (navigation, loaded) = store.load();
        match loaded {
            Loaded::Current => {}
            // Starting over: a failure here leaves the damaged file, read as empty again.
            Loaded::Recreated => {
                let _ = store.save(&Navigation::default());
            }
            // Migrated in place; a failure here migrates again at the next start.
            Loaded::Migrated => {
                let _ = store.save(&navigation);
            }
        }
        let recreated = (loaded == Loaded::Recreated).then_some(Recreated { file: FILE });
        (store, navigation, recreated)
    }

    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    fn load(&self) -> (Navigation, Loaded) {
        let bytes = match fs::read(self.path()) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return (Navigation::default(), Loaded::Current);
            }
            Err(_) => return (Navigation::default(), Loaded::Recreated),
        };
        match serde_json::from_slice::<Version>(&bytes).map(|v| v.version) {
            Ok(VERSION) => match serde_json::from_slice::<OnDisk>(&bytes) {
                Ok(d) => (d.navigation, Loaded::Current),
                Err(_) => (Navigation::default(), Loaded::Recreated),
            },
            Ok(1) => match serde_json::from_slice::<V1>(&bytes) {
                Ok(v1) => (v1.into(), Loaded::Migrated),
                Err(_) => (Navigation::default(), Loaded::Recreated),
            },
            _ => (Navigation::default(), Loaded::Recreated),
        }
    }

    /// Replaces the file with `navigation`. On any failure the previous file stays as it was
    /// and no temporary file is left (USR-08).
    pub fn save(&self, navigation: &Navigation) -> Result<(), UserStateError> {
        self.save_with(navigation, &mut |file, bytes| file.write_all(bytes))
    }

    pub(crate) fn save_with(
        &self,
        navigation: &Navigation,
        write: &mut dyn FnMut(&mut fs::File, &[u8]) -> io::Result<()>,
    ) -> Result<(), UserStateError> {
        let bytes = serde_json::to_vec_pretty(&OnDisk {
            version: VERSION,
            navigation: navigation.clone(),
        })
        .expect("navigation serializes");
        let temp = self.dir.join(crate::write::temp_name(
            FILE,
            std::process::id(),
            next_counter(),
        ));
        let result = (|| {
            let mut file = create_private(&temp)?;
            write(&mut file, &bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, self.path())?;
            make_private(&self.path())?;
            sync_dir(&self.dir)
        })();
        result.map_err(|e| {
            let _ = fs::remove_file(&temp);
            UserStateError::from_io(FILE, &e)
        })
    }

    /// "Esquecer o estado" (USR-06): removes the file and any temporary, then writes an empty
    /// one. Interrupted after the removal, the next start finds no file and opens empty.
    pub fn forget(&self) -> Result<(), UserStateError> {
        self.remove_temps();
        remove_if_present(&self.path()).map_err(|e| UserStateError::from_io(FILE, &e))?;
        sync_dir(&self.dir).map_err(|e| UserStateError::from_io(FILE, &e))?;
        self.save(&Navigation::default())
    }

    /// Size of the file on disk, 0 when absent.
    pub fn bytes(&self) -> u64 {
        fs::metadata(self.path()).map_or(0, |m| m.len())
    }

    fn remove_temps(&self) {
        let prefix = format!(".{FILE}.quire-");
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix) && name.ends_with(".tmp") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn next_counter() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userstate::{Failure, ensure_dir};

    fn store() -> (tempfile::TempDir, NavigationStore) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("user-state");
        ensure_dir(&dir).unwrap();
        let (store, nav, recreated) = NavigationStore::open(&dir);
        assert_eq!((nav, recreated), (Navigation::default(), None));
        (tmp, store)
    }

    fn sample() -> Navigation {
        Navigation {
            recents: vec![
                Recent {
                    project: "/home/dev/acme/acme_billing/.git".into(),
                    spec: "acme-7-invoice-retry".into(),
                    copy: "/home/dev/acme/acme_billing/.specs/features/acme-7-invoice-retry".into(),
                    file: Some("tasks.md".into()),
                    at: 1_700_000_000_000,
                },
                Recent {
                    project: "/home/dev/acme/acme_billing/.git".into(),
                    spec: "acme-3-ledger".into(),
                    copy: "/home/dev/acme/acme_billing/.specs/features/acme-3-ledger".into(),
                    file: None,
                    at: 1_690_000_000_000,
                },
            ],
            filters: BTreeMap::from([("queue.kind".into(), "blocked".into())]),
            collapsed: vec!["/home/dev/acme/acme_portal/.git".into()],
            palette: vec!["command:theme".into()],
            layout: Layout {
                sidebar_collapsed: true,
                right_collapsed: false,
            },
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn saves_atomically_and_reads_back() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        let (_, nav, recreated) = NavigationStore::open(&store.dir);
        assert_eq!((nav, recreated), (sample(), None));
        assert_eq!(names(&store.dir), [FILE]);
    }

    #[test]
    fn a_failed_write_keeps_the_previous_file_and_leaves_no_temporary() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        let before = fs::read(store.path()).unwrap();
        let mut full =
            |_: &mut fs::File, _: &[u8]| Err(io::Error::from(io::ErrorKind::StorageFull));
        let err = store
            .save_with(&Navigation::default(), &mut full)
            .unwrap_err();
        assert_eq!(err.failure, Failure::Full);
        assert_eq!(err.code(), "user_state_full");
        assert_eq!(fs::read(store.path()).unwrap(), before);
        assert_eq!(names(&store.dir), [FILE]);
        // Half a file written, then the failure: same result.
        let mut half = |f: &mut fs::File, b: &[u8]| {
            f.write_all(&b[..b.len() / 2])?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        };
        assert!(store.save_with(&Navigation::default(), &mut half).is_err());
        assert_eq!(fs::read(store.path()).unwrap(), before);
        assert_eq!(names(&store.dir), [FILE]);
    }

    #[test]
    fn a_temporary_left_by_a_crash_is_removed_on_open() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        fs::write(store.dir.join(".navigation.json.quire-1-0.tmp"), "{\"half").unwrap();
        let (_, nav, _) = NavigationStore::open(&store.dir);
        assert_eq!(nav, sample());
        assert_eq!(names(&store.dir), [FILE]);
    }

    #[test]
    fn a_version_1_file_is_migrated_in_place_keeping_layout_filters_and_collapsed() {
        // RES-03/RES-07: the v1 recents held no identity and are dropped; the rest stays.
        let (_tmp, store) = store();
        fs::write(
            store.path(),
            "{\"version\": 1, \"recents\": [\"acme/acme-7\"], \"lastSpec\": \"acme/acme-7\", \"filters\": {\"queue.kind\": \"blocked\"}, \"collapsed\": [\"beta\"], \"layout\": {\"sidebarCollapsed\": true}}",
        )
        .unwrap();
        let (_, nav, recreated) = NavigationStore::open(&store.dir);
        assert_eq!(recreated, None);
        assert!(nav.recents.is_empty());
        assert!(nav.palette.is_empty());
        assert_eq!(nav.filters["queue.kind"], "blocked");
        assert_eq!(nav.collapsed, ["beta"]);
        assert_eq!(
            nav.layout,
            Layout {
                sidebar_collapsed: true,
                right_collapsed: false
            }
        );
        // Written back as version 2 at once.
        let on_disk: serde_json::Value =
            serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(on_disk["version"], 2);
        assert!(on_disk.get("lastSpec").is_none());
        assert_eq!(NavigationStore::open(&store.dir).1, nav);
    }

    #[test]
    fn a_file_written_before_the_layout_reads_with_both_columns_shown() {
        let (_tmp, store) = store();
        fs::write(
            store.path(),
            "{\"version\": 1, \"recents\": [\"acme/acme-7\"], \"collapsed\": [\"beta\"]}",
        )
        .unwrap();
        let (_, nav, recreated) = NavigationStore::open(&store.dir);
        assert_eq!(recreated, None);
        assert_eq!(nav.collapsed, ["beta"]);
        assert_eq!(nav.layout, Layout::default());
    }

    #[test]
    fn a_patch_replaces_only_what_it_sets_and_never_the_recents() {
        let nav = sample();
        let next = nav.patched(NavigationPatch {
            layout: Some(Layout::default()),
            palette: Some((0..12).map(|i| format!("tab:{i}")).collect()),
            ..NavigationPatch::default()
        });
        assert_eq!(next.recents, nav.recents);
        assert_eq!(next.filters, nav.filters);
        assert_eq!(next.collapsed, nav.collapsed);
        assert_eq!(next.layout, Layout::default());
        assert_eq!(next.palette.len(), PALETTE_KEPT);
        assert_eq!(nav.patched(NavigationPatch::default()), nav);
    }

    #[test]
    fn a_damaged_file_or_an_unknown_version_starts_over_empty() {
        for text in [
            "{\"version\": 2, \"recents\": [".to_owned(),
            "{\"version\": 2, \"recents\": [\"acme/acme-7\"]}".to_owned(),
            "{\"version\": 1, \"layout\": 3}".to_owned(),
            "\u{0}\u{1}binary".to_owned(),
            "{\"version\": 99, \"recents\": [\"acme/acme-7\"]}".to_owned(),
            "[]".to_owned(),
        ] {
            let (_tmp, store) = store();
            fs::write(store.path(), &text).unwrap();
            let (_, nav, recreated) = NavigationStore::open(&store.dir);
            assert_eq!(nav, Navigation::default(), "{text}");
            assert_eq!(recreated, Some(Recreated { file: FILE }));
            // Started over on disk, and the notice names only the file.
            let (_, _, again) = NavigationStore::open(&store.dir);
            assert_eq!(again, None, "{text}");
            assert_eq!(
                recreated.unwrap().to_string(),
                "local state recreated (navigation.json)"
            );
        }
    }

    #[test]
    fn forget_leaves_an_empty_file() {
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        fs::write(
            store.dir.join(".navigation.json.quire-9-9.tmp"),
            "acme/acme-7",
        )
        .unwrap();
        store.forget().unwrap();
        let (_, nav, recreated) = NavigationStore::open(&store.dir);
        // RES-06: forgotten, the recents start empty.
        assert!(nav.recents.is_empty());
        assert_eq!((nav, recreated), (Navigation::default(), None));
        assert_eq!(names(&store.dir), [FILE]);
        assert!(!fs::read_to_string(store.path()).unwrap().contains("acme"));
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_and_the_file_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, store) = store();
        store.save(&sample()).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&store.dir), 0o700);
        assert_eq!(mode(&store.path()), 0o600);
        // A folder made wider by hand is narrowed again.
        fs::set_permissions(&store.dir, fs::Permissions::from_mode(0o755)).unwrap();
        ensure_dir(&store.dir).unwrap();
        assert_eq!(mode(&store.dir), 0o700);
    }
}
