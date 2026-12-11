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

/// From a criterion to its tasks, validation row and gates (REF-06).
#[tauri::command]
#[specta::specta]
pub async fn evidence_chain(
    state: State<'_, AppState>,
    instance_id: u32,
    id: String,
) -> Result<quire_core::evidence::EvidenceChain, CmdError> {
    let info = crate::commands::instance(&state, instance_id)?;
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let preset = config.preset_for(&info.project_name);
    Ok(quire_core::evidence::evidence_chain(
        &info.repo_root,
        &info.path,
        preset,
        &id,
    ))
}

/// Where a `path:line` written in a spec leads (REF-09).
#[tauri::command]
#[specta::specta]
pub async fn locate_file_line(
    state: State<'_, AppState>,
    instance_id: u32,
    key: String,
) -> Result<quire_core::reference_index::RefTarget, CmdError> {
    let info = crate::commands::instance(&state, instance_id)?;
    Ok(quire_core::reference_index::locate_file_line(
        &info.repo_root,
        &info.path,
        &key,
    ))
}

/// Opens a repository file in the system's default application (REF-09). Only an existing file
/// under the repository root of the instance is accepted; anything else is refused before the
/// opener is reached.
#[tauri::command]
#[specta::specta]
pub async fn open_in_default_app<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    path: String,
) -> Result<(), CmdError> {
    let info = crate::commands::instance(&state, instance_id)?;
    open_checked(&info.repo_root, &path, |file| {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_path(file.to_string_lossy(), None::<&str>)
            .map_err(|e| e.to_string())
    })
}

/// Validates `rel` under `repo_root` and only then calls `launch` (injectable in tests).
pub(crate) fn open_checked(
    repo_root: &std::path::Path,
    rel: &str,
    launch: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<(), CmdError> {
    let file = quire_core::refs::resolve_repo_file(repo_root, rel)
        .map_err(|b| err(b.code(), format!("{rel} cannot be opened")))?;
    launch(&file).map_err(|e| err("open", e))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_opener_is_reached_only_for_files_inside_the_repository() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("a.rs"), "x\n").unwrap();
        std::fs::write(dir.path().join("outside.rs"), "x\n").unwrap();
        let mut opened = Vec::new();
        assert!(
            open_checked(&root, "src/a.rs", |f| {
                opened.push(f.to_path_buf());
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(opened.len(), 1);
        let absolute = dir.path().join("outside.rs").to_string_lossy().into_owned();
        for (rel, code) in [
            ("../outside.rs", "outside_repo"),
            (absolute.as_str(), "outside_repo"),
            ("src/../../outside.rs", "outside_repo"),
            ("src/missing.rs", "missing_file"),
            ("src", "missing_file"),
        ] {
            let e = open_checked(&root, rel, |_| panic!("the opener must not run for {rel}"))
                .unwrap_err();
            assert_eq!(e.code, code, "{rel}");
        }
    }
}
