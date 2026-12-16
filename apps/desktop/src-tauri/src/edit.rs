//! Write commands (design: "Shell Tauri: comandos e eventos novos"). Each one is an explicit
//! user action in the UI (SAV-07): nothing here is called on a timer, on navigation or on a
//! reload. All writes go through `quire_core::write` (TD-12); after one, the spec folder is
//! reconciled right away so the list, the index and the progress follow without waiting for
//! the watcher (PRG-01, INS-03).

use quire_core::fingerprint::Fingerprint;
use quire_core::index::InstanceInfo;
use quire_core::scope::{Refusal, ScopeError};
use quire_core::write::{self, NotEditable, OrphanTemp, TextFormat, WriteError};
use quire_core::{fs_kind, tasks_edit};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Runtime, State};

use crate::commands::{CmdError, TasksView, err, instance, tasks_view_of};
use crate::external::{self, Access};
use crate::state::AppState;

fn write_err(e: &WriteError) -> CmdError {
    err(e.code(), e)
}

fn listed(info: &InstanceInfo) -> Vec<String> {
    info.files.iter().map(|f| f.0.clone()).collect()
}

fn fingerprint_arg(token: &str) -> Result<Fingerprint, CmdError> {
    Fingerprint::from_token(token).ok_or_else(|| err("invalid", format!("bad fingerprint {token}")))
}

/// Reconciles the folder of `info` now (index, list, progress) instead of waiting for the
/// watcher. A failure to start it is not a failed write.
fn after_write<R: Runtime>(app: &AppHandle<R>, info: &InstanceInfo) {
    let _ = crate::live::request_scan(app, vec![info.path.clone()]);
}

/// A Markdown file opened for editing (EDT-01, EDT-08, CNF-01).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EditableFile {
    pub name: String,
    /// The text as the editor shows it (LF line endings, no BOM); `None` when locked by the
    /// content (not UTF-8, binary, too large).
    pub text: Option<String>,
    pub format: Option<TextFormat>,
    /// Fingerprint token of the bytes read: the base of the next save.
    pub fingerprint: Option<String>,
    /// Why Editar and Dividir are disabled (EDT-08), as a translatable code; `None` when the
    /// file is editable.
    pub locked: Option<CmdError>,
    /// The file is read-only: editing is allowed, saving offers a copy (SAV-04).
    pub read_only: bool,
}

fn locked_by_name(name: &str) -> Option<CmdError> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".jsonl") {
        Some(err("edit_jsonl", format!("{name} is written by agents")))
    } else if !lower.ends_with(".md") {
        Some(err("edit_not_markdown", format!("{name} is not Markdown")))
    } else {
        None
    }
}

fn locked_by_content(e: NotEditable) -> CmdError {
    let code = match e {
        NotEditable::NotUtf8 => "edit_not_utf8",
        NotEditable::Binary => "edit_binary",
        NotEditable::TooLarge => "edit_too_large",
    };
    err(code, e)
}

#[tauri::command]
#[specta::specta]
pub async fn open_for_edit(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<EditableFile, CmdError> {
    let info = instance(&state, instance_id)?;
    // C4b: a link out of the worktree opens only through the user's choice; with reading
    // allowed but not editing, it opens locked with the reason.
    let (bytes, not_allowed) =
        match external::read_spec_file(&state.external, &info, &name, Access::Edit) {
            Err(e) if e.code == "edit_external" => (
                external::read_spec_file(&state.external, &info, &name, Access::Read)?,
                Some(e),
            ),
            r => (r?, None),
        };
    let bytes = bytes.ok_or_else(|| err("gone", format!("{name} was removed")))?;
    let path = info.path.join(&name);
    let mut out = EditableFile {
        name: name.clone(),
        text: None,
        format: None,
        fingerprint: Some(Fingerprint::of_bytes(&bytes).token()),
        locked: not_allowed.or_else(|| locked_by_name(&name)),
        read_only: std::fs::metadata(&path).is_ok_and(|m| m.permissions().readonly()),
    };
    if out.locked.is_some() {
        return Ok(out);
    }
    match write::decode(&bytes) {
        Ok((text, format)) => {
            out.text = Some(text);
            out.format = Some(format);
        }
        Err(e) => {
            out.locked = Some(locked_by_content(e));
            return Ok(out);
        }
    }
    let class = fs_kind::classify(&path);
    if !fs_kind::writable(class) {
        out.locked = Some(write_err(&WriteError::UnreliableFs(
            class.as_str().to_owned(),
        )));
    }
    Ok(out)
}

/// The fingerprint token of a file of the instance now, `None` when it does not exist. The UI
/// compares it with its base when the watcher reports a change (TD-14, CNF-04..06).
#[tauri::command]
#[specta::specta]
pub async fn file_fingerprint(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<Option<String>, CmdError> {
    let info = instance(&state, instance_id)?;
    Ok(
        external::read_spec_file(&state.external, &info, &name, Access::Read)?
            .map(|b| Fingerprint::of_bytes(&b).token()),
    )
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    pub instance_id: u32,
    pub name: String,
    pub text: String,
    pub format: TextFormat,
    /// The fingerprint the buffer was loaded from. `None` re-creates a file deleted during the
    /// edit, after the user confirmed it (CNF-07); it never replaces an existing file.
    pub base: Option<String>,
    /// The user confirmed normalizing mixed line endings (SAV-03, A4).
    pub confirm_mixed: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    /// The new base of the buffer.
    pub fingerprint: String,
    /// The format now on disk (mixed line endings are gone after a save).
    pub format: TextFormat,
}

/// Saves the buffer (EDT-05, SAV-01..05, SAV-08, CNF-02, CNF-03). Conflicts come back as the
/// error code `write_conflict`; nothing is written then.
#[tauri::command]
#[specta::specta]
pub async fn save_file<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    input: SaveInput,
) -> Result<Saved, CmdError> {
    let info = instance(&state, input.instance_id)?;
    if input.format.mixed && !input.confirm_mixed {
        return Err(err(
            "write_mixed_eol",
            "the file mixes line endings; confirm the normalization first",
        ));
    }
    let bytes = write::encode(&input.text, &input.format);
    let written = match &input.base {
        Some(base) if external::is_excluded(&info, &input.name) => {
            // C4b: only the destination the user allowed editing for, while the link still
            // leads to it (SCU-02); without the choice the backend refuses (SCU-05).
            let base = fingerprint_arg(base)?;
            let (origin, chosen) = external::chosen_for_edit(&state.external, &info, &input.name)?;
            let written = write::save_over_chosen(&info.repo_root, &origin, &bytes, &base, &chosen);
            if written.is_ok() {
                external::after_external_save(&state.external, &info, &origin, &chosen);
            }
            written
        }
        Some(base) => {
            let base = fingerprint_arg(base)?;
            let path = write::editable_path(&info.path, &input.name, &listed(&info))
                .map_err(|e| write_err(&e))?;
            write::save_over(&info.repo_root, &path, &bytes, &base)
        }
        None => {
            // The file is gone from disk and maybe from the index: the name only has to be a
            // Markdown name of this folder.
            let path =
                write::editable_path(&info.path, &input.name, std::slice::from_ref(&input.name))
                    .map_err(|e| write_err(&e))?;
            write::save_new(&info.repo_root, &path, &bytes)
        }
    }
    .map_err(|e| write_err(&e))?;
    after_write(&app, &info);
    Ok(Saved {
        fingerprint: written.token(),
        format: TextFormat {
            mixed: false,
            ..input.format
        },
    })
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SavedCopy {
    pub name: String,
    pub fingerprint: String,
}

/// "Salvar como cópia" (CNF-08, SAV-04): a new file next to the original, never over one.
#[tauri::command]
#[specta::specta]
pub async fn save_copy<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
    text: String,
    format: TextFormat,
    stamp: String,
) -> Result<SavedCopy, CmdError> {
    let info = instance(&state, instance_id)?;
    // Same name rules as a save, against the folder's own list (the original may be gone).
    write::editable_path(&info.path, &name, std::slice::from_ref(&name))
        .map_err(|e| write_err(&e))?;
    let bytes = write::encode(
        &text,
        &TextFormat {
            mixed: false,
            ..format
        },
    );
    let (copy, fp) = write::save_conflict_copy(&info.repo_root, &info.path, &name, &bytes, &stamp)
        .map_err(|e| write_err(&e))?;
    after_write(&app, &info);
    Ok(SavedCopy {
        name: copy,
        fingerprint: fp.token(),
    })
}

/// Checks or unchecks a task (CHK-02, CHK-03), only when the project opted in (CHK-01).
/// Returns the tasks view of what was written, so progress updates at once (CHK-05, PRG-01).
#[tauri::command]
#[specta::specta]
pub async fn toggle_task<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    task_id: String,
    line: u32,
    done: bool,
    base: String,
) -> Result<TasksView, CmdError> {
    let info = instance(&state, instance_id)?;
    let enabled = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .projects
        .get(&info.project_name)
        .is_some_and(|p| p.tasks_checkbox);
    if !enabled {
        return Err(err(
            "checkbox_off",
            "checking tasks is off for this project",
        ));
    }
    let path =
        write::editable_path(&info.path, "tasks.md", &listed(&info)).map_err(|e| write_err(&e))?;
    let base = fingerprint_arg(&base)?;
    let (bytes, _) =
        tasks_edit::toggle_file(&info.repo_root, &path, line as usize, &task_id, done, &base)
            .map_err(|e| err(e.code(), &e))?;
    after_write(&app, &info);
    Ok(tasks_view_of(&state, &info, Some(&bytes)))
}

/// Temporary files of the write pipeline left in the spec folder by a crash (SAV-10). A folder
/// that leads out of the worktree is an error with its reason, not an empty list (ESC-03).
#[tauri::command]
#[specta::specta]
pub async fn orphan_temps(
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<Vec<OrphanTemp>, CmdError> {
    let info = instance(&state, instance_id)?;
    match write::orphan_temps(&info.repo_root, &info.path) {
        Err(ScopeError::Missing) => Ok(Vec::new()),
        r => r.map_err(|e| err(e.refusal().map_or("io", Refusal::code), e)),
    }
}

/// Removes one of them, on an explicit click (SAV-10). `token` is the one it was listed with: a
/// folder or a file that is another one by now is left alone (ESC-02).
#[tauri::command]
#[specta::specta]
pub async fn remove_orphan_temp(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
    token: String,
) -> Result<(), CmdError> {
    let info = instance(&state, instance_id)?;
    write::remove_orphan_temp(&info.repo_root, &info.path, &name, &token).map_err(|e| match e {
        // The texts of the write codes are about the file a save goes to; here it is the folder.
        WriteError::Outside => err(Refusal::Outside.code(), e),
        WriteError::BrokenLink => err(Refusal::Broken.code(), e),
        e => write_err(&e),
    })
}

/// Why a missing file cannot be created in this copy, before the click (NEW-02): the class of
/// file system of the spec folder (TD-22). `None` when the action is available; a folder
/// without write permission fails on the click (SAV-04).
#[tauri::command]
#[specta::specta]
pub async fn create_lock(
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<Option<CmdError>, CmdError> {
    let info = instance(&state, instance_id)?;
    let class = fs_kind::classify(&info.path);
    Ok((!fs_kind::writable(class))
        .then(|| write_err(&WriteError::UnreliableFs(class.as_str().to_owned()))))
}

/// Creates a Markdown primary file the copy lacks, from the preset's template (NEW-02, NEW-03).
/// Never over an existing file: one that appeared meanwhile is a conflict, and the UI opens it.
/// Returns the file as `open_for_edit` would, before the index sees it.
#[tauri::command]
#[specta::specta]
pub async fn create_spec_file<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<EditableFile, CmdError> {
    let info = instance(&state, instance_id)?;
    let folder = info
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let created = {
        let config = state
            .config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let preset = config.preset_for(&info.project_name);
        let key = preset.issue_key(&folder);
        let spec_md =
            quire_core::scope::read_to_string(&info.repo_root, &info.path.join("spec.md"));
        let title = quire_core::template::spec_title(spec_md.as_deref(), &folder, key.as_deref());
        quire_core::template::create_missing(
            &info.repo_root,
            &info.path,
            preset,
            &name,
            key.as_deref().unwrap_or(&folder),
            &title,
        )
        .map_err(|e| write_err(&e))?
    };
    after_write(&app, &info);
    let (text, fingerprint) = created;
    let (text, format) = write::decode(text.as_bytes()).map_err(|e| err("edit_not_utf8", e))?;
    Ok(EditableFile {
        name,
        text: Some(text),
        format: Some(format),
        fingerprint: Some(fingerprint.token()),
        locked: None,
        read_only: false,
    })
}
