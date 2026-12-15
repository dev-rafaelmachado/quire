//! The difference between two copies by requirement (SKI-55), above the file list of "Comparar".

use quire_core::reqdiff::{self, RequirementDiff, SpecCopy};
use tauri::State;

use crate::commands::{CmdError, err, instance};
use crate::context_view::listed;
use crate::state::AppState;

/// What changed in the requirements from the copy `before_id` to the copy `after_id` of the same
/// spec (DIF-01). A `spec.md` that cannot be compared is part of the result (DIF-06).
#[tauri::command]
#[specta::specta]
pub async fn compare_requirements(
    state: State<'_, AppState>,
    before_id: u32,
    after_id: u32,
) -> Result<RequirementDiff, CmdError> {
    let (before, after) = (instance(&state, before_id)?, instance(&state, after_id)?);
    if before.spec_id != after.spec_id {
        return Err(err("invalid", "the copies belong to different specs"));
    }
    let before_branch = listed(&state, before_id)?.branch;
    let after_branch = listed(&state, after_id)?.branch;
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Ok(reqdiff::compare(
        &SpecCopy {
            worktree: &before.repo_root,
            dir: &before.path,
            branch: before_branch.as_deref(),
        },
        &SpecCopy {
            worktree: &after.repo_root,
            dir: &after.path,
            branch: after_branch.as_deref(),
        },
        config.preset_for(&before.project_name),
    ))
}
