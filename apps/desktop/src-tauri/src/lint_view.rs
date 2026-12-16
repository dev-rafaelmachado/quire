//! Structure lint over IPC (LNT-04, LNT-05, LNT-08): problems of one copy of a spec, counts for
//! the badges, and `lint://changed` after each reconciliation. The lint runs on the scan thread,
//! after the index is updated and without holding the index lock: the whole workspace on a full
//! scan (spike T8: 300 specs in ~140 ms), only the changed folders afterwards.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use quire_core::lint::{self, Levels, LintWarning, Problem, Severity, SpecInput};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_specta::Event;

use crate::commands::{CmdError, err};
use crate::state::AppState;

/// Errors and warnings of one copy; information does not count (LNT-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LintCount {
    pub instance_id: u32,
    pub spec_id: u32,
    pub errors: u32,
    pub warnings: u32,
}

/// A file the lint read, and the version it read (LED-03).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LintedFile {
    /// File name in the spec folder, as in [`Problem::file`].
    pub name: String,
    /// The same token `open_for_edit` and `save_file` give for these bytes.
    pub fingerprint: String,
}

/// Problems of one copy, and the `config.toml` entries the lint ignored for it.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LintReport {
    pub problems: Vec<Problem>,
    pub warnings: Vec<LintWarning>,
    /// The files the problems were found in. The editor places the marks only on the version it
    /// has open, and says when the result is of another one.
    pub files: Vec<LintedFile>,
    /// Errors and warnings among `problems` (LNT-04), counted here so the status strip, the badge
    /// and the panel show the same number.
    pub error_count: u32,
    pub warning_count: u32,
}

/// The lint of these copies changed; the UI asks again (LNT-05).
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "lint://changed")]
pub struct LintChanged {
    pub instance_ids: Vec<u32>,
}

/// Last counts per instance.
#[derive(Debug, Default)]
pub struct LintCache(Mutex<HashMap<i64, LintCount>>);

impl LintCache {
    fn lock(&self) -> MutexGuard<'_, HashMap<i64, LintCount>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn u(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// What the lint needs about one copy, taken from the index and released before linting.
struct Target {
    id: i64,
    spec_id: i64,
    path: PathBuf,
    repo_root: PathBuf,
    project: String,
    folder: String,
}

fn lint_target(state: &AppState, t: &Target) -> LintReport {
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let preset = config.preset_for(&t.project);
    let (levels, warnings) = Levels::resolve(&config, &t.project, &preset.name, &t.folder);
    let input = SpecInput::read(&t.path, &t.repo_root);
    let problems = lint::lint(&input, preset, &levels);
    let c = count(t, &problems);
    LintReport {
        problems,
        warnings,
        files: input
            .versions
            .iter()
            .map(|(name, version)| LintedFile {
                name: name.clone(),
                fingerprint: version.token(),
            })
            .collect(),
        error_count: c.errors,
        warning_count: c.warnings,
    }
}

fn count(t: &Target, problems: &[Problem]) -> LintCount {
    let n = |s: Severity| {
        u32::try_from(problems.iter().filter(|p| p.severity == s).count()).unwrap_or(u32::MAX)
    };
    LintCount {
        instance_id: u(t.id),
        spec_id: u(t.spec_id),
        errors: n(Severity::Error),
        warnings: n(Severity::Warning),
    }
}

fn targets(state: &AppState) -> Result<Vec<Target>, CmdError> {
    let index = state
        .index
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut out = Vec::new();
    for p in index.list().map_err(|e| err("index", e))? {
        for s in &p.specs {
            for i in &s.instances {
                out.push(Target {
                    id: i.id,
                    spec_id: s.id,
                    path: i.path.clone(),
                    repo_root: i.repo_root.clone(),
                    project: p.name.clone(),
                    folder: s.folder.clone(),
                });
            }
        }
    }
    Ok(out)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// After a reconciliation: lints every copy (`changed` empty: a full scan) or the copies in the
/// changed folders, refreshes the counts and emits `lint://changed` with them.
pub(crate) fn after_scan<R: Runtime>(app: &AppHandle<R>, changed: &[PathBuf]) {
    let state = app.state::<AppState>();
    let Ok(all) = targets(&state) else { return };
    let live: std::collections::HashSet<i64> = all.iter().map(|t| t.id).collect();
    let chosen: Vec<&Target> = if changed.is_empty() {
        all.iter().collect()
    } else {
        all.iter()
            .filter(|t| changed.iter().any(|d| same_dir(d, &t.path)))
            .collect()
    };
    let counts: Vec<LintCount> = chosen
        .iter()
        .map(|t| count(t, &lint_target(&state, t).problems))
        .collect();
    {
        let mut cache = state.lint.lock();
        cache.retain(|id, _| live.contains(id));
        for c in &counts {
            cache.insert(i64::from(c.instance_id), *c);
        }
    }
    if !counts.is_empty() {
        let _ = LintChanged {
            instance_ids: counts.iter().map(|c| c.instance_id).collect(),
        }
        .emit(app);
    }
}

/// Problems of one copy, read from disk now (LNT-04); also refreshes its count.
#[tauri::command]
#[specta::specta]
pub async fn lint_spec(
    state: State<'_, AppState>,
    instance_id: u32,
) -> Result<LintReport, CmdError> {
    let info = crate::commands::instance(&state, instance_id)?;
    let target = Target {
        id: info.id,
        spec_id: info.spec_id,
        folder: info
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: info.path,
        repo_root: info.repo_root,
        project: info.project_name,
    };
    let report = lint_target(&state, &target);
    state
        .lint
        .lock()
        .insert(target.id, count(&target, &report.problems));
    Ok(report)
}

/// Error and warning counts of every copy linted so far (LNT-04).
#[tauri::command]
#[specta::specta]
pub async fn lint_summary(state: State<'_, AppState>) -> Result<Vec<LintCount>, CmdError> {
    let mut v: Vec<LintCount> = state.lint.lock().values().copied().collect();
    v.sort_by_key(|c| c.instance_id);
    Ok(v)
}
