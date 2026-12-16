//! Projects, specs and instances, with deduplication across worktrees.
//!
//! A spec is identified by `(project, folder name)` (DUP-02). Each copy on disk is an
//! [`Instance`]. Instances whose primary files have the same content are identical; when any
//! differs, the spec shows the "N versões" badge with N = number of different contents (DUP-03,
//! FIL-03). The default instance is the most recently modified one, ties broken by path
//! (DUP-04, A3), unless the main checkout has the same content: then it is the main copy
//! (DEF-01). See [`default_index`].

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use xxhash_rust::xxh3::Xxh3;

use crate::config::Config;
use crate::git::{GitResolver, NameSource, ProjectIdentity};
use crate::preset;
use crate::scan::Discovery;
use crate::scope;

/// Main checkout or linked worktree (DUP-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum InstanceKind {
    Checkout,
    Worktree,
}

/// One copy of a spec folder on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub spec_dir: PathBuf,
    pub repo_root: PathBuf,
    pub branch: Option<String>,
    pub kind: InstanceKind,
    /// Largest mtime among the primary files, in ms since the Unix epoch (A3).
    pub mtime_ms: Option<i64>,
    /// Hash of the primary files (names and LF-normalized content).
    pub content_hash: String,
    /// Some primary file could not be read, so `content_hash` does not describe the content.
    pub unreadable: bool,
    /// All regular files of the folder, sorted.
    pub files: Vec<String>,
}

/// State of an instance compared with a reference instance (normally the open one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceState {
    Identical,
    Diverges,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub folder: String,
    /// Issue key from the folder name, per the project's preset (`ACME-142`).
    pub issue_key: Option<String>,
    /// Sorted by path.
    pub instances: Vec<Instance>,
    /// Index into `instances` of the default instance (DUP-04).
    pub default_index: usize,
}

/// How many different contents the copies have, or `None` when they all agree. It counts versions,
/// not copies: two versions in three copies are 2, as the queue says (FIL-03).
pub fn versions_badge<'a>(hashes: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let versions = hashes.into_iter().collect::<HashSet<_>>().len();
    (versions > 1).then_some(versions)
}

impl Spec {
    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// `true` when the primary files of at least two instances differ.
    pub fn diverges(&self) -> bool {
        self.instances
            .windows(2)
            .any(|w| w[0].content_hash != w[1].content_hash)
    }

    /// N for the "N versões" badge, or `None` when all copies are identical (DUP-03).
    pub fn versions_badge(&self) -> Option<usize> {
        versions_badge(self.instances.iter().map(|i| i.content_hash.as_str()))
    }

    pub fn default_instance(&self) -> Option<&Instance> {
        self.instances.get(self.default_index)
    }

    /// State of instance `index` relative to instance `reference` (DUP-05).
    pub fn state_of(&self, index: usize, reference: usize) -> Option<InstanceState> {
        let a = self.instances.get(index)?;
        let b = self.instances.get(reference)?;
        Some(if a.content_hash == b.content_hash {
            InstanceState::Identical
        } else {
            InstanceState::Diverges
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub key: PathBuf,
    pub name: String,
    pub name_source: NameSource,
    pub origin_url: Option<String>,
    pub git_error: Option<crate::GitError>,
    /// Configured alias (DUP-01); shown instead of `name` when set.
    pub alias: Option<String>,
    /// Name of the preset in use (PST-02).
    pub preset: String,
    /// Preset suggested from the folder structure when none is configured (PST-01).
    pub suggested_preset: Option<String>,
    /// Sorted by folder name.
    pub specs: Vec<Spec>,
}

impl Project {
    pub fn display_name(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

/// Index of the default instance (DUP-04).
///
/// The newest copy wins, then the first path. When a main checkout has the same content as that
/// copy, the main one opens instead, even if it is older (DEF-01); with several, the same order
/// decides between them (DEF-03). A main copy that differs from the newest one changes nothing
/// (DEF-02). "Same content" is `content_hash`, so only primary files count, and a copy that could
/// not be read is never equal to another.
pub fn default_index(instances: &[Instance]) -> usize {
    let first = |wanted: &dyn Fn(&Instance) -> bool| {
        instances
            .iter()
            .enumerate()
            .filter(|(_, i)| wanted(i))
            .min_by(|(_, a), (_, b)| {
                b.mtime_ms
                    .cmp(&a.mtime_ms)
                    .then_with(|| a.spec_dir.cmp(&b.spec_dir))
            })
    };
    let Some((newest_index, newest)) = first(&|_| true) else {
        return 0;
    };
    first(&|i| {
        i.kind == InstanceKind::Checkout
            && !i.unreadable
            && !newest.unreadable
            && i.content_hash == newest.content_hash
    })
    .map_or(newest_index, |(main_index, _)| main_index)
}

/// Content hash and newest mtime of the primary files of a folder of the worktree `worktree`.
pub fn fingerprint(
    worktree: &Path,
    spec_dir: &Path,
    files: &[String],
    is_primary: &dyn Fn(&str) -> bool,
) -> (String, Option<i64>) {
    let (hash, newest, _) = fingerprint_checked(worktree, spec_dir, files, is_primary);
    (hash, newest)
}

/// [`fingerprint`], plus whether some primary file could not be read (its marker is in the
/// hash, so the hash is only good until the file reads again).
///
/// Each file is opened through [`scope::open_checked`]: a file that leads out of `worktree` when
/// it is opened (a link pointed elsewhere after the listing) is never read and counts as
/// unreadable (SCP-02, SCP-05). The mtime is the open file's; for a file that is not opened it is
/// the link's own, so nothing about an outside target is taken.
pub fn fingerprint_checked(
    worktree: &Path,
    spec_dir: &Path,
    files: &[String],
    is_primary: &dyn Fn(&str) -> bool,
) -> (String, Option<i64>, bool) {
    let mut hasher = Xxh3::new();
    let mut newest: Option<i64> = None;
    let mut unreadable = false;
    for name in files.iter().filter(|f| is_primary(f)) {
        let path = spec_dir.join(name);
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        let (read, meta) = match scope::open_checked(worktree, &path) {
            Ok((mut file, _)) => {
                let mut bytes = Vec::new();
                let read = file.read_to_end(&mut bytes).map(|_| bytes);
                (read.ok(), file.metadata())
            }
            Err(_) => (None, fs::symlink_metadata(&path)),
        };
        match read {
            Some(bytes) => {
                let normalized = normalize_newlines(&bytes);
                hasher.update(&(normalized.len() as u64).to_le_bytes());
                hasher.update(&normalized);
            }
            // Unreadable files, and files that lead out of the worktree, still count as
            // "present but different from readable ones".
            None => {
                unreadable = true;
                hasher.update(b"\xffunreadable");
            }
        }
        let mtime = meta
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_millis()).ok());
        newest = newest.max(mtime);
    }
    (format!("{:032x}", hasher.digest128()), newest, unreadable)
}

fn normalize_newlines(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut it = bytes.iter().peekable();
    while let Some(&b) = it.next() {
        if b == b'\r' && it.peek() == Some(&&b'\n') {
            continue;
        }
        out.push(b);
    }
    out
}

/// Groups discoveries into projects and specs, resolving git facts, presets and fingerprints.
///
/// Folders without any primary file of their project's preset are dropped (DSC-02).
pub fn build_projects(
    discoveries: &[Discovery],
    git: &mut GitResolver,
    config: &Config,
) -> Vec<Project> {
    let mut identities: HashMap<PathBuf, ProjectIdentity> = HashMap::new();
    let mut groups: BTreeMap<PathBuf, BTreeMap<String, Vec<Instance>>> = BTreeMap::new();
    for d in discoveries {
        let identity = git.project(&d.repo_root);
        let preset = config.preset_for(&identity.name);
        if !d.files.iter().any(|f| preset.is_primary(f)) {
            continue;
        }
        let facts = git.worktree_facts(&d.repo_root);
        let (content_hash, mtime_ms, unreadable) =
            fingerprint_checked(&d.repo_root, &d.spec_dir, &d.files, &|f| {
                preset.is_primary(f)
            });
        let instance = Instance {
            spec_dir: d.spec_dir.clone(),
            repo_root: d.repo_root.clone(),
            branch: facts.branch,
            kind: if facts.linked {
                InstanceKind::Worktree
            } else {
                InstanceKind::Checkout
            },
            mtime_ms,
            content_hash,
            unreadable,
            files: d.files.clone(),
        };
        let list = groups
            .entry(identity.key.clone())
            .or_default()
            .entry(d.folder.clone())
            .or_default();
        if !list.iter().any(|i| i.spec_dir == instance.spec_dir) {
            list.push(instance);
        }
        identities.entry(identity.key.clone()).or_insert(identity);
    }
    let mut projects: Vec<Project> = groups
        .into_iter()
        .filter_map(|(key, specs)| {
            let id = identities.remove(&key)?;
            let preset = config.preset_for(&id.name);
            let specs: Vec<Spec> = specs
                .into_iter()
                .map(|(folder, mut instances)| {
                    instances.sort_by(|a, b| a.spec_dir.cmp(&b.spec_dir));
                    let default_index = default_index(&instances);
                    Spec {
                        issue_key: preset.issue_key(&folder),
                        folder,
                        instances,
                        default_index,
                    }
                })
                .collect();
            let folders: Vec<&[String]> = specs
                .iter()
                .flat_map(|s| s.instances.iter().map(|i| i.files.as_slice()))
                .collect();
            let suggested_preset = if config.has_explicit_preset(&id.name) {
                None
            } else {
                preset::suggest(&preset.name, &folders).map(str::to_owned)
            };
            Some(Project {
                key,
                alias: config.alias_for(&id.name).map(str::to_owned),
                preset: preset.name.clone(),
                suggested_preset,
                name: id.name,
                name_source: id.name_source,
                origin_url: id.origin_url,
                git_error: id.git_error,
                specs,
            })
        })
        .collect();
    projects.sort_by(|a, b| {
        a.display_name()
            .cmp(b.display_name())
            .then_with(|| a.key.cmp(&b.key))
    });
    projects
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C4a (SCP-02): the newest mtime of a copy is the opened file's; a link out of the worktree
    /// gives its own mtime, never its target's. A link inside still gives its target's.
    #[cfg(unix)]
    #[test]
    fn the_mtime_of_a_link_out_of_the_worktree_is_its_own() {
        use std::os::unix::fs::symlink;
        use std::time::{Duration, SystemTime};
        let tmp = tempfile::tempdir().unwrap();
        let (work, away) = (tmp.path().join("work"), tmp.path().join("away"));
        let dir = work.join("spec");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&away).unwrap();
        let future = UNIX_EPOCH + Duration::from_secs(4_102_444_800); // 2100-01-01
        let future_ms = i64::try_from(future.duration_since(UNIX_EPOCH).unwrap().as_millis()).ok();
        for target in [away.join("t.md"), work.join("t.md")] {
            fs::write(&target, "x").unwrap();
            fs::File::options()
                .write(true)
                .open(&target)
                .unwrap()
                .set_modified(future)
                .unwrap();
        }
        let files = ["spec.md".to_owned()];
        let md = |_: &str| true;
        symlink(away.join("t.md"), dir.join("spec.md")).unwrap();
        let (_, newest) = fingerprint(&work, &dir, &files, &md);
        assert!(newest.is_some() && newest < future_ms, "{newest:?}");
        assert!(SystemTime::now() < future);

        fs::remove_file(dir.join("spec.md")).unwrap();
        symlink(work.join("t.md"), dir.join("spec.md")).unwrap();
        assert_eq!(fingerprint(&work, &dir, &files, &md).1, future_ms);
    }

    fn inst(path: &str, mtime: Option<i64>, hash: &str) -> Instance {
        Instance {
            spec_dir: PathBuf::from(path),
            repo_root: PathBuf::from("/r"),
            branch: None,
            kind: InstanceKind::Checkout,
            mtime_ms: mtime,
            content_hash: hash.into(),
            unreadable: false,
            files: vec![],
        }
    }

    fn worktree(path: &str, mtime: Option<i64>, hash: &str) -> Instance {
        Instance {
            kind: InstanceKind::Worktree,
            ..inst(path, mtime, hash)
        }
    }

    fn spec(instances: Vec<Instance>) -> Spec {
        let default_index = default_index(&instances);
        Spec {
            folder: "s".into(),
            issue_key: None,
            instances,
            default_index,
        }
    }

    #[test]
    fn identical_copies_have_no_badge() {
        let s = spec(vec![inst("/a", Some(1), "h"), inst("/b", Some(2), "h")]);
        assert!(!s.diverges());
        assert_eq!(s.versions_badge(), None);
        assert_eq!(s.instance_count(), 2);
    }

    #[test]
    fn divergent_copies_show_version_count_and_state() {
        let s = spec(vec![
            inst("/a", Some(1), "h1"),
            inst("/b", Some(2), "h2"),
            inst("/c", Some(3), "h1"),
        ]);
        assert_eq!(s.versions_badge(), Some(2), "versions, not copies (FIL-03)");
        assert_eq!(s.state_of(0, 2), Some(InstanceState::Identical));
        assert_eq!(s.state_of(1, 2), Some(InstanceState::Diverges));
        assert_eq!(s.state_of(9, 0), None);
    }

    #[test]
    fn default_is_newest_then_alphabetical() {
        assert_eq!(
            default_index(&[inst("/a", Some(1), "h"), inst("/b", Some(5), "h")]),
            1
        );
        assert_eq!(
            default_index(&[inst("/b", Some(5), "h"), inst("/a", Some(5), "h")]),
            1
        );
        assert_eq!(
            default_index(&[inst("/a", None, "h"), inst("/b", Some(0), "h")]),
            1
        );
        assert_eq!(default_index(&[]), 0);
    }

    #[test]
    fn def_01_the_main_copy_opens_when_a_newer_worktree_has_the_same_content() {
        assert_eq!(
            default_index(&[worktree("/a", Some(9), "h"), inst("/b", Some(1), "h")]),
            1
        );
        // Same date: the worktree's path comes first, and the main copy still opens.
        assert_eq!(
            default_index(&[worktree("/a", Some(5), "h"), inst("/b", Some(5), "h")]),
            1
        );
    }

    #[test]
    fn def_02_the_newest_copy_opens_when_the_main_one_differs_from_it() {
        assert_eq!(
            default_index(&[inst("/a", Some(1), "h1"), worktree("/b", Some(9), "h2")]),
            1
        );
        // The main copy equals another worktree, not the newest one.
        assert_eq!(
            default_index(&[
                inst("/a", Some(1), "h1"),
                worktree("/b", Some(5), "h1"),
                worktree("/c", Some(9), "h2"),
            ]),
            2
        );
    }

    #[test]
    fn def_03_without_one_main_copy_the_newest_decides() {
        // Only worktrees, as in a bare repository.
        assert_eq!(
            default_index(&[worktree("/a", Some(1), "h"), worktree("/b", Some(9), "h")]),
            1
        );
        // Two main copies equal to the newest: the newest of them, then the first path.
        let mains = |a, b| {
            default_index(&[
                inst("/a", Some(a), "h"),
                inst("/b", Some(b), "h"),
                worktree("/c", Some(9), "h"),
            ])
        };
        assert_eq!((mains(1, 2), mains(2, 1), mains(2, 2)), (1, 0, 0));
    }

    #[test]
    fn an_unreadable_copy_never_counts_as_equal() {
        // Both hashes hold only the unreadable marker.
        let unreadable = |i: Instance| Instance {
            unreadable: true,
            ..i
        };
        let (main, tree) = (inst("/a", Some(1), "h"), worktree("/b", Some(9), "h"));
        for copies in [
            [unreadable(main.clone()), unreadable(tree.clone())],
            [unreadable(main.clone()), tree.clone()],
            [main, unreadable(tree)],
        ] {
            assert_eq!(default_index(&copies), 1);
        }
    }

    #[test]
    fn fingerprint_ignores_line_endings_and_non_primary_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("spec.md"), "x\ny\n").unwrap();
        fs::write(b.join("spec.md"), "x\r\ny\r\n").unwrap();
        fs::write(b.join("image.png"), "binary").unwrap();
        let md = |f: &str| f.ends_with(".md");
        let files_a = vec!["spec.md".to_owned()];
        let files_b = vec!["image.png".to_owned(), "spec.md".to_owned()];
        let (ha, ma) = fingerprint(tmp.path(), &a, &files_a, &md);
        let (hb, _) = fingerprint(tmp.path(), &b, &files_b, &md);
        assert_eq!(ha, hb);
        assert!(ma.is_some());
        fs::write(b.join("spec.md"), "x\ny\nz\n").unwrap();
        assert_ne!(ha, fingerprint(tmp.path(), &b, &files_b, &md).0);
    }

    #[test]
    fn a_missing_primary_file_is_a_divergence() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("spec.md"), "x").unwrap();
        fs::write(tmp.path().join("tasks.md"), "y").unwrap();
        let md = |f: &str| f.ends_with(".md");
        let one = fingerprint(tmp.path(), tmp.path(), &["spec.md".to_owned()], &md).0;
        let two = fingerprint(
            tmp.path(),
            tmp.path(),
            &["spec.md".to_owned(), "tasks.md".to_owned()],
            &md,
        )
        .0;
        assert_ne!(one, two);
    }
}
