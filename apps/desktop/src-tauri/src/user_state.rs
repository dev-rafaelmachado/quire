//! Local, disposable state of the reader (A3a): `navigation.json` and `seen.sqlite` in
//! `<index folder>/user-state/`. Nothing here reaches the network; nothing of a base text is
//! logged or shown (USR-04). A write that fails keeps the last good version and is shown in
//! the status bar as a `user-state://status` event (USR-08).
//!
//! The "seen" mark (A3b) moves here: the interface reports a file it finished showing, with the
//! fingerprint of the version shown, and the mark moves to that version only when the disk still
//! holds it (SEEN-03). The rules live in `quire_core::userstate::reading`.
//!
//! "O que mudou desde o visto" (A3c) reads here too: which copies have a Markdown file whose
//! disk version is not the one seen (`changed_summary`, kept cheap by a `ChangeTracker` that
//! hashes only files whose size or mtime moved), and the two texts of "Ver o que mudou"
//! (`seen_diff`), which never moves a mark nor consumes a base (CHG-02).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use quire_core::error::IndexError;
use quire_core::index::{Index, InstanceInfo};
use quire_core::triage::ChangedInput;
use quire_core::userstate::reading::{self, Pair};
use quire_core::userstate::{
    self, Bulk, ChangeStats, ChangeTracker, CopyChanges, DiffSource, Disk, Failure, Limits,
    Navigation, NavigationPatch, NavigationStore, NoBase, NoDiff, Op, OpenOrigin, PairInfo,
    Reading, SeenKey, SeenState, SeenStore, Shown, UserStateError, changes, navigation, seen,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_specta::Event;

use crate::commands::{CmdError, copy_instances, err, instance, read_known};
use crate::events::StatusError;
use crate::state::AppState;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct UserState {
    dir: PathBuf,
    limits: Limits,
    navigation: Mutex<Option<(NavigationStore, Navigation)>>,
    /// `None` when the store could not be opened; the reason is in `warning`.
    seen: Mutex<Option<SeenStore>>,
    /// Pairs V1→V2 and the undo of the session (memory only). Locked after `seen`.
    reading: Mutex<Reading>,
    /// What each file hashed to at its last size and mtime (A3c, CHG-07). Locked after `seen`.
    changes: Mutex<ChangeTracker>,
    /// Last failure of a write, shown in the status bar until a write succeeds.
    warning: Mutex<Option<StatusError>>,
}

/// The status bar part of the local state (USR-08).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "user-state://status")]
pub struct UserStateStatus {
    /// `code` is `user_state_full`, `user_state_denied` or `user_state_failed`; `message`
    /// names the file (and the spec file of a mark), never its text.
    pub warning: Option<StatusError>,
}

/// What the preferences show (USR-06).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UserStateInfo {
    /// Folder of the files.
    pub dir: String,
    pub files: Vec<UserStateFile>,
    /// Files with a "seen" mark.
    pub marks: u32,
    /// Of those, how many keep the text of the version seen.
    pub bases: u32,
    pub base_bytes: u32,
    pub max_file_bytes: u32,
    pub budget_bytes: u32,
    pub remember_seen: bool,
    pub warning: Option<StatusError>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UserStateFile {
    pub name: String,
    pub bytes: u32,
}

/// Sizes cross the boundary as `u32`: the store stays far below 4 GB.
fn small(bytes: u64) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

fn warning_of(e: &UserStateError) -> StatusError {
    StatusError {
        code: e.code().to_owned(),
        message: e.to_string(),
    }
}

impl UserState {
    /// Opens both files in `dir`, creating what is missing. A file started over is recorded
    /// without content; a folder that cannot be made, or made private, leaves the state off, with
    /// a warning.
    pub fn open(dir: &Path) -> Self {
        Self::open_with(dir, Limits::default())
    }

    pub fn open_with(dir: &Path, limits: Limits) -> Self {
        let state = Self {
            dir: dir.to_path_buf(),
            limits,
            navigation: Mutex::new(None),
            seen: Mutex::new(None),
            reading: Mutex::new(Reading::new()),
            changes: Mutex::new(ChangeTracker::new()),
            warning: Mutex::new(None),
        };
        let dir = match userstate::ensure_dir(dir) {
            Ok(dir) => dir,
            Err(e) => {
                eprintln!("quire: {e}");
                *lock(&state.warning) = Some(warning_of(&e));
                return state;
            }
        };
        let (store, nav, recreated) = NavigationStore::open(&dir);
        if let Some(r) = recreated {
            eprintln!("quire: {r}");
        }
        *lock(&state.navigation) = Some((store, nav));
        match SeenStore::open(&dir, limits) {
            Ok((store, recreated)) => {
                if let Some(r) = recreated {
                    eprintln!("quire: {r}");
                }
                *lock(&state.seen) = Some(store);
            }
            Err(e) => {
                eprintln!("quire: {e}");
                *lock(&state.warning) = Some(warning_of(&e));
            }
        }
        state
    }

    pub fn warning(&self) -> Option<StatusError> {
        lock(&self.warning).clone()
    }

    /// Keeps the outcome of a write for the status bar; whether the warning changed.
    fn note<T>(&self, result: &Result<T, UserStateError>) -> bool {
        let next = result.as_ref().err().map(warning_of);
        if let Some(w) = &next {
            eprintln!("quire: {}", w.message);
        }
        let mut slot = lock(&self.warning);
        let changed = *slot != next;
        *slot = next;
        changed
    }

    fn info(&self, remember_seen: bool) -> UserStateInfo {
        let usage = lock(&self.seen)
            .as_ref()
            .and_then(|s| s.usage().ok())
            .unwrap_or_default();
        let nav_bytes = lock(&self.navigation)
            .as_ref()
            .map_or(0, |(s, _)| s.bytes());
        UserStateInfo {
            dir: self.dir.display().to_string(),
            files: vec![
                UserStateFile {
                    name: navigation::FILE.to_owned(),
                    bytes: small(nav_bytes),
                },
                UserStateFile {
                    name: seen::FILE.to_owned(),
                    bytes: small(usage.file_bytes),
                },
            ],
            marks: u32::try_from(usage.marks).unwrap_or(u32::MAX),
            bases: u32::try_from(usage.bases).unwrap_or(u32::MAX),
            base_bytes: small(usage.base_bytes),
            max_file_bytes: small(self.limits.max_file_bytes),
            budget_bytes: small(self.limits.budget_bytes),
            remember_seen,
            warning: self.warning(),
        }
    }

    fn forget_seen(&self) -> Result<(), UserStateError> {
        let mut slot = lock(&self.seen);
        // The pairs hold texts seen and the undo holds marks: neither outlives a forget.
        lock(&self.reading).clear();
        lock(&self.changes).clear();
        match slot.as_mut() {
            Some(store) => store.forget(),
            // Never opened: the folder is judged again, then opening finishes any forget left
            // halfway. What still does not open is forgotten without being read.
            None => {
                let dir = userstate::ensure_dir(&self.dir)?;
                let (store, done) = match SeenStore::open(&dir, self.limits) {
                    Ok((mut store, _)) => {
                        let done = store.forget();
                        (store, done)
                    }
                    Err(_) => (SeenStore::open_forgotten(&dir, self.limits)?, Ok(())),
                };
                *slot = Some(store);
                done
            }
        }
    }

    /// Runs `f` on the store and the reading, in that lock order.
    fn with_seen<T>(
        &self,
        f: impl FnOnce(&mut SeenStore, &mut Reading) -> Result<T, UserStateError>,
    ) -> Result<T, UserStateError> {
        let mut slot = lock(&self.seen);
        let store = slot.as_mut().ok_or(UserStateError {
            file: seen::FILE,
            failure: Failure::Other,
            identity: None,
            op: Op::Write,
        })?;
        let mut reading = lock(&self.reading);
        f(store, &mut reading)
    }

    pub(crate) fn shown(
        &self,
        key: &SeenKey,
        disk: &Disk,
        fingerprint: &str,
        origin: OpenOrigin,
        now: i64,
    ) -> Result<(Shown, Option<PairInfo>), UserStateError> {
        self.with_seen(|store, reading| {
            let shown = reading.shown(store, key, disk, fingerprint, origin, now)?;
            Ok((shown, reading.pair(key).map(Pair::info)))
        })
    }

    pub(crate) fn states(
        &self,
        files: &[(SeenKey, Disk)],
    ) -> Result<Vec<SeenState>, UserStateError> {
        self.with_seen(|store, _| {
            files
                .iter()
                .map(|(key, disk)| {
                    Ok(reading::state_of(
                        store.get(&key.identity())?.as_ref(),
                        disk,
                    ))
                })
                .collect()
        })
    }

    #[cfg(test)]
    pub(crate) fn pair(&self, key: &SeenKey) -> Option<Pair> {
        lock(&self.reading).pair(key).cloned()
    }

    /// The copies of `infos` with a file changed since seen, and what that cost (CHG-01, CHG-07).
    pub(crate) fn changes(
        &self,
        infos: &[InstanceInfo],
    ) -> Result<(Vec<CopyChanges>, ChangeStats), UserStateError> {
        self.with_seen(|store, _| {
            let mut tracker = lock(&self.changes);
            let copies = tracker.scan(store, infos)?;
            Ok((copies, tracker.take_stats()))
        })
    }

    /// The two sides of "Ver o que mudou" for `key`; reads only (CHG-02).
    pub(crate) fn diff(&self, key: &SeenKey, disk: &Disk) -> Result<DiffSource, UserStateError> {
        self.with_seen(|store, reading| changes::diff_source(reading, store, key, disk))
            .map_err(UserStateError::reading)
    }

    pub(crate) fn unmark(&self, keys: &[SeenKey]) -> Result<Bulk, UserStateError> {
        self.with_seen(|store, reading| reading.unmark(store, keys))
    }

    pub(crate) fn mark_all(
        &self,
        files: &[(SeenKey, Disk)],
        now: i64,
    ) -> Result<Bulk, UserStateError> {
        self.with_seen(|store, reading| reading.mark_all(store, files, now))
    }

    pub(crate) fn undo(&self, token: u32) -> Result<bool, UserStateError> {
        self.with_seen(|store, reading| reading.undo(store, token))
    }

    /// The store was created empty (new or started over) and no scan has pinned anything yet,
    /// in this session or an earlier one (USR-02). `false` when the store cannot be read.
    pub(crate) fn first_scan_pending(&self) -> bool {
        lock(&self.seen)
            .as_ref()
            .is_some_and(|s| s.first_scan_done().is_ok_and(|done| !done))
    }

    /// The first scan (USR-02): fixes each readable file of `files` at its version on disk, by
    /// fingerprint only, since none was shown, and records that it ran, in one transaction.
    /// Runs once per store created empty: a scan that found no file or a failed write leaves
    /// it for the next scan, even after a restart. Marks added.
    pub(crate) fn pin_first_scan(
        &self,
        files: &[(SeenKey, Disk)],
        now: i64,
    ) -> Result<usize, UserStateError> {
        let pins: Vec<(String, String)> = files
            .iter()
            .filter(|(key, _)| reading::eligible(&key.file))
            .filter_map(|(key, disk)| match disk {
                Disk::Bytes(b) => Some((key.identity(), reading::fingerprint(b))),
                Disk::Gone | Disk::Failed => None,
            })
            .collect();
        if pins.is_empty() {
            return Ok(0);
        }
        let pins: Vec<(&str, &str)> = pins.iter().map(|(i, h)| (i.as_str(), h.as_str())).collect();
        self.with_seen(|store, _| store.first_scan(&pins, now))
            .map(Option::unwrap_or_default)
    }

    fn forget_navigation(&self) -> Result<(), UserStateError> {
        let mut slot = lock(&self.navigation);
        match slot.as_mut() {
            Some((store, nav)) => {
                store.forget()?;
                *nav = Navigation::default();
                Ok(())
            }
            None => {
                let dir = userstate::ensure_dir(&self.dir)?;
                let (store, _, _) = NavigationStore::open(&dir);
                store.forget()?;
                *slot = Some((store, Navigation::default()));
                Ok(())
            }
        }
    }

    #[cfg(test)]
    fn save_navigation(&self, next: Navigation) -> Result<(), UserStateError> {
        self.change_navigation(|nav| {
            *nav = next;
            true
        })
    }

    /// The navigation kept between sessions (empty when its folder could not be made).
    pub(crate) fn navigation(&self) -> Navigation {
        lock(&self.navigation)
            .as_ref()
            .map(|(_, n)| n.clone())
            .unwrap_or_default()
    }

    /// Applies `change` to the navigation and writes it when `change` says it moved. On a
    /// failed write the navigation in memory stays as it was on disk. A failure after the new
    /// file was swapped in (`Saved::AfterSwap`) is not a failed write: the file holds `next`, so
    /// the memory follows it and the step that failed is only logged (no content).
    pub(crate) fn change_navigation(
        &self,
        change: impl FnOnce(&mut Navigation) -> bool,
    ) -> Result<(), UserStateError> {
        let mut slot = lock(&self.navigation);
        if slot.is_none() {
            let dir = userstate::ensure_dir(&self.dir)?;
            let (store, nav, _) = NavigationStore::open(&dir);
            *slot = Some((store, nav));
        }
        let Some((store, nav)) = slot.as_mut() else {
            return Ok(());
        };
        let mut next = nav.clone();
        if !change(&mut next) {
            return Ok(());
        }
        if let userstate::Saved::AfterSwap(e) = store.save(&next)? {
            eprintln!("quire: {e} (after the new file was in place)");
        }
        *nav = next;
        Ok(())
    }
}

fn remember_seen(state: &AppState) -> bool {
    state
        .config
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .remember_seen
}

/// Records the outcome of a write and tells the status bar when its warning changed.
pub(crate) fn report<R: Runtime, T>(
    app: &AppHandle<R>,
    state: &AppState,
    result: Result<T, UserStateError>,
) -> Result<T, CmdError> {
    if state.user_state.note(&result) {
        let _ = UserStateStatus {
            warning: state.user_state.warning(),
        }
        .emit(app);
    }
    result.map_err(|e| err(e.code(), &e))
}

/// Milliseconds since the Unix epoch, the time of a mark.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// A file of an instance as it is on disk now, through the scope check of C4a. A name the index
/// no longer lists is gone; any other failure leaves the file "indisponível" (SEEN-04).
fn disk_of(info: &InstanceInfo, name: &str) -> Disk {
    match read_known(info, name) {
        Ok(Some(bytes)) => Disk::Bytes(bytes),
        Ok(None) => Disk::Gone,
        Err(e) if e.code == "not_found" => Disk::Gone,
        Err(_) => Disk::Failed,
    }
}

fn key_of(info: &InstanceInfo, name: &str) -> SeenKey {
    SeenKey::new(&info.repo_root, &info.path, name)
}

/// The spec's Markdown files of an instance, read now (SEEN-06: JSONL and the rest are out).
fn eligible_files(info: &InstanceInfo) -> Vec<(SeenKey, Disk)> {
    info.files
        .iter()
        .filter(|(name, _, _)| reading::eligible(name))
        .map(|(name, _, _)| (key_of(info, name), disk_of(info, name)))
        .collect()
}

/// What happened when the interface reported a file shown.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SeenOutcome {
    /// `None` when "lembrar o que vi" is off: nothing was read or written.
    pub shown: Option<Shown>,
    /// The pair V1→V2 of this file while its spec copy is read (SEEN-01, SEEN-02).
    pub pair: Option<PairInfo>,
}

/// The "seen" state of one Markdown file of a spec copy (for the badges of A3c).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileSeen {
    pub name: String,
    pub state: SeenState,
}

/// A copy of a spec with Markdown files whose disk version is not the one seen (CHG-01).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyChanged {
    pub instance_id: u32,
    pub spec_id: u32,
    pub files: Vec<FileChanged>,
    /// Latest modification of those files (ms since the Unix epoch): "alterada há…".
    pub changed_at: Option<f64>,
    /// Oldest of their marks: "visto em…".
    pub seen_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FileChanged {
    pub name: String,
    pub seen_at: f64,
    pub changed_at: Option<f64>,
    /// Why "Ver o que mudou" will have no diff (the text seen was not kept); `None` when it will.
    pub missing: Option<NoBase>,
}

/// What "Ver o que mudou" shows for one file (CHG-02..CHG-05). Times in ms since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SeenDiff {
    /// The text seen (`before`) and the text now (`after`).
    Ready {
        before: String,
        after: String,
        seen_at: f64,
        /// The mark already moved to `after` while this spec copy is read (the pair V1→V2).
        from_pair: bool,
        /// A later version reached the disk after `after` ("nova versão").
        newer: bool,
    },
    /// The disk holds the version seen: "nada mudou".
    Same { seen_at: f64 },
    /// "Mudou, diff indisponível", and why (CHG-04).
    Unavailable {
        reason: NoDiff,
        seen_at: Option<f64>,
    },
    /// "Lembrar o que vi" is off: nothing is compared.
    Off,
}

#[allow(clippy::cast_precision_loss)]
fn ms(t: i64) -> f64 {
    t as f64
}

fn u(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

impl From<DiffSource> for SeenDiff {
    fn from(d: DiffSource) -> Self {
        match d {
            DiffSource::Ready {
                before,
                after,
                seen_at,
                from_pair,
                newer,
            } => Self::Ready {
                before,
                after,
                seen_at: ms(seen_at),
                from_pair,
                newer,
            },
            DiffSource::Same { seen_at } => Self::Same {
                seen_at: ms(seen_at),
            },
            DiffSource::Unavailable { reason, seen_at } => Self::Unavailable {
                reason,
                seen_at: seen_at.map(ms),
            },
        }
    }
}

fn copy_changed(c: &CopyChanges, spec_id: i64) -> CopyChanged {
    CopyChanged {
        instance_id: u(c.instance_id),
        spec_id: u(spec_id),
        files: c
            .files
            .iter()
            .map(|f| FileChanged {
                name: f.name.clone(),
                seen_at: ms(f.seen_at),
                changed_at: f.changed_at.map(ms),
                missing: f.missing,
            })
            .collect(),
        changed_at: c.changed_at().map(ms),
        seen_at: c.seen_at().map(ms),
    }
}

/// The file `name` of the instance finished being shown with the version `fingerprint` (the
/// shell checks it was the visible, active file of a focused window, with no unsaved buffer,
/// conflict or dialog over it). The mark moves to that version only when the disk still holds
/// it (SEEN-03). A changed file keeps the pair V1→V2 before the mark moves (SEEN-01), whatever
/// `origin` says, so "Ver o que mudou" still has both texts after the mark moved (A3c).
#[tauri::command]
#[specta::specta]
pub async fn mark_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
    fingerprint: String,
    origin: OpenOrigin,
) -> Result<SeenOutcome, CmdError> {
    if !remember_seen(&state) {
        return Ok(SeenOutcome {
            shown: None,
            pair: None,
        });
    }
    let info = instance(&state, instance_id)?;
    let key = key_of(&info, &name);
    // A file that is never marked is not even read (SEEN-06).
    let disk = if reading::eligible(&name) {
        disk_of(&info, &name)
    } else {
        Disk::Gone
    };
    let result = state
        .user_state
        .shown(&key, &disk, &fingerprint, origin, now());
    let (shown, pair) = match result {
        // Nothing was written: the status bar keeps whatever it shows.
        Ok((shown, pair)) if !matches!(shown, Shown::Marked { .. }) => (shown, pair),
        other => {
            let out = report(&app, &state, other)?;
            crate::triage_view::refresh(&app);
            out
        }
    };
    Ok(SeenOutcome {
        shown: Some(shown),
        pair,
    })
}

/// The "seen" state of each Markdown file of the instance. Empty when "lembrar o que vi" is off.
#[tauri::command]
#[specta::specta]
pub async fn seen_states(
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<Vec<FileSeen>, CmdError> {
    if !remember_seen(&state) {
        return Ok(vec![]);
    }
    let info = instance(&state, instance_id)?;
    let files = eligible_files(&info);
    let states = state
        .user_state
        .states(&files)
        .map_err(|e| err(e.code(), &e))?;
    Ok(files
        .into_iter()
        .zip(states)
        .map(|((key, _), state)| FileSeen {
            name: key.file,
            state,
        })
        .collect())
}

/// After a scan that got through: the first one over a store created empty counts every
/// Markdown file of every copy as seen, fingerprint only, no text (USR-02). Files found by later
/// scans stay unseen. Nothing while "lembrar o que vi" is off; a busy index waits for the next.
pub(crate) fn after_scan<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    if !remember_seen(&state) || !state.user_state.first_scan_pending() {
        return;
    }
    let Ok(infos) = instance_infos(&lock(&state.index)) else {
        return;
    };
    let files: Vec<(SeenKey, Disk)> = infos.iter().flat_map(eligible_files).collect();
    // Nothing written leaves the status bar as it is.
    match state.user_state.pin_first_scan(&files, now()) {
        Ok(0) => {}
        other => {
            let _ = report(app, &state, other);
        }
    }
}

/// Every indexed copy, as the change tracker reads it.
pub(crate) fn instance_infos(index: &Index) -> Result<Vec<InstanceInfo>, IndexError> {
    let ids: Vec<i64> = index
        .list()?
        .iter()
        .flat_map(|p| &p.specs)
        .flat_map(|s| &s.instances)
        .map(|i| i.id)
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(info) = index.instance_info(id)? {
            out.push(info);
        }
    }
    Ok(out)
}

/// What changed since seen in each copy of `infos`, by copy folder, for the triage's "alterada"
/// reason (A3c feeding A2a). A copy with nothing changed gets an empty input, so the triage knows
/// it is not "alterada". `None` (the signal stays unknown) when "lembrar o que vi" is off or the
/// local state cannot be read.
pub(crate) fn changed_inputs(
    state: &AppState,
    infos: &[InstanceInfo],
) -> Option<HashMap<PathBuf, ChangedInput>> {
    if !remember_seen(state) {
        return None;
    }
    let (copies, _stats) = state.user_state.changes(infos).ok()?;
    let by_id: HashMap<i64, ChangedInput> = copies
        .iter()
        .map(|c| (c.instance_id, ChangedInput { files: c.names() }))
        .collect();
    Some(
        infos
            .iter()
            .map(|i| {
                (
                    i.path.clone(),
                    by_id.get(&i.id).cloned().unwrap_or_default(),
                )
            })
            .collect(),
    )
}

/// The copies with a Markdown file changed since it was seen (CHG-01): what the sidebar, the tabs
/// and the queue mark "alterada". Files are hashed only when their size or modification time moved
/// since the last call (CHG-07). Empty when "lembrar o que vi" is off.
#[tauri::command]
#[specta::specta]
pub async fn changed_summary(state: State<'_, AppState>) -> Result<Vec<CopyChanged>, CmdError> {
    if !remember_seen(&state) {
        return Ok(vec![]);
    }
    let infos = instance_infos(&lock(&state.index)).map_err(|e| err("index", e))?;
    let (copies, _stats) = state
        .user_state
        .changes(&infos)
        .map_err(|e| err(e.code(), &e))?;
    let spec_of: std::collections::HashMap<i64, i64> =
        infos.iter().map(|i| (i.id, i.spec_id)).collect();
    Ok(copies
        .iter()
        .filter(|c| c.changed())
        .map(|c| copy_changed(c, spec_of.get(&c.instance_id).copied().unwrap_or_default()))
        .collect())
}

/// "Ver o que mudou" for the file `name` of the instance: the text seen against the text now,
/// from the pair V1→V2 when this reading kept one. Reads only (CHG-02); works for changes not
/// committed (CHG-03); says why when there is no diff (CHG-04).
#[tauri::command]
#[specta::specta]
pub async fn seen_diff(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<SeenDiff, CmdError> {
    if !remember_seen(&state) {
        return Ok(SeenDiff::Off);
    }
    let info = instance(&state, instance_id)?;
    if !reading::eligible(&name) {
        return Ok(SeenDiff::Unavailable {
            reason: NoDiff::Unseen,
            seen_at: None,
        });
    }
    let disk = disk_of(&info, &name);
    state
        .user_state
        .diff(&key_of(&info, &name), &disk)
        .map(SeenDiff::from)
        .map_err(|e| err(e.code(), &e))
}

/// "Marcar como não visto": the Markdown files of this copy of the spec lose their mark. Other
/// copies keep theirs (SEEN-07). `None` when "lembrar o que vi" is off.
#[tauri::command]
#[specta::specta]
pub async fn mark_spec_unseen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<Option<Bulk>, CmdError> {
    if !remember_seen(&state) {
        return Ok(None);
    }
    let info = instance(&state, instance_id)?;
    let keys: Vec<SeenKey> = info
        .files
        .iter()
        .filter(|(name, _, _)| reading::eligible(name))
        .map(|(name, _, _)| key_of(&info, name))
        .collect();
    let out = report(&app, &state, state.user_state.unmark(&keys)).map(Some);
    crate::triage_view::refresh(&app);
    out
}

/// "Marcar tudo como visto": every Markdown file of every spec of the project in this copy is
/// fixed at its version on disk. Other copies are left alone (SEEN-07); a file that cannot be
/// read keeps its last mark (SEEN-04). `None` when "lembrar o que vi" is off.
#[tauri::command]
#[specta::specta]
pub async fn mark_project_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<Option<Bulk>, CmdError> {
    if !remember_seen(&state) {
        return Ok(None);
    }
    let info = instance(&state, instance_id)?;
    let files: Vec<(SeenKey, Disk)> = copy_instances(&state, &info)?
        .iter()
        .flat_map(eligible_files)
        .collect();
    let out = report(&app, &state, state.user_state.mark_all(&files, now())).map(Some);
    crate::triage_view::refresh(&app);
    out
}

/// "Marcar como visto" from the queue (T32): the files `names` of this copy, the ones its
/// "alterada" reason lists, are fixed at their version on disk with the same mark and the same
/// undo as "Marcar tudo como visto". Only Markdown files the index knows in this copy are touched
/// (other copies and other specs keep their marks, SEEN-07). `None` when "lembrar o que vi" is
/// off.
#[tauri::command]
#[specta::specta]
pub async fn mark_files_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    names: Vec<String>,
) -> Result<Option<Bulk>, CmdError> {
    if !remember_seen(&state) {
        return Ok(None);
    }
    let info = instance(&state, instance_id)?;
    let files: Vec<(SeenKey, Disk)> = info
        .files
        .iter()
        .map(|(name, _, _)| name)
        .filter(|name| reading::eligible(name) && names.iter().any(|n| n == *name))
        .map(|name| (key_of(&info, name), disk_of(&info, name)))
        .collect();
    let out = report(&app, &state, state.user_state.mark_all(&files, now())).map(Some);
    crate::triage_view::refresh(&app);
    out
}

/// Undoes the last "Marcar como não visto", "Marcar tudo como visto" or queue "Marcar como
/// visto" (`token` from its result). `false` when that action is no longer the last one.
#[tauri::command]
#[specta::specta]
pub async fn undo_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    token: u32,
) -> Result<bool, CmdError> {
    let out = report(&app, &state, state.user_state.undo(token));
    crate::triage_view::refresh(&app);
    out
}

/// Where the local state lives, what it holds and its limits (USR-06).
#[tauri::command]
#[specta::specta]
pub async fn user_state_info(state: State<'_, AppState>) -> Result<UserStateInfo, CmdError> {
    Ok(state.user_state.info(remember_seen(&state)))
}

/// "Esquecer o que vi": removes every mark and base text, journal included (USR-07).
#[tauri::command]
#[specta::specta]
pub async fn forget_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<UserStateInfo, CmdError> {
    report(&app, &state, state.user_state.forget_seen())?;
    crate::triage_view::refresh(&app);
    Ok(state.user_state.info(remember_seen(&state)))
}

/// "Esquecer o estado": recents, last spec, filters and collapsed groups.
#[tauri::command]
#[specta::specta]
pub async fn forget_navigation<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<UserStateInfo, CmdError> {
    report(&app, &state, state.user_state.forget_navigation())?;
    Ok(state.user_state.info(remember_seen(&state)))
}

/// The navigation kept between sessions.
#[tauri::command]
#[specta::specta]
pub async fn get_navigation(state: State<'_, AppState>) -> Result<Navigation, CmdError> {
    Ok(state.user_state.navigation())
}

/// Replaces what `patch` sets of the navigation kept between sessions (atomic write). The
/// recents move only with a visit (`record_visit`), so a write of the layout never loses one.
#[tauri::command]
#[specta::specta]
pub async fn update_navigation<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    patch: NavigationPatch,
) -> Result<(), CmdError> {
    let result = state.user_state.change_navigation(|nav| {
        let next = nav.patched(patch);
        let changed = next != *nav;
        *nav = next;
        changed
    });
    report(&app, &state, result)
}

/// The status bar part, for a window that opens after a warning was sent.
#[tauri::command]
#[specta::specta]
pub async fn get_user_state_status(
    state: State<'_, AppState>,
) -> Result<UserStateStatus, CmdError> {
    Ok(UserStateStatus {
        warning: state.user_state.warning(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_both_files_in_a_private_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("user-state");
        let us = UserState::open(&dir);
        let info = us.info(true);
        assert_eq!(info.dir, dir.display().to_string());
        assert_eq!(info.warning, None);
        assert_eq!(
            (info.max_file_bytes, info.budget_bytes),
            (2_097_152, 67_108_864)
        );
        assert!(dir.join(seen::FILE).exists());
        // Nothing to keep yet: the navigation file appears with the first save.
        assert!(!dir.join(navigation::FILE).exists());
        let nav = Navigation {
            collapsed: vec!["/home/dev/acme/acme_billing/.git".into()],
            ..Navigation::default()
        };
        us.save_navigation(nav.clone()).unwrap();
        let again = userstate::ensure_dir(&dir).unwrap();
        assert_eq!(NavigationStore::open(&again).1, nav);
        us.forget_navigation().unwrap();
        assert_eq!(NavigationStore::open(&again).1, Navigation::default());
    }

    #[test]
    fn a_folder_that_cannot_be_made_leaves_a_warning_and_no_store() {
        let tmp = tempfile::tempdir().unwrap();
        let blocker = tmp.path().join("file");
        std::fs::write(&blocker, "").unwrap();
        let us = UserState::open(&blocker.join("user-state"));
        let w = us.warning().unwrap();
        assert!(w.code.starts_with("user_state_"), "{w:?}");
        assert_eq!(us.info(true).marks, 0);
        assert!(us.forget_navigation().is_err());
        assert!(us.forget_seen().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn win_05_a_state_others_could_change_is_off_with_a_warning_and_nothing_is_written() {
        // Users (`S-1-5-32-545`) may change the folder that would hold the state.
        let tmp = tempfile::tempdir().unwrap();
        let out = std::process::Command::new("icacls")
            .arg(tmp.path())
            .args(["/grant", "*S-1-5-32-545:(OI)(CI)M"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let dir = tmp.path().join("user-state");
        let us = UserState::open(&dir);
        let w = us.warning().unwrap();
        assert_eq!(w.code, "user_state_denied");
        assert!(w.message.ends_with(": shared with other users"), "{w:?}");
        // The app goes on without it, and nothing tried later writes there either.
        assert_eq!(us.info(true).marks, 0);
        assert_eq!(us.navigation(), Navigation::default());
        assert!(us.save_navigation(Navigation::default()).is_err());
        assert!(us.forget_navigation().is_err());
        assert!(us.forget_seen().is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn seen_08_a_mark_without_a_store_fails_with_a_warning_and_nothing_else_breaks() {
        let tmp = tempfile::tempdir().unwrap();
        let blocker = tmp.path().join("file");
        std::fs::write(&blocker, "").unwrap();
        let us = UserState::open(&blocker.join("user-state"));
        let key = SeenKey::new(
            Path::new("/sintetico"),
            Path::new("/sintetico/spec"),
            "spec.md",
        );
        let bytes = b"# Spec\n".to_vec();
        let fp = reading::fingerprint(&bytes);
        let failed = us.shown(&key, &Disk::Bytes(bytes), &fp, OpenOrigin::Queue, 1);
        assert_eq!(failed.as_ref().unwrap_err().code(), "user_state_failed");
        us.note(&failed);
        assert_eq!(us.warning().unwrap().code, "user_state_failed");
        assert!(us.unmark(std::slice::from_ref(&key)).is_err());
        assert_eq!(us.pair(&key), None);
        // The rest of the local state still answers.
        assert_eq!(us.info(true).marks, 0);
    }

    #[test]
    fn usr_02_only_the_first_scan_of_a_new_store_pins_fingerprints_without_text() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("user-state");
        let key = |file: &str| {
            SeenKey::new(
                Path::new("/sintetico"),
                Path::new("/sintetico/.specs/a"),
                file,
            )
        };
        let text = b"# Spec sintetica\n".to_vec();
        let us = UserState::open(&dir);
        assert!(us.first_scan_pending());
        // A scan that found nothing (no folder set yet) keeps it for the next one, even after
        // a restart.
        assert_eq!(us.pin_first_scan(&[], 1).unwrap(), 0);
        drop(us);
        let us = UserState::open(&dir);
        assert!(us.first_scan_pending());
        let files = [
            (key("spec.md"), Disk::Bytes(text.clone())),
            (key("gone.md"), Disk::Gone),
            (key("gates.jsonl"), Disk::Bytes(b"{}\n".to_vec())),
        ];
        assert_eq!(us.pin_first_scan(&files, 2).unwrap(), 1);
        assert!(!us.first_scan_pending());
        let get = |k: &SeenKey| lock(&us.seen).as_ref().unwrap().get(&k.identity()).unwrap();
        let pinned = get(&key("spec.md")).unwrap();
        assert_eq!(pinned.hash, reading::fingerprint(&text));
        assert_eq!((pinned.base, pinned.missing), (None, Some(NoBase::Unshown)));
        assert_eq!(get(&key("gates.jsonl")), None);
        assert_eq!(us.info(true).bases, 0);
        // A file found by a later scan stays unseen; an unmarked file is not marked again.
        let later = [
            (key("spec.md"), Disk::Bytes(text.clone())),
            (key("new.md"), Disk::Bytes(b"# Nova\n".to_vec())),
        ];
        us.unmark(&[key("spec.md")]).unwrap();
        assert_eq!(us.pin_first_scan(&later, 3).unwrap(), 0);
        assert_eq!((get(&key("spec.md")), get(&key("new.md"))), (None, None));
        // "Esquecer o que vi" forgets marks, not the first scan: nothing is pinned again.
        us.forget_seen().unwrap();
        assert!(!us.first_scan_pending());
        assert_eq!(us.pin_first_scan(&later, 4).unwrap(), 0);
        drop(us);
        let us = UserState::open(&dir);
        assert!(!us.first_scan_pending());
        assert_eq!(us.info(true).marks, 0);
        drop(us);
        // A damaged store starts over empty (USR-05), as a fresh one.
        std::fs::write(dir.join(seen::FILE), "isto não é um banco").unwrap();
        assert!(UserState::open(&dir).first_scan_pending());
    }

    #[test]
    fn a_failed_write_is_kept_until_one_succeeds() {
        let tmp = tempfile::tempdir().unwrap();
        let us = UserState::open(&tmp.path().join("user-state"));
        let failed: Result<(), UserStateError> = Err(UserStateError {
            file: seen::FILE,
            failure: quire_core::userstate::Failure::Full,
            identity: Some("acme/a/spec.md".into()),
            op: Op::Write,
        });
        assert!(us.note(&failed));
        let w = us.warning().unwrap();
        assert_eq!(w.code, "user_state_full");
        assert!(w.message.contains("acme/a/spec.md"), "{}", w.message);
        assert!(!us.note(&failed));
        assert!(us.note(&Ok(())));
        assert_eq!(us.warning(), None);
    }
}
