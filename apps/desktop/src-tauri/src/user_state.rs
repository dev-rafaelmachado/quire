//! Local, disposable state of the reader (A3a): `navigation.json` and `seen.sqlite` in
//! `<index folder>/user-state/`. Nothing here reaches the network; nothing of a base text is
//! logged or shown (USR-04). A write that fails keeps the last good version and is shown in
//! the status bar as a `user-state://status` event (USR-08).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use quire_core::userstate::{
    self, Limits, Navigation, NavigationStore, SeenStore, UserStateError, navigation, seen,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Runtime, State};
use tauri_specta::Event;

use crate::commands::{CmdError, err};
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
