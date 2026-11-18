//! History over IPC (HIS-01..HIS-06): every call runs the read-only `git` of
//! `quire_core::history` off the async threads, under an id the UI can cancel.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use quire_core::history::{
    Cancel, Change, CommitDetail, History, HistoryError, LogPage, folder_in_repo,
};
use tauri::State;

use crate::commands::{CmdError, err};
use crate::state::AppState;

/// Running calls by the id the UI gave them.
#[derive(Debug, Default)]
pub struct HistoryCalls(Mutex<HashMap<u32, Cancel>>);

impl HistoryCalls {
    fn lock(&self) -> MutexGuard<'_, HashMap<u32, Cancel>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn history_err(e: &HistoryError) -> CmdError {
    err(e.code(), e)
}

/// Repository root and spec folder (from the root) of an instance.
fn place(state: &AppState, instance_id: u32) -> Result<(PathBuf, String, PathBuf), CmdError> {
    let info = crate::commands::instance(state, instance_id)?;
    let folder = folder_in_repo(&info.repo_root, &info.path).map_err(|e| history_err(&e))?;
    Ok((info.repo_root, folder, info.path))
}

/// Runs `work` on a blocking thread with a cancel token registered under `call_id`.
async fn with_call<T: Send + 'static>(
    state: &AppState,
    call_id: u32,
    work: impl FnOnce(&History, &Cancel) -> Result<T, HistoryError> + Send + 'static,
) -> Result<T, CmdError> {
    let cancel = Cancel::default();
    state.history.lock().insert(call_id, cancel.clone());
    let token = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || work(&History::new(), &token)).await;
    state.history.lock().remove(&call_id);
    result
        .map_err(|e| err("git_failed", e))?
        .map_err(|e| history_err(&e))
}

/// One page of the commits that touched the spec folder (HIS-01).
#[tauri::command]
#[specta::specta]
pub async fn history_log(
    state: State<'_, AppState>,
    instance_id: u32,
    page: u32,
    call_id: u32,
) -> Result<LogPage, CmdError> {
    let (root, folder, _) = place(&state, instance_id)?;
    with_call(&state, call_id, move |h, c| {
        h.log(&root, &folder, page as usize, c)
    })
    .await
}

/// File `file` of the spec folder in `commit`; `None` when absent or binary (HIS-02).
#[tauri::command]
#[specta::specta]
pub async fn history_file(
    state: State<'_, AppState>,
    instance_id: u32,
    commit: String,
    file: String,
    call_id: u32,
) -> Result<Option<String>, CmdError> {
    if file.contains(['/', '\\']) || file == ".." || file.is_empty() {
        return Err(err(
            "invalid_path",
            format!("{file} is not a file of the spec folder"),
        ));
    }
    let (root, folder, _) = place(&state, instance_id)?;
    let path = format!("{folder}/{file}");
    with_call(&state, call_id, move |h, c| {
        Ok(h.files_at(&root, &commit, &[path], c)?.pop().flatten())
    })
    .await
}

/// Files of the spec folder that differ between two commits, or between a commit and the
/// disk when `to` is null (HIS-03).
#[tauri::command]
#[specta::specta]
pub async fn history_changes(
    state: State<'_, AppState>,
    instance_id: u32,
    from: String,
    to: Option<String>,
    call_id: u32,
) -> Result<Vec<Change>, CmdError> {
    let (root, folder, _) = place(&state, instance_id)?;
    with_call(&state, call_id, move |h, c| {
        h.changes(&root, &from, to.as_deref(), &folder, c)
    })
    .await
}

/// A commit by hash or prefix, with the spec folder's files before and after (HIS-04).
#[tauri::command]
#[specta::specta]
pub async fn history_commit(
    state: State<'_, AppState>,
    instance_id: u32,
    hash: String,
    call_id: u32,
) -> Result<CommitDetail, CmdError> {
    let (root, folder, _) = place(&state, instance_id)?;
    with_call(&state, call_id, move |h, c| {
        h.commit(&root, &hash, &folder, c)
    })
    .await
}

/// Cancels a running call (HIS-06); unknown ids are ignored.
#[tauri::command]
#[specta::specta]
pub async fn history_cancel(state: State<'_, AppState>, call_id: u32) -> Result<(), CmdError> {
    if let Some(c) = state.history.lock().get(&call_id) {
        c.cancel();
    }
    Ok(())
}
