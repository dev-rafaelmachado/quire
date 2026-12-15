//! What the reader has seen (A3b): the rules that move the "seen" mark of `seen.sqlite`.
//!
//! "Seen" is the version **on disk** of a spec's Markdown file once it was shown in the visible,
//! active file of a copy. The caller (the shell) decides when a file was shown; here the mark
//! advances only to the bytes on disk whose fingerprint equals the one shown, so an unsaved
//! buffer or a version hidden by a conflict is never kept (SEEN-03).
//!
//! The [`Reading`] holds what lives only in memory for the session: the pair V1→V2 captured
//! when a changed file is shown (SEEN-01, SEEN-02; from the queue, and since A3c from the
//! sidebar or a tab too, so "Ver o que mudou" outlives the mark that moved), and the undo of
//! the last "Marcar como não visto" / "Marcar tudo como visto" (SEEN-07). "Esquecer o que vi"
//! clears both (USR-06).
//!
//! The key of a mark is the identity of R3: the copy (worktree root, which belongs to one
//! project), the spec folder inside it and the file. One copy never marks another.

use std::collections::HashMap;
use std::path::Path;

use crate::fingerprint::Fingerprint;

use super::UserStateError;
use super::seen::{NoBase, SeenEntry, SeenStore};

/// Only the spec's Markdown files are "seen"; `gates.jsonl`, `lessons.jsonl` and every other
/// file keep neither a fingerprint nor a text (SEEN-06, E2).
pub fn eligible(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.contains(['/', '\\']) && (lower.ends_with(".md") || lower.ends_with(".markdown"))
}

/// Fingerprint of a version: `<len>-<xxh3-128>` of the raw bytes, the same token the editor
/// uses as the base of a save.
pub fn fingerprint(bytes: &[u8]) -> String {
    Fingerprint::of_bytes(bytes).token()
}

/// Identity of a file of a copy of a spec (R3). Stable across rebuilds of the index: it is
/// made of paths, not of ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeenKey {
    /// Root of the worktree (the copy); it belongs to exactly one project.
    pub copy: String,
    /// Folder of the spec inside the copy, with `/` separators.
    pub spec: String,
    pub file: String,
}

impl SeenKey {
    pub fn new(repo_root: &Path, spec_dir: &Path, file: &str) -> Self {
        let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let spec = spec_dir
            .strip_prefix(repo_root)
            .map_or_else(|_| slashes(spec_dir), slashes);
        Self {
            copy: slashes(repo_root).trim_end_matches('/').to_owned(),
            spec: spec.trim_matches('/').to_owned(),
            file: file.to_owned(),
        }
    }

    /// The key in `seen.sqlite`: `<copy>::<spec>/<file>`.
    pub fn identity(&self) -> String {
        format!("{}::{}/{}", self.copy, self.spec, self.file)
    }

    fn same_spec(&self, other: &Self) -> bool {
        self.copy == other.copy && self.spec == other.spec
    }
}

/// How the file was opened: from the queue ("Precisa de mim") or any other way. Both keep the
/// pair V1→V2 of a changed file before the mark moves: SEEN-01 asks it of the queue, and A3c
/// shows "alterada" in the sidebar and on the tab too, whose "Ver o que mudou" must survive
/// the mark that moves once the file is read (CHG-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum OpenOrigin {
    Queue,
    #[default]
    Direct,
}

/// The file as read from disk just now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disk {
    Bytes(Vec<u8>),
    /// Not there any more.
    Gone,
    /// Could not be read (permission, a link that now leads out of the worktree, I/O).
    Failed,
}

/// State of a file against its mark, for the badges of A3c.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum SeenState {
    /// The version on disk is the one seen.
    Seen,
    /// Changed since it was seen; `base` says whether the text seen is kept for a diff
    /// ("diff indisponível" when not: over the limit, out of the budget or never shown).
    Changed { base: bool },
    /// No mark: never seen, or marked as not seen.
    Unseen,
    /// The file could not be read: the last fingerprint stays and nothing is claimed (SEEN-04).
    Unavailable,
    /// The file is gone.
    Gone,
}

/// The state of a file given its mark and what is on disk.
pub fn state_of(entry: Option<&SeenEntry>, disk: &Disk) -> SeenState {
    match (disk, entry) {
        (Disk::Failed, _) => SeenState::Unavailable,
        (Disk::Gone, _) => SeenState::Gone,
        (Disk::Bytes(_), None) => SeenState::Unseen,
        (Disk::Bytes(b), Some(e)) if fingerprint(b) == e.hash => SeenState::Seen,
        (Disk::Bytes(_), Some(e)) => SeenState::Changed {
            base: e.base.is_some(),
        },
    }
}

/// V1→V2 of one file, captured when it was opened from the queue (SEEN-01). Lives only in
/// memory: the store keeps at most one version per file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    /// Fingerprint of V1, the version seen before.
    pub base_hash: String,
    /// Text of V1; `None` when only its fingerprint was kept ("diff indisponível").
    pub base: Option<String>,
    /// Why `base` is `None` (CHG-04).
    pub base_missing: Option<NoBase>,
    pub base_seen_at: i64,
    /// Fingerprint and text of V2, the version shown when the pair was captured.
    pub current_hash: String,
    pub current: String,
    /// Fingerprint of a later version (V3) that reached the disk while the pair was open; the
    /// pair is kept and the interface says "nova versão" (SEEN-02).
    pub newer: Option<String>,
}

/// What the interface needs of a pair, without its texts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PairInfo {
    pub base_hash: String,
    pub current_hash: String,
    /// The text of V1 is kept (a diff is possible).
    pub base: bool,
    /// A later version reached the disk while the pair was open (SEEN-02).
    pub newer: bool,
}

impl Pair {
    pub fn info(&self) -> PairInfo {
        PairInfo {
            base_hash: self.base_hash.clone(),
            current_hash: self.current_hash.clone(),
            base: self.base.is_some(),
            newer: self.newer.is_some(),
        }
    }
}

/// What happened when a shown file was reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Shown {
    /// The mark moved to the version shown. `base` says whether its text was kept: a file
    /// over the limit, or not UTF-8, keeps only the fingerprint (SEEN-05).
    Marked {
        base: bool,
    },
    /// The mark already pointed at this version and its text.
    AlreadySeen,
    /// The disk no longer holds the version shown (a newer one arrived, or what was shown was
    /// not the disk's): nothing was written (SEEN-03).
    Stale,
    /// Reading failed: the last fingerprint stays and the state is "indisponível" (SEEN-04).
    Unavailable,
    Gone,
    /// Not a Markdown file of the spec: never marked (SEEN-06).
    NotEligible,
}

/// The two bulk actions, for the undo message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum BulkAction {
    /// "Marcar como não visto", one copy of one spec.
    Unseen,
    /// "Marcar tudo como visto", every spec of a project in one copy.
    AllSeen,
}

/// The outcome of a bulk action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Bulk {
    pub action: BulkAction,
    /// Hands the action back to `undo`; only the last action can be undone.
    pub token: u32,
    /// Files whose mark changed.
    pub changed: u32,
    /// Files that could not be read and kept their last mark (SEEN-04).
    pub unavailable: u32,
}

struct Undo {
    token: u32,
    previous: Vec<(String, Option<SeenEntry>)>,
}

/// Pairs held while a spec copy is being read. One spec copy at a time; a pair is about two
/// texts of at most the per-file limit, so the memory stays bounded.
#[derive(Default)]
pub struct Reading {
    pairs: HashMap<SeenKey, Pair>,
    undo: Option<Undo>,
    next_token: u32,
}

impl Reading {
    pub fn new() -> Self {
        Self::default()
    }

    /// "Esquecer o que vi": no pair and no undo survives (USR-06).
    pub fn clear(&mut self) {
        self.pairs.clear();
        self.undo = None;
    }

    /// The pair of `key`, while its spec copy is the one being read.
    pub fn pair(&self, key: &SeenKey) -> Option<&Pair> {
        self.pairs.get(key)
    }

    /// The file `key` finished being shown with the version whose fingerprint is `shown`;
    /// `disk` is what is on disk now. Moves the mark to that version (text kept within the
    /// limits) and, over a changed file, first captures the pair V1→V2 (SEEN-01, whatever
    /// the `origin`: see [`OpenOrigin`]). A pair already open is never replaced (SEEN-02).
    pub fn shown(
        &mut self,
        store: &mut SeenStore,
        key: &SeenKey,
        disk: &Disk,
        shown: &str,
        // Kept for the callers (the queue of T12 says where it came from); it no longer decides.
        _origin: OpenOrigin,
        now: i64,
    ) -> Result<Shown, UserStateError> {
        // Pairs belong to the reading of one spec copy.
        self.pairs.retain(|k, _| k.same_spec(key));
        if !eligible(&key.file) {
            return Ok(Shown::NotEligible);
        }
        let bytes = match disk {
            Disk::Failed => return Ok(Shown::Unavailable),
            Disk::Gone => return Ok(Shown::Gone),
            Disk::Bytes(b) => b,
        };
        let hash = fingerprint(bytes);
        if let Some(pair) = self.pairs.get_mut(key)
            && hash != pair.current_hash
            && pair.newer.is_none()
        {
            pair.newer = Some(hash.clone());
        }
        if hash != shown {
            return Ok(Shown::Stale);
        }
        let identity = key.identity();
        let text = std::str::from_utf8(bytes).ok();
        let before = store.get(&identity)?;
        if !self.pairs.contains_key(key)
            && let Some(v1) = before.as_ref().filter(|e| e.hash != hash)
            && let Some(current) = text
        {
            self.pairs.insert(
                key.clone(),
                Pair {
                    base_hash: v1.hash.clone(),
                    base: v1.base.clone(),
                    base_missing: v1.missing,
                    base_seen_at: v1.seen_at,
                    current_hash: hash.clone(),
                    current: current.to_owned(),
                    newer: None,
                },
            );
        }
        let fits = text.filter(|t| t.len() as u64 <= store.limits().max_file_bytes);
        if let Some(e) = &before
            && e.hash == hash
            && (e.base.is_some() || fits.is_none())
        {
            return Ok(Shown::AlreadySeen);
        }
        let mark = store.mark(&identity, &hash, text, now)?;
        Ok(Shown::Marked {
            base: mark.base_kept,
        })
    }

    /// "Marcar como não visto": removes the marks of the files of one spec copy, with undo.
    pub fn unmark(
        &mut self,
        store: &mut SeenStore,
        keys: &[SeenKey],
    ) -> Result<Bulk, UserStateError> {
        let ids: Vec<String> = keys
            .iter()
            .filter(|k| eligible(&k.file))
            .map(SeenKey::identity)
            .collect();
        let before = store.entries(&ids)?;
        let changes: Vec<(String, Option<SeenEntry>)> = ids
            .iter()
            .zip(&before)
            .filter(|(_, e)| e.is_some())
            .map(|(id, _)| (id.clone(), None))
            .collect();
        self.commit(store, BulkAction::Unseen, &ids, before, changes, 0)
    }

    /// "Marcar tudo como visto": fixes each readable file at its version on disk. A version
    /// that was not shown keeps only its fingerprint (no text that was never shown); a file
    /// already marked at that version keeps its mark and text. A file that cannot be read
    /// keeps its last mark (SEEN-04).
    pub fn mark_all(
        &mut self,
        store: &mut SeenStore,
        files: &[(SeenKey, Disk)],
        now: i64,
    ) -> Result<Bulk, UserStateError> {
        let files: Vec<&(SeenKey, Disk)> =
            files.iter().filter(|(k, _)| eligible(&k.file)).collect();
        let ids: Vec<String> = files.iter().map(|(k, _)| k.identity()).collect();
        let before = store.entries(&ids)?;
        let mut changes = vec![];
        let mut unavailable = 0;
        for ((id, (_, disk)), entry) in ids.iter().zip(&files).zip(&before) {
            match disk {
                Disk::Failed => unavailable += 1,
                Disk::Gone => {}
                Disk::Bytes(b) => {
                    let hash = fingerprint(b);
                    if entry.as_ref().is_none_or(|e| e.hash != hash) {
                        let mark = SeenEntry {
                            hash,
                            seen_at: now,
                            base: None,
                            missing: Some(NoBase::Unshown),
                        };
                        changes.push((id.clone(), Some(mark)));
                    }
                }
            }
        }
        self.commit(
            store,
            BulkAction::AllSeen,
            &ids,
            before,
            changes,
            unavailable,
        )
    }

    fn commit(
        &mut self,
        store: &mut SeenStore,
        action: BulkAction,
        ids: &[String],
        before: Vec<Option<SeenEntry>>,
        changes: Vec<(String, Option<SeenEntry>)>,
        unavailable: u32,
    ) -> Result<Bulk, UserStateError> {
        store.apply(&changes)?;
        self.next_token = self.next_token.wrapping_add(1);
        let token = self.next_token;
        let previous = ids
            .iter()
            .cloned()
            .zip(before)
            .filter(|(id, _)| changes.iter().any(|(c, _)| c == id))
            .collect();
        self.undo = Some(Undo { token, previous });
        Ok(Bulk {
            action,
            token,
            changed: u32::try_from(changes.len()).unwrap_or(u32::MAX),
            unavailable,
        })
    }

    /// Puts back the marks the action `token` changed, texts included. `false` when that
    /// action is no longer the last one (or was forgotten). A failure keeps the undo.
    pub fn undo(&mut self, store: &mut SeenStore, token: u32) -> Result<bool, UserStateError> {
        let Some(undo) = self.undo.as_ref().filter(|u| u.token == token) else {
            return Ok(false);
        };
        store.apply(&undo.previous)?;
        self.undo = None;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userstate::seen::Limits;
    use crate::userstate::{Failure, ensure_dir};
    use std::path::PathBuf;

    const V1: &str = "# Spec\n\nVersão um.\n";
    const V2: &str = "# Spec\n\nVersão dois, gravada pelo agente.\n";
    const V3: &str = "# Spec\n\nVersão três.\n";

    fn store(limits: Limits) -> (tempfile::TempDir, SeenStore) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("user-state");
        let dir = ensure_dir(&dir).unwrap();
        let (s, _) = SeenStore::open(&dir, limits).unwrap();
        (tmp, s)
    }

    fn key(copy: &str, file: &str) -> SeenKey {
        let root = PathBuf::from(format!("/sintetico/{copy}"));
        SeenKey::new(&root, &root.join(".specs/features/demo"), file)
    }

    fn disk(text: &str) -> Disk {
        Disk::Bytes(text.as_bytes().to_vec())
    }

    fn fp(text: &str) -> String {
        fingerprint(text.as_bytes())
    }

    /// Shows `text` (read from disk as `text`) and returns the outcome.
    fn show(
        r: &mut Reading,
        s: &mut SeenStore,
        k: &SeenKey,
        text: &str,
        origin: OpenOrigin,
        now: i64,
    ) -> Shown {
        r.shown(s, k, &disk(text), &fp(text), origin, now).unwrap()
    }

    #[test]
    fn the_identity_is_copy_spec_and_file() {
        let k = SeenKey::new(
            Path::new("/r/acme-wt"),
            Path::new("/r/acme-wt/.specs/features/x"),
            "spec.md",
        );
        assert_eq!(k.identity(), "/r/acme-wt::.specs/features/x/spec.md");
        assert_ne!(
            key("a", "spec.md").identity(),
            key("b", "spec.md").identity()
        );
    }

    #[test]
    fn seen_01_opening_from_the_queue_captures_v1_v2_before_the_mark_moves() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        assert_eq!(
            show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1),
            Shown::Marked { base: true }
        );
        assert!(r.pair(&k).is_none(), "nothing changed yet");
        // The agent writes V2; the reader opens the spec from the queue.
        assert_eq!(
            show(&mut r, &mut s, &k, V2, OpenOrigin::Queue, 2),
            Shown::Marked { base: true }
        );
        let pair = r.pair(&k).unwrap();
        assert_eq!(
            (
                pair.base.as_deref(),
                pair.base_hash.as_str(),
                pair.current.as_str()
            ),
            (Some(V1), fp(V1).as_str(), V2)
        );
        assert_eq!(pair.base_seen_at, 1);
        // The store keeps one version only: the last seen, now V2. V1 is only in the pair.
        let entry = s.get(&k.identity()).unwrap().unwrap();
        assert_eq!((entry.hash, entry.base.as_deref()), (fp(V2), Some(V2)));
    }

    #[test]
    fn chg_02_opening_from_the_sidebar_also_keeps_the_pair_before_the_mark_moves() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &k, V2, OpenOrigin::Direct, 2);
        let pair = r.pair(&k).unwrap();
        assert_eq!(
            (pair.base.as_deref(), pair.current.as_str()),
            (Some(V1), V2)
        );
        assert_eq!(s.get(&k.identity()).unwrap().unwrap().hash, fp(V2));
        // A file never seen has no V1: no pair, from anywhere.
        for (file, origin) in [
            ("design.md", OpenOrigin::Queue),
            ("tasks.md", OpenOrigin::Direct),
        ] {
            let other = key("main", file);
            show(&mut r, &mut s, &other, V1, origin, 3);
            assert!(r.pair(&other).is_none(), "{file}");
        }
        // A V1 kept only by its fingerprint gives a pair that says why there is no diff.
        let first = key("main", "summary.md");
        s.mark_first_seen(&[(&first.identity(), &fp(V1))], 4)
            .unwrap();
        show(&mut r, &mut s, &first, V2, OpenOrigin::Direct, 5);
        let pair = r.pair(&first).unwrap();
        assert_eq!(
            (pair.base.as_deref(), pair.base_missing),
            (None, Some(NoBase::Unshown))
        );
    }

    #[test]
    fn seen_01_the_pair_lives_only_while_its_spec_copy_is_read() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &k, V2, OpenOrigin::Queue, 2);
        // Another file of the same copy keeps it; another copy drops it.
        show(
            &mut r,
            &mut s,
            &key("main", "tasks.md"),
            V1,
            OpenOrigin::Direct,
            3,
        );
        assert!(r.pair(&k).is_some());
        show(
            &mut r,
            &mut s,
            &key("wt", "spec.md"),
            V1,
            OpenOrigin::Direct,
            4,
        );
        assert!(r.pair(&k).is_none());
    }

    #[test]
    fn seen_02_a_newer_version_during_the_pair_is_flagged_and_does_not_replace_it() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &k, V2, OpenOrigin::Queue, 2);
        // V3 lands on disk while V2 is still on screen: the shown V2 is stale.
        assert_eq!(
            r.shown(&mut s, &k, &disk(V3), &fp(V2), OpenOrigin::Queue, 3)
                .unwrap(),
            Shown::Stale
        );
        let pair = r.pair(&k).unwrap();
        assert_eq!(
            (pair.base.as_deref(), pair.current.as_str()),
            (Some(V1), V2)
        );
        assert_eq!(pair.newer.as_deref(), Some(fp(V3).as_str()));
        assert!(pair.info().newer);
        // V3 is then shown (and seen); the pair is still V1→V2.
        assert_eq!(
            show(&mut r, &mut s, &k, V3, OpenOrigin::Queue, 4),
            Shown::Marked { base: true }
        );
        let pair = r.pair(&k).unwrap();
        assert_eq!(
            (pair.base.as_deref(), pair.current.as_str()),
            (Some(V1), V2)
        );
        assert_eq!(s.get(&k.identity()).unwrap().unwrap().hash, fp(V3));
    }

    #[test]
    fn seen_03_the_mark_moves_only_to_the_version_on_disk_that_was_shown() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        // An unsaved buffer (or the other side of a conflict) is not on disk: nothing moves.
        let buffer = "# Spec\n\nRascunho não salvo.\n";
        assert_eq!(
            r.shown(&mut s, &k, &disk(V1), &fp(buffer), OpenOrigin::Direct, 2)
                .unwrap(),
            Shown::Stale
        );
        // A version hidden by a conflict: V2 is on disk, the screen still shows V1.
        assert_eq!(
            r.shown(&mut s, &k, &disk(V2), &fp(V1), OpenOrigin::Direct, 3)
                .unwrap(),
            Shown::Stale
        );
        let entry = s.get(&k.identity()).unwrap().unwrap();
        assert_eq!(
            (entry.hash, entry.seen_at, entry.base.as_deref()),
            (fp(V1), 1, Some(V1))
        );
        // Showing the same version again writes nothing.
        assert_eq!(
            show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 4),
            Shown::AlreadySeen
        );
        assert_eq!(s.get(&k.identity()).unwrap().unwrap().seen_at, 1);
    }

    #[test]
    fn seen_03_a_fingerprint_only_mark_gets_its_text_once_shown() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        s.mark_first_seen(&[(&k.identity(), &fp(V1))], 1).unwrap();
        assert_eq!(
            show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 2),
            Shown::Marked { base: true }
        );
        assert_eq!(
            s.get(&k.identity()).unwrap().unwrap().base.as_deref(),
            Some(V1)
        );
    }

    #[test]
    fn seen_04_a_failed_read_keeps_the_last_fingerprint_and_is_unavailable() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        assert_eq!(
            r.shown(&mut s, &k, &Disk::Failed, &fp(V2), OpenOrigin::Direct, 2)
                .unwrap(),
            Shown::Unavailable
        );
        let entry = s.get(&k.identity()).unwrap();
        assert_eq!(entry.as_ref().map(|e| e.hash.clone()), Some(fp(V1)));
        assert_eq!(
            state_of(entry.as_ref(), &Disk::Failed),
            SeenState::Unavailable
        );
        assert_eq!(state_of(entry.as_ref(), &disk(V1)), SeenState::Seen);
        assert_eq!(
            state_of(entry.as_ref(), &disk(V2)),
            SeenState::Changed { base: true }
        );
        assert_eq!(state_of(None, &disk(V2)), SeenState::Unseen);
        assert_eq!(state_of(entry.as_ref(), &Disk::Gone), SeenState::Gone);
        // "Marcar tudo como visto" leaves it too, and counts it.
        let bulk = r.mark_all(&mut s, &[(k.clone(), Disk::Failed)], 3).unwrap();
        assert_eq!((bulk.changed, bulk.unavailable), (0, 1));
        assert_eq!(s.get(&k.identity()).unwrap().unwrap().hash, fp(V1));
    }

    #[test]
    fn seen_05_a_file_over_the_limit_keeps_only_its_fingerprint() {
        let limits = Limits {
            max_file_bytes: 32,
            budget_bytes: 1024,
        };
        let (_t, mut s) = store(limits);
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        let big = format!("# Spec\n\n{}\n", "x".repeat(64));
        assert_eq!(
            show(&mut r, &mut s, &k, &big, OpenOrigin::Direct, 1),
            Shown::Marked { base: false }
        );
        let entry = s.get(&k.identity()).unwrap().unwrap();
        assert_eq!((entry.hash, entry.base), (fp(&big), None));
        // Shown again: still nothing to add, so nothing written.
        assert_eq!(
            show(&mut r, &mut s, &k, &big, OpenOrigin::Direct, 2),
            Shown::AlreadySeen
        );
        // Changed later: the state says there is no base for a diff.
        assert_eq!(
            state_of(s.get(&k.identity()).unwrap().as_ref(), &disk(V1)),
            SeenState::Changed { base: false }
        );
        // Not UTF-8: the same.
        let bin = key("main", "notes.md");
        let bytes = Disk::Bytes(vec![0xff, 0xfe, 0x00]);
        assert_eq!(
            r.shown(
                &mut s,
                &bin,
                &bytes,
                &fingerprint(&[0xff, 0xfe, 0x00]),
                OpenOrigin::Direct,
                3
            )
            .unwrap(),
            Shown::Marked { base: false }
        );
    }

    #[test]
    fn seen_06_only_the_specs_markdown_is_seen() {
        for name in ["spec.md", "design.md", "README.MD", "notas.markdown"] {
            assert!(eligible(name), "{name}");
        }
        for name in [
            "gates.jsonl",
            "lessons.jsonl",
            "config.json",
            "diagram.png",
            "notes.txt",
            "a/b.md",
        ] {
            assert!(!eligible(name), "{name}");
        }
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let line = "{\"gate\":\"g1\",\"status\":\"pass\"}\n";
        for name in ["gates.jsonl", "lessons.jsonl"] {
            let k = key("main", name);
            assert_eq!(
                show(&mut r, &mut s, &k, line, OpenOrigin::Queue, 1),
                Shown::NotEligible
            );
            assert_eq!(s.get(&k.identity()).unwrap(), None);
        }
        let bulk = r
            .mark_all(
                &mut s,
                &[
                    (key("main", "gates.jsonl"), disk(line)),
                    (key("main", "spec.md"), disk(V1)),
                ],
                2,
            )
            .unwrap();
        assert_eq!(bulk.changed, 1);
        assert_eq!(s.usage().unwrap().marks, 1);
    }

    #[test]
    fn seen_07_mark_as_not_seen_and_undo_put_back_marks_and_texts() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let spec = key("main", "spec.md");
        let design = key("main", "design.md");
        let tasks = key("main", "tasks.md");
        show(&mut r, &mut s, &spec, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &design, V2, OpenOrigin::Direct, 2);
        let bulk = r
            .unmark(&mut s, &[spec.clone(), design.clone(), tasks.clone()])
            .unwrap();
        assert_eq!((bulk.action, bulk.changed), (BulkAction::Unseen, 2));
        assert_eq!(s.get(&spec.identity()).unwrap(), None);
        assert_eq!(s.get(&design.identity()).unwrap(), None);
        assert!(r.undo(&mut s, bulk.token).unwrap());
        assert_eq!(
            s.get(&spec.identity()).unwrap(),
            Some(SeenEntry {
                hash: fp(V1),
                seen_at: 1,
                base: Some(V1.into()),
                missing: None
            })
        );
        assert_eq!(
            s.get(&design.identity()).unwrap().unwrap().base.as_deref(),
            Some(V2)
        );
        assert_eq!(s.get(&tasks.identity()).unwrap(), None);
        // Once only.
        assert!(!r.undo(&mut s, bulk.token).unwrap());
    }

    #[test]
    fn seen_07_mark_all_as_seen_and_undo() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let spec = key("main", "spec.md");
        let design = key("main", "design.md");
        show(&mut r, &mut s, &spec, V1, OpenOrigin::Direct, 1);
        // spec.md changed to V2 on disk; design.md was never seen.
        let files = [(spec.clone(), disk(V2)), (design.clone(), disk(V3))];
        let bulk = r.mark_all(&mut s, &files, 5).unwrap();
        assert_eq!(
            (bulk.action, bulk.changed, bulk.unavailable),
            (BulkAction::AllSeen, 2, 0)
        );
        // Fixed at the version on disk, with no text that was never shown.
        let entry = s.get(&spec.identity()).unwrap().unwrap();
        assert_eq!((entry.hash, entry.seen_at, entry.base), (fp(V2), 5, None));
        assert_eq!(s.get(&design.identity()).unwrap().unwrap().hash, fp(V3));
        // A file already seen at its version keeps its text.
        let again = r.mark_all(&mut s, &[(spec.clone(), disk(V2))], 6).unwrap();
        assert_eq!(again.changed, 0);
        // Undo of the last action only: the older token is refused.
        assert!(!r.undo(&mut s, bulk.token).unwrap());
        let bulk = r
            .mark_all(&mut s, &[(design.clone(), disk(V1))], 7)
            .unwrap();
        assert!(r.undo(&mut s, bulk.token).unwrap());
        assert_eq!(s.get(&design.identity()).unwrap().unwrap().hash, fp(V3));
    }

    #[test]
    fn seen_07_one_copy_never_marks_another() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let a = key("main", "spec.md");
        let b = key("wt-feature", "spec.md");
        show(&mut r, &mut s, &a, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &b, V2, OpenOrigin::Direct, 2);
        r.unmark(&mut s, std::slice::from_ref(&a)).unwrap();
        assert_eq!(s.get(&a.identity()).unwrap(), None);
        assert_eq!(s.get(&b.identity()).unwrap().unwrap().hash, fp(V2));
        r.mark_all(&mut s, &[(a.clone(), disk(V3))], 3).unwrap();
        assert_eq!(s.get(&b.identity()).unwrap().unwrap().hash, fp(V2));
        // Showing copy A never touches copy B.
        show(&mut r, &mut s, &a, V1, OpenOrigin::Direct, 4);
        assert_eq!(
            s.get(&b.identity()).unwrap().unwrap().base.as_deref(),
            Some(V2)
        );
    }

    #[test]
    fn seen_08_a_failed_write_leaves_the_marks_and_the_reading_goes_on() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        s.fill_disk();
        let big = format!("# Spec\n\n{}\n", "y".repeat(64 * 1024));
        let err = r
            .shown(&mut s, &k, &disk(&big), &fp(&big), OpenOrigin::Queue, 2)
            .unwrap_err();
        assert_eq!(err.failure, Failure::Full);
        assert!(!err.to_string().contains("yyyy"), "no text in the error");
        assert_eq!(s.get(&k.identity()).unwrap().unwrap().hash, fp(V1));
        // A bulk action that fails keeps every mark and leaves no undo behind.
        let many: Vec<(SeenKey, Disk)> = (0..200)
            .map(|i| {
                (
                    key("main", &format!("f{i:03}-{}.md", "n".repeat(120))),
                    disk(V2),
                )
            })
            .collect();
        assert!(r.mark_all(&mut s, &many, 3).is_err());
        assert_eq!(s.usage().unwrap().marks, 1);
        assert!(r.undo.is_none());
        // The reading still answers.
        assert_eq!(
            show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 4),
            Shown::AlreadySeen
        );
    }

    #[test]
    fn clear_drops_pairs_and_undo() {
        let (_t, mut s) = store(Limits::default());
        let mut r = Reading::new();
        let k = key("main", "spec.md");
        show(&mut r, &mut s, &k, V1, OpenOrigin::Direct, 1);
        show(&mut r, &mut s, &k, V2, OpenOrigin::Queue, 2);
        let bulk = r.unmark(&mut s, std::slice::from_ref(&k)).unwrap();
        r.clear();
        assert!(r.pair(&k).is_none());
        assert!(!r.undo(&mut s, bulk.token).unwrap());
    }
}
