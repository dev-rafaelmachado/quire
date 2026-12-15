//! "Copiar contexto" over IPC (SKI-44): the finished text for the preview, and whether it still
//! matches the source when the user confirms. The clipboard belongs to the interface.

use quire_core::context::{
    self, ContextFreshness, ContextOptions, ContextSource, ContextTarget, CopyContext,
};
use quire_core::index::InstanceSummary;
use tauri::State;

use crate::commands::{CmdError, err, instance};
use crate::state::AppState;

/// The copy `id` as the index lists it: its branch.
pub(crate) fn listed(state: &AppState, id: u32) -> Result<InstanceSummary, CmdError> {
    state
        .index
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .list()
        .map_err(|e| err("index", e))?
        .into_iter()
        .flat_map(|p| p.specs)
        .flat_map(|s| s.instances)
        .find(|i| i.id == i64::from(id))
        .ok_or_else(|| err("not_found", "no such copy"))
}

fn with_source<T>(
    state: &AppState,
    instance_id: u32,
    f: impl FnOnce(&ContextSource) -> T,
) -> Result<T, CmdError> {
    let info = instance(state, instance_id)?;
    let copy = listed(state, instance_id)?;
    let places = crate::export_view::needles(state, instance_id)?;
    let files: Vec<String> = info.files.iter().map(|f| f.0.clone()).collect();
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let preset = config.preset_for(&info.project_name);
    Ok(f(&ContextSource {
        worktree: &info.repo_root,
        dir: &info.path,
        files: &files,
        preset,
        repository: &info.project_name,
        branch: copy.branch.as_deref(),
        places: &places,
    }))
}

/// The text of a spec, a task or a criterion of one copy (CTX-01), already filtered.
#[tauri::command]
#[specta::specta]
pub async fn copy_context(
    state: State<'_, AppState>,
    instance_id: u32,
    target: ContextTarget,
    options: ContextOptions,
) -> Result<CopyContext, CmdError> {
    with_source(&state, instance_id, |src| {
        context::build(src, &target, &options)
    })?
    .map_err(|e| err(e.code(), e))
}

/// Whether the text reviewed as `version` is still the one to copy (CTX-05). Takes what was given
/// to [`copy_context`].
#[tauri::command]
#[specta::specta]
pub async fn copy_context_current(
    state: State<'_, AppState>,
    instance_id: u32,
    target: ContextTarget,
    options: ContextOptions,
    version: String,
) -> Result<ContextFreshness, CmdError> {
    with_source(&state, instance_id, |src| {
        context::freshness(src, &target, &options, &version)
    })
}
