//! "Retomar de onde parei" over IPC (A2c, RES-01..06): the recents of `navigation.json` found
//! again in the index by identity (R3), what opens with the app, and the visits that move them.
//! The rules live in `quire_core::userstate::resume`; nothing here opens a copy by itself.

use std::path::{Path, PathBuf};

use quire_core::index::ProjectSummary;
use quire_core::userstate::Recent;
use quire_core::userstate::resume::{self, Found, Whereabouts};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Runtime, State};

use crate::commands::{CmdError, OnOpenView, err};
use crate::state::AppState;
use crate::triage_view::{CopyRef, copy_ref};

/// A copy found in the index, with what the card shows of its spec.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResumeCopy {
    pub copy: CopyRef,
    pub title: Option<String>,
    pub issue_key: Option<String>,
}

/// Where a recent is now.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum ResumeTarget {
    Available {
        found: Box<ResumeCopy>,
    },
    /// "Não está mais disponível" (RES-04): only copies of the same spec in the same project,
    /// for the reader to choose.
    Gone {
        alternatives: Vec<ResumeCopy>,
    },
}

/// One recent spec (RES-01).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResumeItem {
    /// Project key (git common dir), spec folder and copy path: the identity kept (R3).
    pub project: String,
    pub spec: String,
    pub copy: String,
    /// Name shown for the project: its alias or name, or the folder of its key once gone.
    pub project_name: String,
    /// Tab last shown; none for the first file.
    pub file: Option<String>,
    pub at: f64,
    pub target: ResumeTarget,
}

/// The home screen's "Continuar" (RES-01) and what opens with the app (RES-02).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResumeView {
    /// Most recent first, at most `config.recents`; recents outside the scan paths are left out
    /// (RES-05). Empty after the state is forgotten (RES-06).
    pub items: Vec<ResumeItem>,
    pub on_open: OnOpenView,
}

#[allow(clippy::cast_precision_loss)]
fn ms(v: i64) -> f64 {
    v as f64
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn resume_copy(f: Found<'_>) -> ResumeCopy {
    ResumeCopy {
        copy: copy_ref(f.project, f.spec, f.instance),
        title: f
            .instance
            .title
            .clone()
            .or_else(|| f.spec.default_instance().and_then(|i| i.title.clone())),
        issue_key: f.spec.issue_key.clone(),
    }
}

/// `<repo>/.git` names the project by its repository folder.
fn name_of_key(key: &str) -> String {
    let path = Path::new(key);
    let dir = if path.file_name().is_some_and(|n| n == ".git") {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    dir.file_name()
        .map_or_else(|| key.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// The recents as the home screen shows them: hidden ones left out, then the first `shown`.
pub(crate) fn items(
    recents: &[Recent],
    list: &[ProjectSummary],
    roots: &[PathBuf],
    shown: usize,
) -> Vec<ResumeItem> {
    recents
        .iter()
        .filter_map(|r| {
            let (project_name, target) = match resume::locate(r, list, roots) {
                Whereabouts::Hidden => return None,
                Whereabouts::Available(f) => (
                    f.project.display_name().to_owned(),
                    ResumeTarget::Available {
                        found: Box::new(resume_copy(f)),
                    },
                ),
                Whereabouts::Gone {
                    project,
                    alternatives,
                } => (
                    project
                        .map_or_else(|| name_of_key(&r.project), |p| p.display_name().to_owned()),
                    ResumeTarget::Gone {
                        alternatives: alternatives.into_iter().map(resume_copy).collect(),
                    },
                ),
            };
            Some(ResumeItem {
                project: r.project.clone(),
                spec: r.spec.clone(),
                copy: r.copy.clone(),
                project_name,
                file: r.file.clone(),
                at: ms(r.at),
                target,
            })
        })
        .take(shown)
        .collect()
}

fn list_now(state: &AppState) -> Result<Vec<ProjectSummary>, CmdError> {
    state
        .index
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .list()
        .map_err(|e| err("index", e))
}

/// "Continuar" and the recents (RES-01), found by identity in the index now (RES-03).
#[tauri::command]
#[specta::specta]
pub async fn get_resume(state: State<'_, AppState>) -> Result<ResumeView, CmdError> {
    let (roots, shown, on_open) = {
        let config = state
            .config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let roots: Vec<PathBuf> = config
            .scan_paths
            .iter()
            .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
            .collect();
        (
            roots,
            usize::try_from(config.recents).unwrap_or(usize::MAX),
            config.on_open,
        )
    };
    let list = list_now(&state)?;
    let recents = state.user_state.navigation().recents;
    Ok(ResumeView {
        items: items(&recents, &list, &roots, shown),
        on_open: on_open.into(),
    })
}

/// The reader is on `file` of the copy `instance_id`: it becomes the first recent, by identity
/// (RES-03). Nothing is written when it already was. A copy the index no longer has is ignored.
#[tauri::command]
#[specta::specta]
pub async fn record_visit<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    instance_id: u32,
    file: Option<String>,
) -> Result<(), CmdError> {
    let list = list_now(&state)?;
    let Some(recent) = resume::recent_for(&list, i64::from(instance_id), file, now_ms()) else {
        return Ok(());
    };
    let result = state
        .user_state
        .change_navigation(|nav| resume::visit(&mut nav.recents, recent));
    crate::user_state::report(&app, &state, result)
}

/// "Remover dos recentes": the reader's choice for a recent that is no longer there (RES-04).
#[tauri::command]
#[specta::specta]
pub async fn forget_recent<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    project: String,
    spec: String,
) -> Result<(), CmdError> {
    let result = state
        .user_state
        .change_navigation(|nav| resume::remove(&mut nav.recents, &project, &spec));
    crate::user_state::report(&app, &state, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gone_project_is_named_by_its_repository_folder() {
        assert_eq!(
            name_of_key("/home/dev/acme/acme_billing/.git"),
            "acme_billing"
        );
        assert_eq!(name_of_key("/home/dev/acme/acme_portal"), "acme_portal");
    }

    #[test]
    fn res_01_only_the_number_asked_for_is_shown_after_the_hidden_ones() {
        let recent = |n: usize, copy: &str| Recent {
            project: "/home/dev/acme/acme_billing/.git".into(),
            spec: format!("acme-{n}"),
            copy: copy.into(),
            file: None,
            at: 0,
        };
        let mut recents: Vec<Recent> = (0..12)
            .map(|n| {
                recent(
                    n,
                    &format!("/home/dev/acme/acme_billing/.specs/features/acme-{n}"),
                )
            })
            .collect();
        recents.insert(0, recent(99, "/home/dev/elsewhere/acme-99"));
        let roots = [PathBuf::from("/home/dev/acme")];
        let shown = items(&recents, &[], &roots, 8);
        assert_eq!(shown.len(), 8);
        assert_eq!(shown[0].spec, "acme-0");
        assert_eq!(shown[0].project_name, "acme_billing");
        assert!(
            matches!(&shown[0].target, ResumeTarget::Gone { alternatives } if alternatives.is_empty())
        );
        assert!(items(&[], &[], &roots, 8).is_empty());
    }
}
