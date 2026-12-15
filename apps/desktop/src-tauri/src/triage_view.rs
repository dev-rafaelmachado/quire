//! "Precisa de mim" over IPC (A2b, QUE-01..07): the triage of the workspace (A2a) kept in the
//! state, refreshed after every reconciliation on the scan thread (the engine recomputes only the
//! copies whose files changed), filtered on request and announced with `triage://changed`.
//! Acting on a reason re-resolves its origin in the same copy (R4) before anything is opened,
//! and so does opening a task waiting for something else; comparing the copies of a divergence
//! checks again that both are there and still differ.

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use quire_core::index::ProjectSummary;
use quire_core::model::InstanceKind;
use quire_core::triage::{
    CopyIdentity, CopySource, DivergenceAction, PairResolution, Queue, Resolution, Signal,
    SignalKind, Triage, UnknownCause, Waiting, check_pair, sources_from_index,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_specta::Event;

use crate::commands::{CmdError, ScanPathStatus, err};
use crate::events::ScanPathError;
use crate::state::AppState;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[allow(clippy::cast_precision_loss)]
fn ms(v: i64) -> f64 {
    v as f64
}

fn u(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or_default()
}

// ------------------------------------------------------------------ view types

/// One copy as the queue shows it (QUE-01): where it is and what opens it.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyRef {
    pub identity: CopyIdentity,
    pub instance_id: u32,
    pub spec_id: u32,
    pub path: String,
    pub repo_root: String,
    /// `path` relative to its repository.
    pub rel_path: String,
    pub branch: Option<String>,
    pub kind: InstanceKind,
}

/// One reason, with a stable key to act on it (R4).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueReason {
    pub key: String,
    pub signal: Signal,
    /// Whether "Marcar como visto" clears it (only "changed since seen"); every other reason
    /// can only be skipped from the queue (T32).
    pub cleared_by_seen: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueCopy {
    pub copy: CopyRef,
    pub reasons: Vec<QueueReason>,
}

/// The divergence reason of a group: versions of the spec, each with its copies.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DivergenceView {
    pub versions: Vec<Vec<CopyRef>>,
    /// Two versions: the pair "Comparar cópias" opens; three or more: the author picks.
    pub pair: Option<(CopyRef, CopyRef)>,
    pub at: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueGroupView {
    /// Project key (R3).
    pub project: String,
    pub project_label: String,
    pub project_id: u32,
    /// Spec folder.
    pub spec: String,
    pub spec_id: u32,
    pub issue_key: Option<String>,
    pub title: Option<String>,
    pub weight: u8,
    pub at: Option<f64>,
    pub copies: Vec<QueueCopy>,
    pub divergence: Option<DivergenceView>,
}

/// A `ci` note: waiting for something else (A2a), with a stable key to open it (R4).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WaitingView {
    /// Opened through `triage_resolve`, as the key of a reason.
    pub key: String,
    pub project: String,
    pub project_label: String,
    pub spec: String,
    pub title: Option<String>,
    pub copy: CopyRef,
    pub task: String,
    pub line: u32,
    pub note: Option<String>,
}

/// A copy whose state could not be recognised: neither its tasks nor its summary were read
/// (QUE-06). Only a summary, never a queue row.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UnrecognizedView {
    pub project: String,
    pub project_label: String,
    pub spec: String,
    pub title: Option<String>,
    pub copy: CopyRef,
    pub causes: Vec<UnknownCause>,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOption {
    pub key: String,
    pub label: String,
    /// Groups of the project, before filters.
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KindOption {
    pub kind: SignalKind,
    /// Rows of this kind, before filters.
    pub count: u32,
}

/// Filters of the queue; empty lists mean "all". Project and kind combine by intersection
/// (QUE-03).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueFilter {
    pub projects: Vec<String>,
    pub kinds: Vec<SignalKind>,
}

/// Everything the "Precisa de mim" screen shows (QUE-01, QUE-04, QUE-06).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    /// Bumped on each computation; a response of an older one is stale (QUE-05).
    pub generation: u32,
    pub computed_at: f64,
    /// Specs and projects verified, for the empty state ("nada precisa de você").
    pub specs: u32,
    pub projects_total: u32,
    pub projects: Vec<ProjectOption>,
    pub kinds: Vec<KindOption>,
    /// The configured roots, checked now (QUE-04: inaccessible).
    pub roots: Vec<ScanPathStatus>,
    /// Folders the last scan could not read (QUE-04: partial).
    pub path_errors: Vec<ScanPathError>,
    /// The last reconciliation failed: the queue is of the previous index.
    pub scan_error: Option<CmdError>,
    /// Groups before filters.
    pub total: u32,
    /// The filter this answer was computed for (QUE-05).
    pub filter: QueueFilter,
    pub groups: Vec<QueueGroupView>,
    pub waiting: Vec<WaitingView>,
    pub unrecognized: Vec<UnrecognizedView>,
}

/// The queue changed; the UI asks again.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "triage://changed")]
pub struct TriageChanged {
    pub generation: u32,
}

/// The reason to act on, or the waiting task to open: its copy (R3) and its key.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReasonTarget {
    pub project: String,
    pub spec: String,
    pub copy: String,
    pub key: String,
}

/// Where the reason is now (R4), and the copy to open when found.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReasonResolution {
    pub resolution: Resolution,
    pub spec_id: Option<u32>,
    pub instance_id: Option<u32>,
}

/// Two copies of a spec to compare, picked from its divergence (R3 identities).
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PairTarget {
    pub project: String,
    pub spec: String,
    /// Paths of the two copies (the copy part of the identity).
    pub a: String,
    pub b: String,
}

/// Whether the two copies still differ (R4), and the pair to open when they do.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PairResolutionView {
    pub resolution: PairResolution,
    /// The two copies as the index has them now; only with `diverged`.
    pub pair: Option<(CopyRef, CopyRef)>,
}

// ------------------------------------------------------------------ state

/// The engine and the last computed (unfiltered) view.
#[derive(Debug, Default)]
pub struct TriageState {
    engine: Mutex<Triage>,
    view: Mutex<Option<QueueView>>,
    path_errors: Mutex<Vec<ScanPathError>>,
    generation: AtomicU32,
}

impl TriageState {
    /// Folders the last reconciliation could not read, kept for the next view.
    pub(crate) fn path_errors(&self) -> Vec<ScanPathError> {
        lock(&self.path_errors).clone()
    }

    pub(crate) fn set_path_errors(&self, errors: Vec<ScanPathError>) {
        *lock(&self.path_errors) = errors;
    }
}

/// Key of a reason or of a waiting task: a hash of all it says, stable between computations of
/// the same input.
fn key_of(item: &impl Serialize) -> String {
    let mut h = DefaultHasher::new();
    serde_json::to_string(item).unwrap_or_default().hash(&mut h);
    format!("{:016x}", h.finish())
}

struct Located<'a> {
    project: &'a ProjectSummary,
    spec_id: i64,
    title: Option<String>,
    issue_key: Option<String>,
    copy: CopyRef,
}

fn rel(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
        .to_string_lossy()
        .into_owned()
}

/// A copy of the index as the views show it.
pub(crate) fn copy_ref(
    project: &ProjectSummary,
    spec: &quire_core::index::SpecSummary,
    instance: &quire_core::index::InstanceSummary,
) -> CopyRef {
    let path = instance.path.to_string_lossy().into_owned();
    CopyRef {
        identity: CopyIdentity {
            project: project.key.to_string_lossy().into_owned(),
            spec: spec.folder.clone(),
            copy: path.clone(),
        },
        instance_id: u(instance.id),
        spec_id: u(spec.id),
        path,
        repo_root: instance.repo_root.to_string_lossy().into_owned(),
        rel_path: rel(&instance.path, &instance.repo_root),
        branch: instance.branch.clone(),
        kind: instance.kind,
    }
}

/// Every copy of the index by its path (the copy part of the identity).
fn locate(list: &[ProjectSummary]) -> HashMap<String, Located<'_>> {
    let mut out = HashMap::new();
    for p in list {
        for s in &p.specs {
            let title = s
                .default_instance()
                .and_then(|i| i.title.clone())
                .or_else(|| s.instances.iter().find_map(|i| i.title.clone()));
            for i in &s.instances {
                let copy = copy_ref(p, s, i);
                out.insert(
                    copy.path.clone(),
                    Located {
                        project: p,
                        spec_id: s.id,
                        title: title.clone(),
                        issue_key: s.issue_key.clone(),
                        copy,
                    },
                );
            }
        }
    }
    out
}

/// The unfiltered view of a queue.
fn view_of(queue: &Queue, list: &[ProjectSummary], generation: u32) -> QueueView {
    let at = locate(list);
    let found = |id: &CopyIdentity| at.get(&id.copy).filter(|l| l.copy.identity == *id);
    let mut groups = Vec::new();
    for g in &queue.groups {
        let mut copies = Vec::new();
        let mut head: Option<&Located> = None;
        for c in &g.copies {
            let Some(l) = found(&c.copy) else { continue };
            head.get_or_insert(l);
            copies.push(QueueCopy {
                copy: l.copy.clone(),
                reasons: c
                    .signals
                    .iter()
                    .map(|s| QueueReason {
                        key: key_of(s),
                        signal: s.clone(),
                        cleared_by_seen: s.kind.cleared_by_seen(),
                    })
                    .collect(),
            });
        }
        let divergence = g.divergence.as_ref().and_then(|d| {
            let versions: Vec<Vec<CopyRef>> = d
                .versions
                .iter()
                .map(|v| {
                    v.copies
                        .iter()
                        .filter_map(|c| found(c).map(|l| l.copy.clone()))
                        .collect::<Vec<_>>()
                })
                .filter(|v| !v.is_empty())
                .collect();
            if versions.len() < 2 {
                return None;
            }
            if head.is_none() {
                head = versions.iter().flatten().find_map(|c| found(&c.identity));
            }
            let pair = match &d.action {
                DivergenceAction::Pair { a, b } => found(a)
                    .zip(found(b))
                    .map(|(a, b)| (a.copy.clone(), b.copy.clone())),
                DivergenceAction::Choose => None,
            };
            Some(DivergenceView {
                versions,
                pair,
                at: d.at.map(ms),
            })
        });
        let Some(l) = head else { continue };
        if copies.is_empty() && divergence.is_none() {
            continue;
        }
        groups.push(QueueGroupView {
            project: g.project.clone(),
            project_label: l.project.display_name().to_owned(),
            project_id: u(l.project.id),
            spec: g.spec.clone(),
            spec_id: u(l.spec_id),
            issue_key: l.issue_key.clone(),
            title: l.title.clone(),
            weight: g.weight,
            at: g.at.map(ms),
            copies,
            divergence,
        });
    }
    let waiting = queue
        .waiting
        .iter()
        .filter_map(|w| {
            let l = found(&w.copy)?;
            Some(WaitingView {
                key: key_of(w),
                project: w.copy.project.clone(),
                project_label: l.project.display_name().to_owned(),
                spec: w.copy.spec.clone(),
                title: l.title.clone(),
                copy: l.copy.clone(),
                task: w.task.clone(),
                line: w.line,
                note: w.note.clone(),
            })
        })
        .collect();
    let mut unknown: BTreeMap<&CopyIdentity, Vec<(SignalKind, UnknownCause)>> = BTreeMap::new();
    for x in &queue.unknown {
        unknown.entry(&x.copy).or_default().push((x.kind, x.cause));
    }
    let unrecognized = unknown
        .into_iter()
        .filter(|(_, v)| {
            v.iter().any(|(k, _)| *k == SignalKind::AwaitingReview)
                && v.iter().any(|(k, _)| *k == SignalKind::Blocked)
        })
        .filter_map(|(id, v)| {
            let l = found(id)?;
            let mut causes: Vec<UnknownCause> = v
                .into_iter()
                .filter(|(k, _)| matches!(k, SignalKind::AwaitingReview | SignalKind::Blocked))
                .map(|(_, c)| c)
                .collect();
            causes.sort();
            causes.dedup();
            Some(UnrecognizedView {
                project: id.project.clone(),
                project_label: l.project.display_name().to_owned(),
                spec: id.spec.clone(),
                title: l.title.clone(),
                copy: l.copy.clone(),
                causes,
            })
        })
        .collect();
    let mut projects: BTreeMap<String, ProjectOption> = BTreeMap::new();
    let mut kinds: BTreeMap<SignalKind, u32> = BTreeMap::new();
    for g in &groups {
        projects
            .entry(g.project.clone())
            .or_insert_with(|| ProjectOption {
                key: g.project.clone(),
                label: g.project_label.clone(),
                count: 0,
            })
            .count += 1;
        for c in &g.copies {
            let mut seen: Vec<SignalKind> = c.reasons.iter().map(|r| r.signal.kind).collect();
            seen.sort();
            seen.dedup();
            for k in seen {
                *kinds.entry(k).or_default() += 1;
            }
        }
        if g.divergence.is_some() {
            *kinds.entry(SignalKind::Diverged).or_default() += 1;
        }
    }
    let mut projects: Vec<ProjectOption> = projects.into_values().collect();
    projects.sort_by_key(|p| p.label.to_lowercase());
    QueueView {
        generation,
        computed_at: now_ms(),
        specs: u32::try_from(list.iter().map(|p| p.specs.len()).sum::<usize>()).unwrap_or(u32::MAX),
        projects_total: u32::try_from(list.len()).unwrap_or(u32::MAX),
        projects,
        kinds: kinds
            .into_iter()
            .map(|(kind, count)| KindOption { kind, count })
            .collect(),
        roots: Vec::new(),
        path_errors: Vec::new(),
        scan_error: None,
        total: u32::try_from(groups.len()).unwrap_or(u32::MAX),
        filter: QueueFilter::default(),
        groups,
        waiting,
        unrecognized,
    }
}

/// The view narrowed to `filter`: reasons of the chosen kinds in the chosen projects; a copy
/// left without reasons, or a group without copies, is dropped (QUE-03).
fn filtered(view: &QueueView, filter: &QueueFilter) -> QueueView {
    let project_ok = |p: &str| filter.projects.is_empty() || filter.projects.iter().any(|x| x == p);
    let kind_ok = |k: SignalKind| filter.kinds.is_empty() || filter.kinds.contains(&k);
    let groups = view
        .groups
        .iter()
        .filter(|g| project_ok(&g.project))
        .filter_map(|g| {
            let copies: Vec<QueueCopy> = g
                .copies
                .iter()
                .filter_map(|c| {
                    let reasons: Vec<QueueReason> = c
                        .reasons
                        .iter()
                        .filter(|r| kind_ok(r.signal.kind))
                        .cloned()
                        .collect();
                    (!reasons.is_empty()).then(|| QueueCopy {
                        copy: c.copy.clone(),
                        reasons,
                    })
                })
                .collect();
            let divergence = g
                .divergence
                .clone()
                .filter(|_| kind_ok(SignalKind::Diverged));
            (!copies.is_empty() || divergence.is_some()).then(|| QueueGroupView {
                copies,
                divergence,
                ..g.clone()
            })
        })
        .collect();
    QueueView {
        filter: filter.clone(),
        groups,
        waiting: view
            .waiting
            .iter()
            .filter(|w| project_ok(&w.project))
            .cloned()
            .collect(),
        unrecognized: view
            .unrecognized
            .iter()
            .filter(|w| project_ok(&w.project))
            .cloned()
            .collect(),
        ..view.clone()
    }
}

fn roots(state: &AppState) -> Vec<ScanPathStatus> {
    let paths: Vec<PathBuf> = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .scan_paths
        .clone();
    paths
        .iter()
        .map(|p| ScanPathStatus {
            path: p.display().to_string(),
            error: quire_core::scan::check_scan_path(p)
                .err()
                .map(|e| err(e.code(), e)),
        })
        .collect()
}

/// Every copy of the index with what changed since seen in it (A3c), and the index list.
fn sources_now(state: &AppState) -> Result<(Vec<CopySource>, Vec<ProjectSummary>), CmdError> {
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let (mut sources, list, infos) = {
        let index = state
            .index
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let fail = |e| err("index", e);
        (
            sources_from_index(&index, &config).map_err(fail)?,
            index.list().map_err(fail)?,
            crate::user_state::instance_infos(&index).map_err(fail)?,
        )
    };
    // "Alterada desde o visto" (A3c): the index lock is released before the local state is read.
    if let Some(changed) = crate::user_state::changed_inputs(state, &infos) {
        for source in &mut sources {
            source.changed = Some(changed.get(&source.dir).cloned().unwrap_or_default());
        }
    }
    Ok((sources, list))
}

/// Brings the triage up to date with the index and stores the new view.
fn recompute(state: &AppState, scan_error: Option<CmdError>) -> Result<u32, CmdError> {
    let (sources, list) = sources_now(state)?;
    let queue = lock(&state.triage.engine).refresh(&sources);
    let generation = state.triage.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let mut view = view_of(&queue, &list, generation);
    view.roots = roots(state);
    view.path_errors = lock(&state.triage.path_errors).clone();
    view.scan_error = scan_error;
    *lock(&state.triage.view) = Some(view);
    Ok(generation)
}

/// After a reconciliation (full or of changed folders): refreshes the triage and emits
/// `triage://changed`. `scan_error` is the failure of that reconciliation, if any.
pub(crate) fn after_scan<R: Runtime>(app: &AppHandle<R>, scan_error: Option<CmdError>) {
    let state = app.state::<AppState>();
    if let Ok(generation) = recompute(&state, scan_error) {
        let _ = TriageChanged { generation }.emit(app);
    }
}

/// Something outside a reconciliation moved a reason (a "seen" mark, A3c): recomputes keeping
/// the last reconciliation's failure, and emits `triage://changed`. Nothing before the first
/// triage (the queue is still "loading").
pub(crate) fn refresh<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    let Some(scan_error) = lock(&state.triage.view)
        .as_ref()
        .map(|v| v.scan_error.clone())
    else {
        return;
    };
    if let Ok(generation) = recompute(&state, scan_error) {
        let _ = TriageChanged { generation }.emit(app);
    }
}

/// The configuration changed: everything is recomputed by the scan that follows; until then
/// the queue is "loading".
pub(crate) fn reset<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<AppState>();
    lock(&state.triage.engine).clear();
    *lock(&state.triage.view) = None;
    let generation = state.triage.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = TriageChanged { generation }.emit(app);
}

// ------------------------------------------------------------------ commands

/// The queue narrowed to `filter`; `None` until the first triage after start or after a
/// configuration change (QUE-04: loading).
#[tauri::command]
#[specta::specta]
pub async fn triage_queue(
    state: State<'_, AppState>,
    filter: QueueFilter,
) -> Result<Option<QueueView>, CmdError> {
    Ok(lock(&state.triage.view)
        .as_ref()
        .map(|v| filtered(v, &filter)))
}

/// Acting on a reason (QUE-02, R4): reads its copy again and re-resolves the origin there.
/// `found`/`moved` come with the copy to open; `gone`/`ambiguous` open nothing. Anything but
/// `found` refreshes the queue (and emits): the reason is no longer where the queue says, so
/// the next action needs the key of the read that was just made. Never another copy. The key
/// of a task waiting for something else is resolved the same way: its task, by id, while it
/// still waits.
#[tauri::command]
#[specta::specta]
pub async fn triage_resolve<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    target: ReasonTarget,
) -> Result<ReasonResolution, CmdError> {
    let identity = CopyIdentity {
        project: target.project,
        spec: target.spec,
        copy: target.copy,
    };
    let (sources, list) = sources_now(&state)?;
    let resolution = {
        let mut engine = lock(&state.triage.engine);
        let report = engine.report(&identity);
        let signal: Option<Signal> =
            report.and_then(|r| r.signals.iter().find(|s| key_of(s) == target.key).cloned());
        let waiting: Option<Waiting> =
            report.and_then(|r| r.waiting.iter().find(|w| key_of(w) == target.key).cloned());
        match (signal, waiting) {
            (Some(s), _) => engine.resolve(&sources, &s),
            (None, Some(w)) => engine.resolve_waiting(&sources, &w),
            (None, None) => Resolution::Gone,
        }
    };
    let at = locate(&list);
    let copy = at
        .get(&identity.copy)
        .filter(|l| l.copy.identity == identity);
    let open = matches!(
        resolution,
        Resolution::Found { .. } | Resolution::Moved { .. }
    );
    let out = ReasonResolution {
        spec_id: copy.filter(|_| open).map(|l| l.copy.spec_id),
        instance_id: copy.filter(|_| open).map(|l| l.copy.instance_id),
        resolution,
    };
    if !matches!(out.resolution, Resolution::Found { .. }) {
        refresh(&app);
    }
    Ok(out)
}

/// Comparing two copies of a divergence (QUE-02, R4): reads both again, by identity, and
/// checks that they are still copies of the spec and still differ. `diverged` comes with the
/// pair to open; anything else opens nothing and refreshes the queue (and emits). When the
/// disk is ahead of the index (a copy changed or went away since the last scan), a scan is
/// requested so the queue follows. Never another copy.
#[tauri::command]
#[specta::specta]
pub async fn triage_compare<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    target: PairTarget,
) -> Result<PairResolutionView, CmdError> {
    let identity = |copy: String| CopyIdentity {
        project: target.project.clone(),
        spec: target.spec.clone(),
        copy,
    };
    let (a, b) = (identity(target.a.clone()), identity(target.b.clone()));
    let (sources, list) = sources_now(&state)?;
    let check = check_pair(&sources, &a, &b);
    let at = locate(&list);
    let found = |id: &CopyIdentity| {
        at.get(&id.copy)
            .filter(|l| l.copy.identity == *id)
            .map(|l| l.copy.clone())
    };
    let pair = match &check.resolution {
        PairResolution::Diverged { a, b } => found(a).zip(found(b)),
        _ => None,
    };
    let resolution = match check.resolution {
        PairResolution::Diverged { .. } if pair.is_none() => PairResolution::Gone,
        other => other,
    };
    if check.index_behind {
        let dirs = [&a, &b]
            .into_iter()
            .filter_map(|id| sources.iter().find(|s| s.identity == *id))
            .map(|s| s.dir.clone())
            .collect();
        let _ = crate::live::request_scan(&app, dirs);
    }
    if pair.is_none() {
        refresh(&app);
    }
    Ok(PairResolutionView { resolution, pair })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_kinds_read_back_as_written() {
        let kinds: Vec<SignalKind> =
            serde_json::from_str(r#"["gate-failed","awaiting-review","done-without-gate"]"#)
                .unwrap();
        assert_eq!(
            kinds,
            vec![
                SignalKind::GateFailed,
                SignalKind::AwaitingReview,
                SignalKind::DoneWithoutGate
            ]
        );
    }
}
