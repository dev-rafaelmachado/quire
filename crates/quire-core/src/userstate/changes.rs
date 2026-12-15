//! What changed since it was seen (A3c): the "alterada" marks of every copy of the workspace
//! and the two texts of "Ver o que mudou".
//!
//! A file is **changed** when the version on disk differs from its mark in `seen.sqlite`. The
//! version on disk is known by its fingerprint, and hashing every file of the workspace each
//! time would be the cost of A3c; the [`ChangeTracker`] keeps the fingerprint of each file
//! with the size and mtime the index recorded for it, and hashes a file again only when one
//! of them moved (TEC-10, CHG-07). [`ChangeStats::files_hashed`] counts that work.
//!
//! The key of everything is the identity of R3 (copy, spec folder, file): marking copy A never
//! clears copy B (CHG-06). Nothing here uses git, so changes not committed count too (CHG-03).
//!
//! For the triage (A2a), [`CopyChanges`] is the optional `changed` input of a copy: whether it
//! has a changed file, which ones ([`CopyChanges::names`]) and since when.

use std::collections::{HashMap, HashSet};

use crate::index::InstanceInfo;
use crate::scope;

use super::UserStateError;
use super::reading::{self, Disk, Reading, SeenKey};
use super::seen::{NoBase, SeenStore};

/// A Markdown file of a copy whose version on disk is not the one seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub name: String,
    /// When the version seen was seen (ms since the Unix epoch): changed since then.
    pub seen_at: i64,
    /// mtime of the version on disk as the index recorded it (ms): when it changed.
    pub changed_at: Option<i64>,
    /// Why there is no diff ("mudou, diff indisponível", CHG-04); `None` when the text of the
    /// version seen is kept.
    pub missing: Option<NoBase>,
}

/// The changed files of one copy of a spec (one instance of the index).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CopyChanges {
    /// The instance of the index.
    pub instance_id: i64,
    /// Sorted by name; empty when nothing changed since it was seen.
    pub files: Vec<ChangedFile>,
    /// Marked files that could not be read now: nothing is claimed about them (SEEN-04).
    pub unavailable: u32,
}

impl CopyChanges {
    /// Whether the copy has a file changed since it was seen (the `changed` signal).
    pub fn changed(&self) -> bool {
        !self.files.is_empty()
    }

    /// The last change among the changed files ("alterada há…"), from the index's mtimes.
    pub fn changed_at(&self) -> Option<i64> {
        self.files.iter().filter_map(|f| f.changed_at).max()
    }

    /// The oldest mark among the changed files: the copy changed since then.
    pub fn seen_at(&self) -> Option<i64> {
        self.files.iter().map(|f| f.seen_at).min()
    }

    /// Names of the changed files, for the triage's `ChangedInput { files }`.
    pub fn names(&self) -> Vec<String> {
        self.files.iter().map(|f| f.name.clone()).collect()
    }
}

/// Work done by the tracker since the last [`ChangeTracker::take_stats`] (TEC-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChangeStats {
    /// Copies looked at.
    pub copies: u32,
    /// Markdown files looked at (with or without a mark).
    pub files_checked: u32,
    /// Files read and hashed because their size or mtime moved (or were never hashed).
    pub files_hashed: u32,
}

/// The fingerprint of a file at a size and mtime of the index.
#[derive(Debug, Clone)]
struct Known {
    size: u64,
    mtime: i64,
    hash: String,
}

/// The "alterada" marks of the workspace, recomputed incrementally. Memory only: the
/// fingerprints it keeps are of files on disk, never texts.
#[derive(Debug, Default)]
pub struct ChangeTracker {
    known: HashMap<String, Known>,
    stats: ChangeStats,
}

impl ChangeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The work counted since the last call, which starts the count again.
    pub fn take_stats(&mut self) -> ChangeStats {
        std::mem::take(&mut self.stats)
    }

    /// Forgets every fingerprint (after "Esquecer o que vi", or to measure a cold start).
    pub fn clear(&mut self) {
        self.known.clear();
    }

    /// The changed files of one copy. `info.files` carries the size and mtime of each file as
    /// the index recorded them; a file is read (through the scope check of C4a) and hashed
    /// only when it has a mark and those moved since the last time.
    pub fn copy(
        &mut self,
        store: &SeenStore,
        info: &InstanceInfo,
    ) -> Result<CopyChanges, UserStateError> {
        self.copy_with(store, info, &mut |_| {})
    }

    /// `copy` for every instance, dropping what is kept for files no longer listed.
    pub fn scan(
        &mut self,
        store: &SeenStore,
        infos: &[InstanceInfo],
    ) -> Result<Vec<CopyChanges>, UserStateError> {
        let mut live = HashSet::new();
        let out = infos
            .iter()
            .map(|info| self.copy_with(store, info, &mut |id| _ = live.insert(id)))
            .collect::<Result<Vec<_>, _>>()?;
        self.known.retain(|id, _| live.contains(id));
        Ok(out)
    }

    fn copy_with(
        &mut self,
        store: &SeenStore,
        info: &InstanceInfo,
        seen: &mut dyn FnMut(String),
    ) -> Result<CopyChanges, UserStateError> {
        let files: Vec<&(String, u64, Option<i64>)> = info
            .files
            .iter()
            .filter(|(name, _, _)| reading::eligible(name))
            .collect();
        let ids: Vec<String> = files
            .iter()
            .map(|(name, _, _)| SeenKey::new(&info.repo_root, &info.path, name).identity())
            .collect();
        let marks = store.marks(&ids)?;
        self.stats.copies += 1;
        let mut out = CopyChanges {
            instance_id: info.id,
            ..CopyChanges::default()
        };
        for ((file, id), mark) in files.into_iter().zip(ids).zip(marks) {
            let (name, size, mtime) = (&file.0, file.1, file.2);
            self.stats.files_checked += 1;
            // Never seen, or marked as not seen: "não visto", not "alterada"; nothing to hash.
            let Some(mark) = mark else { continue };
            let cached = self
                .known
                .get(&id)
                .filter(|k| k.size == size && Some(k.mtime) == mtime)
                .map(|k| k.hash.clone());
            let hash = match cached {
                Some(hash) => hash,
                None => {
                    self.stats.files_hashed += 1;
                    match scope::read_if_present(&info.repo_root, &info.path.join(name)) {
                        Ok(Some(bytes)) => {
                            let hash = reading::fingerprint(&bytes);
                            if let Some(mtime) = mtime {
                                let known = Known {
                                    size,
                                    mtime,
                                    hash: hash.clone(),
                                };
                                self.known.insert(id.clone(), known);
                            }
                            hash
                        }
                        // Gone since the index listed it: the next scan drops it.
                        Ok(None) => continue,
                        Err(_) => {
                            out.unavailable += 1;
                            continue;
                        }
                    }
                }
            };
            seen(id);
            if hash != mark.hash {
                out.files.push(ChangedFile {
                    name: name.clone(),
                    seen_at: mark.seen_at,
                    changed_at: mtime,
                    missing: mark.missing,
                });
            }
        }
        Ok(out)
    }
}

/// Why "Ver o que mudou" has no diff to show (CHG-04, CHG-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum NoDiff {
    /// The file has no mark: never seen, or marked as not seen.
    Unseen,
    /// The version seen was never shown ("nunca aberto"): only its fingerprint is kept.
    Unshown,
    /// The version seen was over the per-file limit.
    TooLarge,
    /// The version seen was not text.
    NotText,
    /// The text of the version seen was dropped to keep the budget ("base descartada").
    Evicted,
    /// A mark from before the reason was recorded.
    Unknown,
    /// The version on disk is not text.
    CurrentNotText,
    /// The file cannot be read now (SEEN-04).
    Unreadable,
    /// The file is gone.
    Gone,
}

impl From<NoBase> for NoDiff {
    fn from(why: NoBase) -> Self {
        match why {
            NoBase::Unshown => Self::Unshown,
            NoBase::TooLarge => Self::TooLarge,
            NoBase::NotText => Self::NotText,
            NoBase::Evicted => Self::Evicted,
            NoBase::Unknown => Self::Unknown,
        }
    }
}

/// The two sides of "Ver o que mudou".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffSource {
    /// The text seen and the text now.
    Ready {
        before: String,
        after: String,
        /// When `before` was seen.
        seen_at: i64,
        /// From the pair V1→V2 of this reading: the mark already moved to `after`.
        from_pair: bool,
        /// A later version reached the disk while the pair was open ("nova versão", SEEN-02).
        newer: bool,
    },
    /// The disk holds the version seen: nothing changed ("nada mudou").
    Same { seen_at: i64 },
    /// No diff, and why.
    Unavailable {
        reason: NoDiff,
        seen_at: Option<i64>,
    },
}

/// What "Ver o que mudou" shows for `key`, with `disk` read just now. The pair V1→V2 of this
/// reading comes first (the mark already moved to V2); otherwise the text kept with the mark
/// against the disk. Reads only: no mark moves and no base is consumed (CHG-02), and nothing
/// comes from git, so changes not committed show too (CHG-03).
pub fn diff_source(
    reading: &Reading,
    store: &SeenStore,
    key: &SeenKey,
    disk: &Disk,
) -> Result<DiffSource, UserStateError> {
    if let Some(pair) = reading.pair(key) {
        return Ok(match &pair.base {
            Some(before) => DiffSource::Ready {
                before: before.clone(),
                after: pair.current.clone(),
                seen_at: pair.base_seen_at,
                from_pair: true,
                newer: pair.newer.is_some(),
            },
            None => DiffSource::Unavailable {
                reason: pair.base_missing.unwrap_or(NoBase::Unknown).into(),
                seen_at: Some(pair.base_seen_at),
            },
        });
    }
    let bytes = match disk {
        Disk::Failed => {
            return Ok(DiffSource::Unavailable {
                reason: NoDiff::Unreadable,
                seen_at: None,
            });
        }
        Disk::Gone => {
            return Ok(DiffSource::Unavailable {
                reason: NoDiff::Gone,
                seen_at: None,
            });
        }
        Disk::Bytes(b) => b,
    };
    let Some(entry) = store.get(&key.identity())? else {
        return Ok(DiffSource::Unavailable {
            reason: NoDiff::Unseen,
            seen_at: None,
        });
    };
    let seen_at = entry.seen_at;
    if reading::fingerprint(bytes) == entry.hash {
        return Ok(DiffSource::Same { seen_at });
    }
    let Some(before) = entry.base else {
        return Ok(DiffSource::Unavailable {
            reason: entry.missing.unwrap_or(NoBase::Unknown).into(),
            seen_at: Some(seen_at),
        });
    };
    match std::str::from_utf8(bytes) {
        Ok(after) => Ok(DiffSource::Ready {
            before,
            after: after.to_owned(),
            seen_at,
            from_pair: false,
            newer: false,
        }),
        Err(_) => Ok(DiffSource::Unavailable {
            reason: NoDiff::CurrentNotText,
            seen_at: Some(seen_at),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userstate::reading::OpenOrigin;
    use crate::userstate::seen::Limits;
    use crate::userstate::{SeenEntry, ensure_dir};
    use std::fs;
    use std::path::{Path, PathBuf};

    const V1: &str = "# Spec\n\nVersão um.\n";
    const V2: &str = "# Spec\n\nVersão dois, sem commit.\n";

    struct Ws {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        store: SeenStore,
    }

    /// A workspace with no git at all (CHG-03) and an empty store.
    fn ws(limits: Limits) -> Ws {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("user-state");
        let dir = ensure_dir(&dir).unwrap();
        let (store, _) = SeenStore::open(&dir, limits).unwrap();
        Ws {
            _tmp: tmp,
            root,
            store,
        }
    }

    /// Writes the files of one copy of the spec `demo` and returns it as the index would.
    fn copy(root: &Path, id: i64, copy: &str, files: &[(&str, &str)]) -> InstanceInfo {
        let repo_root = root.join(copy);
        let path = repo_root.join(".specs/features/demo");
        fs::create_dir_all(&path).unwrap();
        for (name, text) in files {
            fs::write(path.join(name), text).unwrap();
        }
        info(id, &repo_root, &path)
    }

    /// The instance as the index lists it now: size and mtime from the disk.
    fn info(id: i64, repo_root: &Path, path: &Path) -> InstanceInfo {
        let mut files: Vec<(String, u64, Option<i64>)> = fs::read_dir(path)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let meta = e.metadata().unwrap();
                let mtime = meta
                    .modified()
                    .unwrap()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as i64;
                (
                    e.file_name().to_string_lossy().into_owned(),
                    meta.len(),
                    Some(mtime),
                )
            })
            .collect();
        files.sort();
        InstanceInfo {
            id,
            spec_id: 1,
            project_id: 1,
            path: path.to_path_buf(),
            repo_root: repo_root.to_path_buf(),
            project_name: "demo".into(),
            preset: "tlc-spec-driven".into(),
            files,
        }
    }

    fn key(i: &InstanceInfo, name: &str) -> SeenKey {
        SeenKey::new(&i.repo_root, &i.path, name)
    }

    fn see(store: &mut SeenStore, i: &InstanceInfo, name: &str, text: &str, at: i64) {
        let id = key(i, name).identity();
        store
            .mark(&id, &reading::fingerprint(text.as_bytes()), Some(text), at)
            .unwrap();
    }

    fn rewrite(i: &InstanceInfo, name: &str, text: &str) -> InstanceInfo {
        fs::write(i.path.join(name), text).unwrap();
        info(i.id, &i.repo_root, &i.path)
    }

    #[test]
    fn chg_01_a_file_changed_since_seen_is_listed_with_when() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let a = copy(
            &root,
            1,
            "main",
            &[("spec.md", V1), ("design.md", V1), ("gates.jsonl", "{}\n")],
        );
        see(&mut store, &a, "spec.md", V1, 10);
        see(&mut store, &a, "design.md", V1, 20);
        let mut t = ChangeTracker::new();
        let none = t.copy(&store, &a).unwrap();
        assert!(!none.changed());
        assert_eq!((none.changed_at(), none.seen_at()), (None, None));
        let a = rewrite(&a, "spec.md", V2);
        let got = t.copy(&store, &a).unwrap();
        assert!(got.changed());
        assert_eq!(got.names(), ["spec.md"]);
        let mtime = a.files.iter().find(|f| f.0 == "spec.md").unwrap().2;
        assert_eq!(
            got.files[0],
            ChangedFile {
                name: "spec.md".into(),
                seen_at: 10,
                changed_at: mtime,
                missing: None,
            }
        );
        assert_eq!((got.changed_at(), got.seen_at()), (mtime, Some(10)));
        // Never seen is "não visto", not "alterada".
        let b = rewrite(&a, "tasks.md", V2);
        assert_eq!(t.copy(&store, &b).unwrap().names(), ["spec.md"]);
    }

    #[test]
    fn chg_06_marking_copy_a_leaves_the_divergent_copy_b_changed() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let a = copy(&root, 1, "main", &[("spec.md", V1)]);
        let b = copy(&root, 2, "wt-feature", &[("spec.md", V1)]);
        see(&mut store, &a, "spec.md", V1, 1);
        see(&mut store, &b, "spec.md", V1, 1);
        let a = rewrite(&a, "spec.md", V2);
        let b = rewrite(&b, "spec.md", V2);
        let mut t = ChangeTracker::new();
        let both = t.scan(&store, &[a.clone(), b.clone()]).unwrap();
        assert!(both.iter().all(CopyChanges::changed));
        // Copy A is read (marked as seen at V2): copy B keeps its mark at V1.
        let mut r = Reading::new();
        let fp2 = reading::fingerprint(V2.as_bytes());
        let disk = Disk::Bytes(V2.as_bytes().to_vec());
        r.shown(
            &mut store,
            &key(&a, "spec.md"),
            &disk,
            &fp2,
            OpenOrigin::Direct,
            2,
        )
        .unwrap();
        let after = t.scan(&store, &[a, b]).unwrap();
        assert_eq!(
            after.iter().map(CopyChanges::changed).collect::<Vec<_>>(),
            [false, true]
        );
        assert_eq!(after[1].instance_id, 2);
    }

    #[test]
    fn chg_07_a_recompute_hashes_only_what_moved() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let mut infos = vec![];
        for (n, name) in ["main", "wt-a", "wt-b"].iter().enumerate() {
            let i = copy(
                &root,
                n as i64 + 1,
                name,
                &[("spec.md", V1), ("design.md", V1), ("tasks.md", V1)],
            );
            for f in ["spec.md", "design.md", "tasks.md"] {
                see(&mut store, &i, f, V1, 1);
            }
            infos.push(i);
        }
        let mut t = ChangeTracker::new();
        t.scan(&store, &infos).unwrap();
        assert_eq!(
            t.take_stats(),
            ChangeStats {
                copies: 3,
                files_checked: 9,
                files_hashed: 9
            }
        );
        // Nothing moved: nothing is read.
        let same = t.scan(&store, &infos).unwrap();
        assert!(same.iter().all(|c| !c.changed()));
        assert_eq!(t.take_stats().files_hashed, 0);
        // One file changed (size and mtime from the index): one file hashed.
        infos[1] = rewrite(&infos[1], "design.md", V2);
        let one = t.scan(&store, &infos).unwrap();
        let stats = t.take_stats();
        assert_eq!((stats.files_checked, stats.files_hashed), (9, 1));
        assert_eq!(one[1].names(), ["design.md"]);
        // A mark that moves needs no hashing either: the disk did not move.
        see(&mut store, &infos[1], "design.md", V2, 2);
        assert!(t.scan(&store, &infos).unwrap().iter().all(|c| !c.changed()));
        assert_eq!(t.take_stats().files_hashed, 0);
    }

    #[test]
    fn a_file_that_cannot_be_read_claims_nothing() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let a = copy(&root, 1, "main", &[("spec.md", V1)]);
        see(&mut store, &a, "spec.md", V1, 1);
        // A link that leads out of the worktree is refused by the scope check (C4a).
        #[cfg(unix)]
        {
            fs::write(root.join("fora.md"), V2).unwrap();
            fs::remove_file(a.path.join("spec.md")).unwrap();
            std::os::unix::fs::symlink(root.join("fora.md"), a.path.join("spec.md")).unwrap();
            let a = info(1, &a.repo_root, &a.path);
            let got = ChangeTracker::new().copy(&store, &a).unwrap();
            assert_eq!((got.changed(), got.unavailable), (false, 1));
        }
    }

    #[test]
    fn chg_02_chg_03_the_diff_reads_the_text_seen_and_consumes_nothing() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let a = copy(&root, 1, "main", &[("spec.md", V1)]);
        see(&mut store, &a, "spec.md", V1, 7);
        let k = key(&a, "spec.md");
        let r = Reading::new();
        let same = diff_source(&r, &store, &k, &Disk::Bytes(V1.into())).unwrap();
        assert_eq!(same, DiffSource::Same { seen_at: 7 });
        // V2 written, not committed (there is no git here at all).
        let before = store.get(&k.identity()).unwrap();
        for _ in 0..2 {
            let got = diff_source(&r, &store, &k, &Disk::Bytes(V2.into())).unwrap();
            assert_eq!(
                got,
                DiffSource::Ready {
                    before: V1.into(),
                    after: V2.into(),
                    seen_at: 7,
                    from_pair: false,
                    newer: false
                }
            );
        }
        assert_eq!(store.get(&k.identity()).unwrap(), before, "the base stays");
    }

    #[test]
    fn chg_02_once_read_the_diff_comes_from_the_pair() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits::default());
        let a = copy(&root, 1, "main", &[("spec.md", V1)]);
        see(&mut store, &a, "spec.md", V1, 7);
        let k = key(&a, "spec.md");
        let mut r = Reading::new();
        let disk = Disk::Bytes(V2.into());
        let fp2 = reading::fingerprint(V2.as_bytes());
        r.shown(&mut store, &k, &disk, &fp2, OpenOrigin::Direct, 8)
            .unwrap();
        // The mark moved to V2; the diff is still V1→V2.
        assert_eq!(
            diff_source(&r, &store, &k, &disk).unwrap(),
            DiffSource::Ready {
                before: V1.into(),
                after: V2.into(),
                seen_at: 7,
                from_pair: true,
                newer: false
            }
        );
        // Without the pair (another session), the disk is the version seen.
        assert_eq!(
            diff_source(&Reading::new(), &store, &k, &disk).unwrap(),
            DiffSource::Same { seen_at: 8 }
        );
    }

    #[test]
    fn chg_04_no_diff_says_why() {
        let Ws {
            _tmp,
            root,
            mut store,
        } = ws(Limits {
            max_file_bytes: 64,
            budget_bytes: 100,
        });
        let a = copy(&root, 1, "main", &[("spec.md", V1)]);
        let r = Reading::new();
        let k = |name: &str| key(&a, name);
        let id = |name: &str| k(name).identity();
        let fp1 = reading::fingerprint(V1.as_bytes());
        let reason = |store: &SeenStore, name: &str, disk: &Disk| match diff_source(
            &r,
            store,
            &k(name),
            disk,
        )
        .unwrap()
        {
            DiffSource::Unavailable { reason, .. } => reason,
            other => panic!("{name}: {other:?}"),
        };
        let v2 = Disk::Bytes(V2.into());
        assert_eq!(reason(&store, "new.md", &v2), NoDiff::Unseen);
        // Never opened: the first scan keeps only the fingerprint.
        store
            .mark_first_seen(&[(&id("first.md"), &fp1)], 1)
            .unwrap();
        assert_eq!(reason(&store, "first.md", &v2), NoDiff::Unshown);
        // "Marcar tudo como visto" writes no text either.
        let fixed = SeenEntry {
            hash: fp1.clone(),
            seen_at: 1,
            base: None,
            missing: None,
        };
        store.apply(&[(id("all.md"), Some(fixed))]).unwrap();
        assert_eq!(reason(&store, "all.md", &v2), NoDiff::Unshown);
        // Over the limit, not text, dropped from the budget.
        let big = "x".repeat(65);
        store.mark(&id("big.md"), "h", Some(&big), 2).unwrap();
        assert_eq!(reason(&store, "big.md", &v2), NoDiff::TooLarge);
        store.mark(&id("bin.md"), "h", None, 2).unwrap();
        assert_eq!(reason(&store, "bin.md", &v2), NoDiff::NotText);
        let text = "y".repeat(60);
        store.mark(&id("old.md"), "h", Some(&text), 3).unwrap();
        store.mark(&id("newer.md"), "h", Some(&text), 4).unwrap();
        assert_eq!(reason(&store, "old.md", &v2), NoDiff::Evicted);
        // The disk side.
        assert_eq!(
            reason(&store, "newer.md", &Disk::Failed),
            NoDiff::Unreadable
        );
        assert_eq!(reason(&store, "newer.md", &Disk::Gone), NoDiff::Gone);
        assert_eq!(
            reason(&store, "newer.md", &Disk::Bytes(vec![0xff, 0xfe])),
            NoDiff::CurrentNotText
        );
        // The tracker carries the same reason for the badges.
        let a = rewrite(&a, "first.md", V2);
        let got = ChangeTracker::new().copy(&store, &a).unwrap();
        assert_eq!(got.names(), ["first.md"]);
        assert_eq!(got.files[0].missing, Some(NoBase::Unshown));
    }
}
