//! Links out of the worktree (C4b, SCU-01 to SCU-05). C4a leaves them out of the spec and never
//! reads them; here the user can open one, file by file, for reading, and then allow editing it.
//!
//! The backend enforces the policy, the UI only reflects it (SCU-05): a choice is a grant kept
//! here, for one link and one destination (resolved path plus file identity, as `open_checked`
//! compares). A command that reads or writes an excluded name without a grant for the
//! destination the link leads to now is refused, whatever the UI did before.
//!
//! Grants live in memory for the session only: closing the app forgets them, and nothing about
//! files out of the worktree is written to `navigation.json` or the index.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use quire_core::index::InstanceInfo;
use quire_core::scope::{self, Destination, Exclusion, ExternalError};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use crate::commands::{CmdError, err, instance};
use crate::state::AppState;

/// What the user allowed for one external destination. Editing includes reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Access {
    Read,
    Edit,
}

struct Grant {
    destination: Destination,
    access: Access,
}

/// The choices of the session, by the absolute path of the link (its origin).
#[derive(Default)]
pub struct Grants(Mutex<HashMap<PathBuf, Grant>>);

impl Grants {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Grant>> {
        // The map holds no invariant a panic could break.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The access granted for `origin` when it is for `now`, the destination the link leads to.
    fn access(&self, origin: &Path, now: &Destination) -> Option<Access> {
        self.lock()
            .get(origin)
            .filter(|g| g.destination == *now)
            .map(|g| g.access)
    }

    /// The destination of the grant of `origin`, when it allows `need`.
    fn chosen(&self, origin: &Path, need: Access) -> Option<Destination> {
        self.lock()
            .get(origin)
            .filter(|g| g.access >= need)
            .map(|g| g.destination.clone())
    }

    fn has(&self, origin: &Path) -> bool {
        self.lock().contains_key(origin)
    }

    fn set(&self, origin: PathBuf, destination: Destination, access: Access) {
        self.lock().insert(
            origin,
            Grant {
                destination,
                access,
            },
        );
    }

    fn revoke(&self, origin: &Path) {
        self.lock().remove(origin);
    }

    /// After a save through the grant the destination is a new file (the rename of the write
    /// pipeline) at the same path: the grant follows it only when the link still leads to that
    /// path.
    fn follow_save(&self, origin: &Path, before: &Destination, now: Destination) {
        let mut map = self.lock();
        if let Some(g) = map.get_mut(origin)
            && g.destination == *before
            && now.path == before.path
        {
            g.destination = now;
        }
    }
}

/// What the link says and where it leads, without reading the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    /// Leads to a regular file out of the worktree.
    External,
    /// Points to nothing; the target is never touched (SCU-04).
    Broken,
    /// Leads out of the worktree to a folder or a special file: nothing to open.
    NotAFile,
    /// Leads inside the worktree now; the next scan lists it as a file of the spec.
    Internal,
}

/// A link of the spec folder that C4a left out, as the UI shows it (SCU-01).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExternalLink {
    pub name: String,
    /// The link, relative to the worktree root.
    pub origin: String,
    /// The target as written in the link, if it can be read.
    pub written: Option<String>,
    pub state: LinkState,
    /// Resolved absolute path of the destination; only for `External`.
    pub destination: Option<String>,
    /// Token of the destination shown, sent back with a choice; only for `External`.
    pub token: Option<String>,
    /// What the session allows for this destination.
    pub access: Option<Access>,
    /// A choice was made for another destination: the link was pointed elsewhere (SCU-02).
    pub changed: bool,
    /// Markdown that the editor could open, once editing is allowed.
    pub editable: bool,
}

/// Why `name` is out of the spec, or `None` when it is not an excluded entry of the folder.
fn exclusion(info: &InstanceInfo, name: &str) -> Option<Exclusion> {
    if Path::new(name).components().count() != 1 || name.contains(['/', '\\']) {
        return None;
    }
    quire_core::scan::list(&info.repo_root, &info.path)
        .excluded
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r)
}

fn editable_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") && !lower.ends_with(".jsonl")
}

fn external_err(e: &ExternalError) -> CmdError {
    err(e.code(), e)
}

fn not_excluded(name: &str) -> CmdError {
    err(
        "not_found",
        format!("{name} is not a link out of this spec"),
    )
}

/// The view of the excluded entry `name` of the spec folder of `info`.
fn view(grants: &Grants, info: &InstanceInfo, name: &str) -> Result<ExternalLink, CmdError> {
    let reason = exclusion(info, name).ok_or_else(|| not_excluded(name))?;
    let origin = info.path.join(name);
    let written = scope::link_text(&origin).map(|p| p.display().to_string());
    let mut out = ExternalLink {
        name: name.to_owned(),
        origin: origin
            .strip_prefix(&info.repo_root)
            .unwrap_or(&origin)
            .display()
            .to_string(),
        written,
        state: LinkState::Broken,
        destination: None,
        token: None,
        access: None,
        changed: false,
        editable: editable_name(name),
    };
    if reason == Exclusion::Broken {
        // SCU-04: only the link itself was read.
        out.changed = grants.has(&origin);
        return Ok(out);
    }
    match scope::destination(&info.repo_root, &origin) {
        Ok(d) => {
            out.state = LinkState::External;
            out.access = grants.access(&origin, &d);
            out.changed = out.access.is_none() && grants.has(&origin);
            out.destination = Some(d.path.display().to_string());
            out.token = Some(d.token());
        }
        Err(ExternalError::Broken | ExternalError::Missing) => {}
        Err(ExternalError::NotAFile) => out.state = LinkState::NotAFile,
        Err(ExternalError::NotExternal | ExternalError::Repointed) => {
            out.state = LinkState::Internal;
        }
        Err(e @ ExternalError::Io(_)) => return Err(external_err(&e)),
    }
    if out.state != LinkState::External {
        out.changed = grants.has(&origin);
    }
    Ok(out)
}

/// The bytes of a file of the spec of `info`: a file of the index as always (C4a), or an
/// excluded link out of the worktree when the session allows `need` for the destination it
/// leads to now (SCU-01, SCU-02). `Ok(None)` when an indexed file is gone.
pub(crate) fn read_spec_file(
    grants: &Grants,
    info: &InstanceInfo,
    name: &str,
    need: Access,
) -> Result<Option<Vec<u8>>, CmdError> {
    if info.files.iter().any(|f| f.0 == name) {
        return crate::commands::read_known(info, name);
    }
    let origin = info.path.join(name);
    match exclusion(info, name) {
        None => Err(not_excluded(name)),
        Some(Exclusion::Broken) => Err(err(
            "broken_link",
            format!("{name} points to a missing file"),
        )),
        Some(Exclusion::Outside) => {
            let Some(chosen) = grants.chosen(&origin, need) else {
                return Err(err(
                    if need == Access::Edit && grants.chosen(&origin, Access::Read).is_some() {
                        "edit_external"
                    } else {
                        "outside_worktree"
                    },
                    format!("{name} leads out of the worktree and was not opened"),
                ));
            };
            scope::read_chosen(&info.repo_root, &origin, &chosen)
                .map(Some)
                .map_err(|e| external_err(&e))
        }
    }
}

/// The destination the session allows editing for the excluded `name`, or why not.
pub(crate) fn chosen_for_edit(
    grants: &Grants,
    info: &InstanceInfo,
    name: &str,
) -> Result<(PathBuf, Destination), CmdError> {
    let origin = info.path.join(name);
    match exclusion(info, name) {
        Some(Exclusion::Outside) => {}
        Some(Exclusion::Broken) => {
            return Err(err(
                "write_broken_link",
                format!("{name} points to a missing file"),
            ));
        }
        None => return Err(err("write_refused", format!("{name}: not listed"))),
    }
    if !editable_name(name) {
        return Err(err(
            "write_refused",
            format!("{name}: only Markdown files are editable"),
        ));
    }
    let chosen = grants.chosen(&origin, Access::Edit).ok_or_else(|| {
        err(
            "write_outside_worktree",
            format!("{name} leads out of the worktree and editing it was not allowed"),
        )
    })?;
    Ok((origin, chosen))
}

/// Keeps the grant on the destination after a save through it replaced the file.
pub(crate) fn after_external_save(
    grants: &Grants,
    info: &InstanceInfo,
    origin: &Path,
    before: &Destination,
) {
    if let Ok(now) = scope::destination(&info.repo_root, origin) {
        grants.follow_save(origin, before, now);
    }
}

/// Whether `name` is an excluded entry of the spec of `info` (not a file of the index).
pub(crate) fn is_excluded(info: &InstanceInfo, name: &str) -> bool {
    !info.files.iter().any(|f| f.0 == name) && exclusion(info, name).is_some()
}

/// The link `name` of the spec folder that C4a left out: origin, written target, destination
/// and what the session allows, without reading the destination (SCU-01, SCU-04).
#[tauri::command]
#[specta::specta]
pub async fn external_link(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<ExternalLink, CmdError> {
    let info = instance(&state, instance_id)?;
    view(&state.external, &info, &name)
}

/// The user's choice for one link (SCU-01, SCU-02): open it for reading, or allow editing it
/// (which includes reading). `token` is the destination the user was shown; when the link
/// leads elsewhere now, the choice is refused with `external_changed`.
#[tauri::command]
#[specta::specta]
pub async fn allow_external(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
    access: Access,
    token: String,
) -> Result<ExternalLink, CmdError> {
    let info = instance(&state, instance_id)?;
    allow(&state.external, &info, &name, access, &token)
}

fn allow(
    grants: &Grants,
    info: &InstanceInfo,
    name: &str,
    access: Access,
    token: &str,
) -> Result<ExternalLink, CmdError> {
    match exclusion(info, name) {
        Some(Exclusion::Outside) => {}
        Some(Exclusion::Broken) => {
            return Err(err(
                "broken_link",
                format!("{name} points to a missing file"),
            ));
        }
        None => return Err(not_excluded(name)),
    }
    if access == Access::Edit && !editable_name(name) {
        return Err(err(
            "write_refused",
            format!("{name}: only Markdown files are editable"),
        ));
    }
    let origin = info.path.join(name);
    let now = scope::destination(&info.repo_root, &origin).map_err(|e| match e {
        ExternalError::NotExternal => err(
            "external_changed",
            format!("{name} leads inside the worktree now"),
        ),
        e => external_err(&e),
    })?;
    if now.token() != token {
        return Err(err(
            "external_changed",
            format!("{name} leads to another file than the one shown"),
        ));
    }
    grants.set(origin, now, access);
    view(grants, info, name)
}

/// Closes what was allowed for the link `name`; reading and editing need a new choice.
#[tauri::command]
#[specta::specta]
pub async fn revoke_external(
    state: State<'_, AppState>,
    instance_id: u32,
    name: String,
) -> Result<ExternalLink, CmdError> {
    let info = instance(&state, instance_id)?;
    state.external.revoke(&info.path.join(&name));
    view(&state.external, &info, &name)
}
