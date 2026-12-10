//! Local, disposable state of the reader (A3a): `navigation.json` and `seen.sqlite` in
//! `<index folder>/user-state/`. Nothing here reaches the network; nothing of a base text is
//! logged or shown (USR-04). A write that fails keeps the last good version and is shown in
//! the status bar as a `user-state://status` event (USR-08).
//!
//! The "seen" mark (A3b) moves here: the interface reports a file it finished showing, with the
//! fingerprint of the version shown, and the mark moves to that version only when the disk still
//! holds it (SEEN-03). The rules live in `quire_core::userstate::reading`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use quire_core::index::InstanceInfo;
use quire_core::userstate::reading::{self, Pair};
use quire_core::userstate::{
    self, Bulk, Disk, Failure, Limits, Navigation, NavigationStore, OpenOrigin, PairInfo, Reading,
    SeenKey, SeenState, SeenStore, Shown, UserStateError, navigation, seen,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Runtime, State};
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
    /// without content; a folder that cannot be made leaves the state off, with a warning.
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
            warning: Mutex::new(None),
        };
        if let Err(e) = userstate::ensure_dir(dir) {
            eprintln!("quire: {e}");
            *lock(&state.warning) = Some(warning_of(&e));
            return state;
        }
        let (store, nav, recreated) = NavigationStore::open(dir);
        if let Some(r) = recreated {
            eprintln!("quire: {r}");
        }
        *lock(&state.navigation) = Some((store, nav));
        match SeenStore::open(dir, limits) {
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
        match slot.as_mut() {
            Some(store) => store.forget(),
            // Never opened: opening finishes any forget left halfway, then starts over.
            None => {
                let (mut store, _) = SeenStore::open(&self.dir, self.limits)?;
                let done = store.forget();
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

    pub(crate) fn pair(&self, key: &SeenKey) -> Option<Pair> {
        lock(&self.reading).pair(key).cloned()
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

    fn forget_navigation(&self) -> Result<(), UserStateError> {
        let mut slot = lock(&self.navigation);
        match slot.as_mut() {
            Some((store, nav)) => {
                store.forget()?;
                *nav = Navigation::default();
                Ok(())
            }
            None => {
                userstate::ensure_dir(&self.dir)?;
                let (store, _, _) = NavigationStore::open(&self.dir);
                store.forget()?;
                *slot = Some((store, Navigation::default()));
                Ok(())
            }
        }
    }

    fn save_navigation(&self, next: Navigation) -> Result<(), UserStateError> {
        let mut slot = lock(&self.navigation);
        let Some((store, nav)) = slot.as_mut() else {
            userstate::ensure_dir(&self.dir)?;
            let (store, _, _) = NavigationStore::open(&self.dir);
            store.save(&next)?;
            *slot = Some((store, next));
            return Ok(());
        };
        store.save(&next)?;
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
fn report<R: Runtime, T>(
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

/// The pair V1→V2 with its texts, for "Ver o que mudou" (T15). Memory only.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SeenPair {
    pub base_hash: String,
    /// Text of V1; `None` when only its fingerprint was kept ("diff indisponível").
    pub base: Option<String>,
    /// When V1 was seen, in milliseconds since the Unix epoch.
    pub base_seen_at: f64,
    pub current_hash: String,
    /// Text of V2, the version shown when the pair was captured.
    pub current: String,
    /// A later version reached the disk while the pair was open: "nova versão" (SEEN-02).
    pub newer: bool,
}

/// The file `name` of the instance finished being shown with the version `fingerprint` (the
/// shell checks it was the visible, active file of a focused window, with no unsaved buffer,
/// conflict or dialog over it). The mark moves to that version only when the disk still holds
/// it (SEEN-03). `origin` is `queue` when it was opened from "Precisa de mim": a changed file
/// then keeps the pair V1→V2 before the mark moves (SEEN-01).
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
        other => report(&app, &state, other)?,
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

/// The pair V1→V2 kept for the file while its spec copy is read, with both texts (T15).
#[tauri::command]
#[specta::specta]
pub async fn seen_pair(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<Option<SeenPair>, CmdError> {
    let info = instance(&state, instance_id)?;
    Ok(state
        .user_state
        .pair(&key_of(&info, &name))
        .map(|p| SeenPair {
            base_hash: p.base_hash,
            base: p.base,
            #[allow(clippy::cast_precision_loss)]
            base_seen_at: p.base_seen_at as f64,
            current_hash: p.current_hash,
            current: p.current,
            newer: p.newer.is_some(),
        }))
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
    report(&app, &state, state.user_state.unmark(&keys)).map(Some)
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
    report(&app, &state, state.user_state.mark_all(&files, now())).map(Some)
}

/// Undoes the last "Marcar como não visto" or "Marcar tudo como visto" (`token` from its
/// result). `false` when that action is no longer the last one.
#[tauri::command]
#[specta::specta]
pub async fn undo_seen<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    token: u32,
) -> Result<bool, CmdError> {
    report(&app, &state, state.user_state.undo(token))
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
    Ok(lock(&state.user_state.navigation)
        .as_ref()
        .map(|(_, n)| n.clone())
        .unwrap_or_default())
}

/// Replaces the navigation kept between sessions (atomic write).
#[tauri::command]
#[specta::specta]
pub async fn set_navigation<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    navigation: Navigation,
) -> Result<(), CmdError> {
    report(&app, &state, state.user_state.save_navigation(navigation))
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
            last_spec: Some("acme/a".into()),
            ..Navigation::default()
        };
        us.save_navigation(nav.clone()).unwrap();
        assert_eq!(NavigationStore::open(&dir).1, nav);
        us.forget_navigation().unwrap();
        assert_eq!(NavigationStore::open(&dir).1, Navigation::default());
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
    fn a_failed_write_is_kept_until_one_succeeds() {
        let tmp = tempfile::tempdir().unwrap();
        let us = UserState::open(&tmp.path().join("user-state"));
        let failed: Result<(), UserStateError> = Err(UserStateError {
            file: seen::FILE,
            failure: quire_core::userstate::Failure::Full,
            identity: Some("acme/a/spec.md".into()),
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
