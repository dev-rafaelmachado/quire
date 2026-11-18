//! References over IPC (REF-03..REF-05, REF-08): every reference of an open file with its
//! destination, and "Referenciado em" for a requirement id, a decision or an issue key.

use quire_core::reference_index::{RefUse, ResolvedRef, UsedKind};
use serde::Deserialize;
use specta::Type;
use tauri::State;

use crate::commands::{CmdError, err};
use crate::state::AppState;

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReferencedByInput {
    pub instance_id: u32,
    pub kind: UsedKind,
    pub key: String,
}

/// References of file `file` of an instance, resolved now; `STATE.md` gives the decisions file
/// of the instance's repository.
#[tauri::command]
#[specta::specta]
pub async fn references_at(
    state: State<'_, AppState>,
    instance_id: u32,
    file: String,
) -> Result<Vec<ResolvedRef>, CmdError> {
    let index = state
        .index
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    index
        .references_in(i64::from(instance_id), &file)
        .map_err(|e| err("index", e))
}

/// "Referenciado em" (REF-05).
#[tauri::command]
#[specta::specta]
pub async fn referenced_by(
    state: State<'_, AppState>,
    input: ReferencedByInput,
) -> Result<Vec<RefUse>, CmdError> {
    let index = state
        .index
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    index
        .referenced_by(i64::from(input.instance_id), input.kind, &input.key)
        .map_err(|e| err("index", e))
}
