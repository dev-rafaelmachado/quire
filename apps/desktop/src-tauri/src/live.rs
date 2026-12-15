//! Keeps the index and the UI in line with the disk: scans requested by the UI or by the
//! file watcher run one at a time, and the watcher follows the repositories in the index.
//!
//! Scheduling is [`ScanQueue`] (C1): the decision to run again or stop is one critical
//! section, so a request that arrives while the worker is leaving is never lost (WAT-01,
//! WAT-02). A round that fails, or a watcher that cannot start, puts its reason in
//! [`WatchStatus::error`]; the next round that succeeds clears it (WAT-03). That includes a
//! watcher that cannot read the repositories from the index: it says so, and a busy index is
//! read again by the automatic retry (T30) instead of leaving the watcher off unexplained.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use quire_core::config::Config;
use quire_core::index::Index;
use quire_core::scope::Refusal;
use quire_core::watch::{self, Plan, Requested, ScanBatch, ScanQueue, SpecWatcher, WatchEvent};
use quire_core::{IndexError, ScanError};
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

use crate::commands::run_scan;
use crate::events::{ScanPathError, SpecChanged, StatusError, WatchStatus};
use crate::state::AppState;

const DEBOUNCE: Duration = Duration::from_millis(150);
/// Waits before the automatic scans that follow a round that found the index busy (T30): the
/// last one repeats until a round gets through, so "tentando de novo" always holds.
#[cfg(not(test))]
const BUSY_RETRY: [Duration; 4] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(60),
];
#[cfg(test)]
const BUSY_RETRY: [Duration; 4] = [
    Duration::from_millis(40),
    Duration::from_millis(40),
    Duration::from_millis(40),
    Duration::from_millis(40),
];
/// Lines kept in the queue's diagnostic log.
const TIMINGS: usize = 64;

#[derive(Default)]
pub struct Live {
    /// Reconciliations run so far (tests: no reload cycle after a save, T19).
    #[cfg(test)]
    pub runs: std::sync::atomic::AtomicUsize,
    queue: ScanQueue,
    watcher: Mutex<Option<(Plan, u64, SpecWatcher)>>,
    pub status: Mutex<WatchStatus>,
    /// WAT-04: time from the watcher's report to `spec://changed`, newest last.
    timings: Mutex<VecDeque<String>>,
    /// Automatic retries after a busy index: rounds busy in a row, and a generation that a
    /// later round bumps so a pending retry knows it is no longer needed (T30).
    busy: Mutex<BusyRetry>,
    /// Tests: makes the next round fail (WAT-03).
    #[cfg(test)]
    fault: Mutex<Option<Fault>>,
    /// Tests: makes the watcher's next read of the index find it busy.
    #[cfg(test)]
    watcher_busy: std::sync::atomic::AtomicBool,
}

#[derive(Default)]
struct BusyRetry {
    streak: usize,
    generation: u64,
}

/// How the next round fails in tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub enum Fault {
    Error,
    /// The index stayed locked by another connection past the busy timeout (T30).
    Busy,
    Panic,
}

impl Live {
    /// A scan round is running or about to run (tests wait on it).
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.queue.busy()
    }

    #[cfg(test)]
    pub fn fail_next_round(&self, fault: Fault) {
        *lock(&self.fault) = Some(fault);
    }

    /// The next round's scan gets through, but the watcher then finds the index locked by
    /// another connection past the busy timeout.
    #[cfg(test)]
    pub fn fail_next_watcher_read(&self) {
        self.watcher_busy
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Requests a reconciliation of the index, with `changed` spec folders to announce. While a
/// round runs, requests are merged into one next round. `at` is when the watcher reported
/// the change (`None` for requests from the UI).
pub fn request_scan<R: Runtime>(app: &AppHandle<R>, changed: Vec<PathBuf>) -> std::io::Result<()> {
    request(app, changed, None)
}

fn request<R: Runtime>(
    app: &AppHandle<R>,
    changed: Vec<PathBuf>,
    at: Option<Instant>,
) -> std::io::Result<()> {
    let state = app.state::<AppState>();
    let Requested::Start(first) = state.live.queue.request(changed, at) else {
        return Ok(());
    };
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("quire-scan".into())
        .spawn(move || work(&worker, first));
    if let Err(e) = spawned {
        state.live.queue.abort();
        return Err(e);
    }
    Ok(())
}

/// Marks the queue idle and shows the failure if the worker ends without finishing its
/// rounds (a panic); pending requests stay for the next one.
struct Unfinished<'a, R: Runtime>(Option<&'a AppHandle<R>>);

impl<R: Runtime> Drop for Unfinished<'_, R> {
    fn drop(&mut self) {
        let Some(app) = self.0 else { return };
        let state = app.state::<AppState>();
        let mut status = lock(&state.live.status).clone();
        status.error = Some(StatusError {
            code: "scan_panicked".to_owned(),
            message: "the scan stopped unexpectedly".to_owned(),
        });
        // Shown before the queue goes idle, so whoever waits for idle sees it.
        publish(app, status);
        state.live.queue.abort();
    }
}

fn work<R: Runtime>(app: &AppHandle<R>, first: ScanBatch) {
    let mut guard = Unfinished(Some(app));
    app.state::<AppState>()
        .live
        .queue
        .drain(first, |batch| round(app, batch));
    guard.0 = None;
}

/// One scan round: reconcile, announce the changed folders, follow the repositories.
fn round<R: Runtime>(app: &AppHandle<R>, batch: ScanBatch) {
    let state = app.state::<AppState>();
    #[cfg(test)]
    state
        .live
        .runs
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    #[cfg(test)]
    let fault = lock(&state.live.fault).take();
    #[cfg(test)]
    if matches!(fault, Some(Fault::Panic)) {
        panic!("injected scan panic (test)");
    }
    let scanned = run_scan(app);
    #[cfg(test)]
    let scanned = match fault {
        Some(Fault::Error) => Err(crate::commands::err(
            "scan_failed",
            "injected scan failure (test)",
        )),
        Some(Fault::Busy) => Err(crate::commands::scan_error(&quire_core::IndexError::Busy(
            "database is locked".to_owned(),
        ))),
        _ => scanned,
    };
    // USR-02: before the triage, so the first queue already counts what was found as seen.
    if scanned.is_ok() {
        crate::user_state::after_scan(app);
    }
    let dirs: Vec<PathBuf> = batch.dirs.into_iter().collect();
    crate::lint_view::after_scan(app, &dirs);
    crate::triage_view::after_scan(app, scanned.as_ref().err().cloned());
    if !dirs.is_empty() {
        let spec_dirs = dirs.iter().map(|d| d.display().to_string()).collect();
        let _ = SpecChanged { spec_dirs }.emit(app);
        if let Some(since) = batch.since {
            let mut log = lock(&state.live.timings);
            if log.len() == TIMINGS {
                log.pop_front();
            }
            log.push_back(format!(
                "watcher -> spec://changed: {:?} ({} folder(s))",
                since.elapsed(),
                dirs.len()
            ));
        }
    }
    // A watcher that could not read the index keeps the one already running, if any, and
    // says why; a busy index is read again by the automatic retry below.
    let (restarted, unread) = match refresh_watcher(app) {
        Ok(restarted) => (restarted, None),
        Err(e) => (None, Some(e)),
    };
    crate::cli_delivery::after_scan(app);
    let mut status = restarted.unwrap_or_else(|| lock(&state.live.status).clone());
    retry_if_busy(
        app,
        matches!(&scanned, Err(e) if e.code == "index_busy")
            || matches!(unread, Some(IndexError::Busy(_))),
    );
    status.error = match (scanned, unread) {
        (Err(e), _) => Some(StatusError {
            code: e.code,
            message: e.message,
        }),
        (Ok(()), Some(e)) => Some(watcher_error(&e)),
        (Ok(()), None) => status
            .fallbacks
            .iter()
            .find(|f| f.code == "watch_start")
            .map(|f| StatusError {
                code: "watch_start".to_owned(),
                message: f.message.clone(),
            }),
    };
    publish(app, status);
}

/// After a round that found the index busy, schedules one more scan after a growing wait
/// (2, 5, 15 s, then every 60 s); any other round cancels a pending one (T30). Without it a
/// quiet workspace would show "busy" until the next file change or a click on rescan.
fn retry_if_busy<R: Runtime>(app: &AppHandle<R>, busy: bool) {
    let state = app.state::<AppState>();
    let mut retry = lock(&state.live.busy);
    retry.generation += 1;
    if !busy {
        retry.streak = 0;
        return;
    }
    let wait = BUSY_RETRY[retry.streak.min(BUSY_RETRY.len() - 1)];
    retry.streak += 1;
    let generation = retry.generation;
    drop(retry);
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("quire-busy-retry".into())
        .spawn(move || {
            std::thread::sleep(wait);
            let state = app.state::<AppState>();
            if lock(&state.live.busy).generation == generation {
                let _ = request(&app, vec![], None);
            }
        });
}

/// Rounds that found the index busy in a row (tests).
#[cfg(test)]
pub fn busy_streak<R: Runtime>(app: &AppHandle<R>) -> usize {
    lock(&app.state::<AppState>().live.busy).streak
}

/// Stores the status and sends `watch://status` when it changed.
fn publish<R: Runtime>(app: &AppHandle<R>, status: WatchStatus) {
    let state = app.state::<AppState>();
    let mut slot = lock(&state.live.status);
    if *slot == status {
        return;
    }
    *slot = status.clone();
    drop(slot);
    let _ = status.emit(app);
}

/// Raw events of the running watcher and the batches made of them, then the queue timings
/// (diagnostics).
#[cfg(test)]
pub fn raw_events<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let state = app.state::<AppState>();
    let mut lines = lock(&state.live.watcher)
        .as_ref()
        .map(|(_, _, w)| w.raw_events())
        .unwrap_or_default();
    lines.extend(timings(app));
    lines
}

/// WAT-04 measurements: watcher report to `spec://changed`, oldest first.
#[cfg(test)]
pub fn timings<R: Runtime>(app: &AppHandle<R>) -> Vec<String> {
    let state = app.state::<AppState>();
    lock(&state.live.timings).iter().cloned().collect()
}

/// Why the watcher could not read the repositories to watch from the index: `index_busy` when
/// another connection kept it locked (the automatic retry reads it again), `watch_start`
/// otherwise.
fn watcher_error(e: &IndexError) -> StatusError {
    StatusError {
        code: match e {
            IndexError::Busy(_) => e.code(),
            _ => "watch_start",
        }
        .to_owned(),
        message: e.to_string(),
    }
}

/// The index as the watcher reads it (tests can make it busy).
fn watched_projects(
    state: &AppState,
) -> Result<Vec<quire_core::index::ProjectSummary>, IndexError> {
    #[cfg(test)]
    if state
        .live
        .watcher_busy
        .swap(false, std::sync::atomic::Ordering::SeqCst)
    {
        return Err(IndexError::Busy("database is locked".to_owned()));
    }
    Index::open(&state.index_path).and_then(|i| i.list())
}

/// The root of the project of a folder the scan refused: what holds its `.specs`. A project with
/// nothing but refused folders is not in the index, and is followed all the same, so the folder
/// put back is seen (ESC-01).
fn refused_root(error: &ScanPathError) -> Option<PathBuf> {
    if !error.code.starts_with("folder_") {
        return None;
    }
    Path::new(&error.path)
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == ".specs"))?
        .parent()
        .map(Path::to_path_buf)
}

/// Roots of `before` that the scan no longer finds because they became links: the scan does not
/// follow them, and they stay in the status while they are below a scan path.
fn swapped_roots(before: &Plan, found: &[PathBuf], config: &Config) -> Vec<PathBuf> {
    let scanned: Vec<PathBuf> = config
        .scan_paths
        .iter()
        .filter_map(|p| p.canonicalize().ok())
        .collect();
    let known = before.targets.iter().filter(|t| !t.recursive);
    let gone: Vec<PathBuf> = known
        .map(|t| &t.path)
        .chain(before.refused.iter().map(|(path, _)| path))
        .filter(|r| !found.contains(r) && scanned.iter().any(|s| r.starts_with(s)))
        .cloned()
        .collect();
    let refused = watch::plan(&gone, config).refused;
    gone.into_iter()
        .filter(|root| refused.iter().any(|(path, _)| path == root))
        .collect()
}

/// Watches the repositories currently in the index; restarts only when the plan changes, or when
/// the running watcher refused a folder as it started. Every round looks at where each folder
/// leads again (ESC-01). Returns the new status when it restarted, and the error when it could
/// not read the index (the running watcher, if any, stays).
fn refresh_watcher<R: Runtime>(app: &AppHandle<R>) -> Result<Option<WatchStatus>, IndexError> {
    let state = app.state::<AppState>();
    let config = state
        .config
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut roots: Vec<PathBuf> = watched_projects(&state)?
        .iter()
        .flat_map(|p| {
            p.specs
                .iter()
                .flat_map(|s| s.instances.iter().map(|i| i.repo_root.clone()))
        })
        .chain(state.triage.path_errors().iter().filter_map(refused_root))
        .collect();
    let mut slot = lock(&state.live.watcher);
    if let Some((before, ..)) = slot.as_ref() {
        roots.extend(swapped_roots(before, &roots, &config));
    }
    let plan = watch::plan(&roots, &config);
    if slot.as_ref().is_some_and(|(p, ms, w)| {
        *p == plan && *ms == config.poll_interval_ms && w.status.refused.is_empty()
    }) {
        return Ok(None);
    }
    *slot = None; // stop the old watcher before starting the new one
    let handle = app.clone();
    let interval = Duration::from_millis(config.poll_interval_ms);
    let started = SpecWatcher::start(&plan.targets, interval, DEBOUNCE, move |events| {
        let at = Instant::now();
        let dirs = events
            .into_iter()
            .filter_map(|e| match e {
                WatchEvent::SpecChanged(d) => Some(d),
                WatchEvent::ListChanged(_) => None,
            })
            .collect();
        let _ = request(&handle, dirs, Some(at));
    });
    let refused = |at_start: &[(PathBuf, Refusal)]| {
        plan.refused
            .iter()
            .chain(at_start)
            .map(|(path, why)| {
                let error = ScanError::Refused {
                    path: path.clone(),
                    why: *why,
                };
                ScanPathError {
                    path: path.display().to_string(),
                    code: error.code().to_owned(),
                    message: error.to_string(),
                }
            })
            .collect()
    };
    let status = match &started {
        Ok(w) => WatchStatus {
            repos: u32::try_from(w.status.repos).unwrap_or(u32::MAX),
            native: u32::try_from(w.status.native).unwrap_or(u32::MAX),
            polled: u32::try_from(w.status.polled).unwrap_or(u32::MAX),
            poll_interval_ms: u32::try_from(config.poll_interval_ms).unwrap_or(u32::MAX),
            fallbacks: w
                .status
                .fallbacks
                .iter()
                .map(|(p, m)| ScanPathError {
                    path: p.display().to_string(),
                    code: "watch_fallback".to_owned(),
                    message: m.clone(),
                })
                .collect(),
            refused: refused(&w.status.refused),
            error: None,
        },
        Err(e) => WatchStatus {
            fallbacks: vec![ScanPathError {
                path: String::new(),
                code: "watch_start".to_owned(),
                message: e.to_string(),
            }],
            refused: refused(&[]),
            ..WatchStatus::default()
        },
    };
    if let Ok(w) = started {
        *slot = Some((plan, config.poll_interval_ms, w));
    }
    Ok(Some(status))
}
