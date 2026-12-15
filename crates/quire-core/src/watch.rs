//! File watching for spec folders (TD-05, WAT-01..04).
//!
//! Only `<repo>/.specs` (recursive) and `<repo>` (non-recursive, to see `.specs` appear or the
//! worktree disappear) are watched, never the whole scan path: `node_modules`, `target` and
//! `.git` would exhaust inotify watches (spike T3).
//!
//! Raw events only say *where* to look; what is reported comes from the disk. After the
//! debounce, each repository root touched by the burst is compared with its previous
//! snapshot (the spec folders under `.specs/features` and the length and modification time
//! of their files): folders that appeared or disappeared give a [`WatchEvent::ListChanged`],
//! files that changed give a [`WatchEvent::SpecChanged`], and a burst that changed nothing
//! gives nothing. This makes the result the same on every OS, whatever the event kinds: a
//! save through a temporary file and a rename is one `SpecChanged` both on Linux (inotify
//! `rename`) and on Windows (remove and create in the directory, plus directory "modified"
//! events), and files created together with their folder are seen even when the OS never
//! reports them (spike T3: 0/20 on inotify).
//!
//! Polling is used where the OS delivers no events: network and WSL mounts on Linux
//! (`/proc/self/mountinfo`), UNC and `\\wsl$` paths on Windows, a `[watch]` override in
//! `config.toml`, or a native watch that fails to start.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use notify::{
    Config as NotifyConfig, Event, EventKind, PollWatcher, RecommendedWatcher, RecursiveMode,
    Watcher,
};

use crate::config::{Config, WatchMode};
use crate::error::WatchError;
use crate::scope::{self, Dir, Kind, Refusal, Scope, ScopeError};

/// What changed, after grouping raw events.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum WatchEvent {
    /// The files of `<repo>/.specs/features/<folder>` changed (content, time, added, removed),
    /// or the folder itself appeared or disappeared.
    SpecChanged(PathBuf),
    /// Spec folders may have appeared or disappeared under this repository root.
    ListChanged(PathBuf),
}

/// One path to watch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchTarget {
    pub path: PathBuf,
    pub recursive: bool,
    pub poll: bool,
    /// Why polling was chosen, for the status bar.
    pub reason: Option<String>,
}

/// What the watcher ended up doing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchStatus {
    pub repos: usize,
    pub native: usize,
    pub polled: usize,
    /// Native watches that failed and fell back to polling: (path, reason). The path is the one
    /// of the target, and the reason names no other (ESC-03).
    pub fallbacks: Vec<(PathBuf, String)>,
    /// Targets that led out of their project, or nowhere, when the watch started. They are not
    /// watched, and nothing is said of where they lead (ESC-01, ESC-03).
    pub refused: Vec<(PathBuf, Refusal)>,
}

/// What [`plan`] decided for a set of repository roots.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub targets: Vec<WatchTarget>,
    /// Folders left out because they lead out of their project or nowhere, by their own paths,
    /// with the reason for the status bar (ESC-01, ESC-03).
    pub refused: Vec<(PathBuf, Refusal)>,
}

/// Filesystem types that do not deliver change events to a local watcher.
pub fn fs_needs_polling(fstype: &str) -> bool {
    matches!(
        fstype,
        "9p" | "v9fs" | "drvfs" | "cifs" | "smb3" | "smbfs" | "nfs" | "nfs4" | "afs"
    ) || fstype.starts_with("fuse")
}

/// Windows paths without events: `\\wsl$\…`, `\\wsl.localhost\…` and any UNC share.
pub fn windows_path_needs_polling(path: &str) -> bool {
    let p = path.replace('/', "\\").to_ascii_lowercase();
    if let Some(rest) = p.strip_prefix(r"\\?\") {
        return rest.starts_with(r"unc\");
    }
    p.starts_with(r"\\")
}

/// Filesystem type of the mount holding `path` (Linux), from `/proc/self/mountinfo`.
pub fn mount_fstype(path: &Path) -> Option<String> {
    let info = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let mut best: Option<(usize, String)> = None;
    for line in info.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let (Some(mount), Some(sep)) = (fields.get(4), fields.iter().position(|f| *f == "-"))
        else {
            continue;
        };
        let mount = mount.replace("\\040", " ");
        let Some(fstype) = fields.get(sep + 1) else {
            continue;
        };
        if path.starts_with(&mount) && best.as_ref().is_none_or(|(len, _)| mount.len() > *len) {
            best = Some((mount.len(), (*fstype).to_owned()));
        }
    }
    best.map(|(_, t)| t)
}

/// Resolves the watch mode of `path`: config override, else detection. Returns the reason
/// when polling.
pub fn decide(path: &Path, config: &Config) -> (bool, Option<String>) {
    match config.watch_mode_for(path) {
        WatchMode::Native => (false, None),
        WatchMode::Poll => (true, Some("config".into())),
        WatchMode::Auto => {
            let text = path.to_string_lossy();
            if cfg!(windows) && windows_path_needs_polling(&text) {
                return (true, Some("unc".into()));
            }
            match mount_fstype(path) {
                Some(t) if fs_needs_polling(&t) => (true, Some(t)),
                _ => (false, None),
            }
        }
    }
}

/// Targets for a set of repository roots (those that hold `.specs`).
///
/// Links are not followed by the watchers. `.specs`, or its `features`, as a link to another
/// folder of the same project is watched where it really is; one that leads out of the project
/// is not watched, and neither is a root that became a link: they are in [`Plan::refused`], for
/// the status bar (ESC-01).
pub fn plan(repo_roots: &[PathBuf], config: &Config) -> Plan {
    let mut roots: Vec<&PathBuf> = repo_roots.iter().collect();
    roots.sort();
    roots.dedup();
    let mut out = Plan::default();
    for root in roots {
        if let Some(why) = root_refusal(root) {
            out.refused.push((root.clone(), why));
            continue;
        }
        let (poll, reason) = decide(root, config);
        out.targets.push(WatchTarget {
            path: root.clone(),
            recursive: false,
            poll,
            reason: reason.clone(),
        });
        let mut watched: Vec<PathBuf> = Vec::new();
        for asked in [root.join(".specs"), root.join(".specs").join("features")] {
            let real = match scope::check(root, &asked) {
                Scope::Inside(real) => real,
                Scope::Missing => continue,
                refused => {
                    let why = match refused {
                        Scope::Broken => Refusal::Broken,
                        _ => Refusal::Outside,
                    };
                    out.refused.push((asked, why));
                    // What is under it is not looked at.
                    break;
                }
            };
            let link = std::fs::symlink_metadata(&asked).is_ok_and(|m| m.is_symlink());
            if !real.is_dir() || (!watched.is_empty() && !link) {
                continue;
            }
            let path = if link { real } else { asked };
            if !watched.iter().any(|w| path.starts_with(w)) {
                watched.push(path.clone());
                out.targets.push(WatchTarget {
                    path,
                    recursive: true,
                    poll,
                    reason: reason.clone(),
                });
            }
        }
    }
    out
}

/// Why a repository root is neither watched nor read. The index stores a root with every link
/// resolved, so one that resolves to another path now was swapped, or is below a folder that was.
/// `None` for a root that is where it was, and for one that is gone.
fn root_refusal(root: &Path) -> Option<Refusal> {
    match root.canonicalize() {
        Ok(real) if comparable(&real) == comparable(root) => None,
        Ok(_) => Some(Refusal::Outside),
        Err(_) if std::fs::symlink_metadata(root).is_ok_and(|m| m.is_symlink()) => {
            Some(Refusal::Broken)
        }
        Err(_) => None,
    }
}

/// Form of a path used to match event paths with watched roots: without the Windows verbatim
/// prefix (`\\?\`, `\\?\UNC\`), with `/` separators, without a trailing separator, and
/// case-insensitive on Windows. Notify reports paths in the form of the watched path on some
/// platforms and in the plain form on others; this makes both match.
pub fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    };
    let mut out = text.replace('\\', "/");
    while out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    if cfg!(windows) {
        out = out.to_lowercase();
    }
    out
}

/// Whether `path` is `root` or inside it (both from [`comparable`]).
fn within(path: &str, root: &str) -> bool {
    path == root
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/') || root.ends_with('/'))
}

/// Editor and tool leftovers that never make a folder a spec nor a file part of it: hidden
/// files (`.spec.md.tmp`, `.spec.md.swp`) and backups (`spec.md~`).
fn transient(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with('~')
        || name.ends_with(".tmp")
        || name.ends_with(".swp")
        || name.ends_with(".swx")
}

/// Length and modification time of the files directly in one spec folder.
pub type FolderState = BTreeMap<String, (u64, Option<SystemTime>)>;

/// What a repository root holds under `.specs/features`: spec folders (those with at least
/// one non-transient file) and the state of their files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RootState {
    pub specs: BTreeMap<String, FolderState>,
    /// Folders that lead out of the project or could not be opened, by their own names (`""` is
    /// `features`, or the root, as a whole). Nothing about what they hold is read (ESC-01); they are kept so
    /// that one that appears, or goes away, brings a new scan and its message.
    pub refused: BTreeSet<String>,
}

/// Reads the state of a repository root from disk; a missing root or `.specs` is empty. Folders
/// are listed through [`Dir`], so one that leads out of the project gives no name, size or time,
/// and neither does a root that became a link.
pub fn snapshot(root: &Path) -> RootState {
    let mut out = RootState::default();
    if root_refusal(root).is_some() {
        out.refused.insert(String::new());
        return out;
    }
    let listed =
        Dir::open(root, &root.join(".specs").join("features")).and_then(|d| Ok((d.entries()?, d)));
    let (entries, features) = match listed {
        Ok(found) => found,
        Err(e) => {
            if !matches!(e, ScopeError::Missing) {
                out.refused.insert(String::new());
            }
            return out;
        }
    };
    for (name, kind) in entries {
        let Ok(folder) = name.clone().into_string() else {
            continue;
        };
        match kind {
            Kind::Folder => {}
            Kind::Link if features.check(&name) == Scope::Outside => {
                out.refused.insert(folder);
                continue;
            }
            Kind::File | Kind::Link | Kind::Special => continue,
        }
        let listed = features.child(&name).and_then(|d| Ok((d.entries()?, d)));
        let (entries, dir) = match listed {
            Ok(found) => found,
            Err(e) => {
                if !matches!(e, ScopeError::Missing) {
                    out.refused.insert(folder);
                }
                continue;
            }
        };
        let mut files = FolderState::new();
        for (name, _) in entries {
            if name.to_str().is_none_or(transient) {
                continue;
            }
            if let Some(stat) = dir.stat_file(&name) {
                files.insert(
                    name.to_string_lossy().into_owned(),
                    (stat.len, stat.modified),
                );
            }
        }
        if !files.is_empty() {
            out.specs.insert(folder, files);
        }
    }
    out
}

/// What changed in `root` between two states.
pub fn diff(root: &Path, old: &RootState, new: &RootState) -> Vec<WatchEvent> {
    let dir = |name: &str| root.join(".specs").join("features").join(name);
    let mut out = Vec::new();
    let before: BTreeSet<&String> = old.specs.keys().collect();
    let after: BTreeSet<&String> = new.specs.keys().collect();
    if before != after || old.refused != new.refused {
        out.push(WatchEvent::ListChanged(root.to_path_buf()));
        out.extend(
            before
                .symmetric_difference(&after)
                .map(|name| WatchEvent::SpecChanged(dir(name))),
        );
    }
    for (name, files) in &new.specs {
        if old.specs.get(name).is_some_and(|prev| prev != files) {
            out.push(WatchEvent::SpecChanged(dir(name)));
        }
    }
    out.sort();
    out
}

fn relevant(kind: &EventKind) -> bool {
    !matches!(kind, EventKind::Access(_))
}

/// Why the system refused a watch, without the paths `notify` adds to its errors: the folder it
/// stopped at can be one of another place (see [`SpecWatcher::start`]), and the reason goes to
/// the status bar (ESC-03).
fn reason(e: notify::Error) -> String {
    notify::Error::new(e.kind).to_string()
}

/// Recent raw events and the batches made of them, for the messages of tests that fail. An event
/// can carry a name of a folder outside the project (see [`SpecWatcher::start`]), so only a build
/// with debug assertions keeps them: in the app that is distributed the log is empty and nothing
/// is ever written to it. Not `cfg(test)`, because the tests of the desktop app read it too.
#[derive(Clone, Default)]
struct RawLog {
    #[cfg(debug_assertions)]
    lines: std::sync::Arc<Mutex<std::collections::VecDeque<String>>>,
}

#[cfg(debug_assertions)]
impl RawLog {
    /// How many lines are kept.
    const KEPT: usize = 200;

    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::VecDeque<String>> {
        self.lines
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn add(&self, line: impl FnOnce() -> String) {
        let mut lines = self.lock();
        if lines.len() == Self::KEPT {
            lines.pop_front();
        }
        lines.push_back(line());
    }

    fn lines(&self) -> Vec<String> {
        self.lock().iter().cloned().collect()
    }
}

#[cfg(not(debug_assertions))]
impl RawLog {
    fn add(&self, _: impl FnOnce() -> String) {}

    fn lines(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Running watchers; dropping it stops watching.
pub struct SpecWatcher {
    _native: Option<RecommendedWatcher>,
    _poll: Option<PollWatcher>,
    pub status: WatchStatus,
    raw: RawLog,
}

impl std::fmt::Debug for SpecWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpecWatcher")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl SpecWatcher {
    /// The last raw events received (kind and paths) and the batches reported from them,
    /// oldest first, for the messages of tests that fail. Always empty in a release build, which
    /// keeps none of it.
    pub fn raw_events(&self) -> Vec<String> {
        self.raw.lines()
    }

    /// Starts watching. `on_events` runs on a background thread with debounced, deduplicated
    /// events, at most `debounce` after the last raw event of a burst (capped at 1 s).
    pub fn start(
        targets: &[WatchTarget],
        poll_interval: Duration,
        debounce: Duration,
        on_events: impl Fn(Vec<WatchEvent>) + Send + 'static,
    ) -> Result<Self, WatchError> {
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let roots: Vec<PathBuf> = targets
            .iter()
            .filter(|t| !t.recursive)
            .map(|t| t.path.clone())
            .collect();
        let mut status = WatchStatus::default();
        // The state to compare against is read before watching starts, so a change made
        // right after `start` returns is never part of it.
        let states: Vec<Root> = roots
            .iter()
            .map(|r| Root {
                path: r.clone(),
                key: comparable(r),
                state: snapshot(r),
            })
            .collect();
        let raw = RawLog::default();

        // A watch of a folder starts by its path. Where that leads is checked before and after,
        // and a watch that leads out of the project is taken back. Were the folder swapped and
        // put back in between, the watch would bring events of another folder: `notify` takes a
        // path, not an open folder, so this window cannot be closed here. Nothing those events
        // say gets out: they only tell which project to look at, `snapshot` then reads that
        // project alone (ESC-01), and the reason of a failure is kept without its paths.
        let refusal = |t: &WatchTarget| -> Option<Refusal> {
            if !t.recursive {
                return root_refusal(&t.path);
            }
            // The project it belongs to: the innermost root that holds it.
            let root = roots
                .iter()
                .filter(|r| t.path.starts_with(r))
                .max_by_key(|r| r.as_os_str().len());
            let Some(root) = root.filter(|r| root_refusal(r).is_none()) else {
                return Some(Refusal::Outside);
            };
            match scope::check(root, &t.path) {
                // One that is gone is the OS watcher's to report.
                Scope::Inside(_) | Scope::Missing => None,
                Scope::Outside => Some(Refusal::Outside),
                Scope::Broken => Some(Refusal::Broken),
            }
        };
        let cfg = NotifyConfig::default().with_follow_symlinks(false);
        let mut native =
            RecommendedWatcher::new(tx.clone(), cfg).map_err(|e| WatchError::Start(reason(e)))?;
        let mut to_poll: Vec<&WatchTarget> = Vec::new();
        for t in targets {
            if let Some(why) = refusal(t) {
                status.refused.push((t.path.clone(), why));
                continue;
            }
            if t.poll {
                to_poll.push(t);
                continue;
            }
            let mode = if t.recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            scope::between_hook(&t.path, 0);
            let started = native.watch(&t.path, mode);
            scope::between_hook(&t.path, 1);
            match (refusal(t), started) {
                // A start that failed can have left a part of the folder watched.
                (Some(why), _) => {
                    let _ = native.unwatch(&t.path);
                    status.refused.push((t.path.clone(), why));
                }
                (None, Ok(())) => status.native += 1,
                (None, Err(e)) => {
                    status.fallbacks.push((t.path.clone(), reason(e)));
                    to_poll.push(t);
                }
            }
        }
        let poll = if to_poll.is_empty() {
            None
        } else {
            let cfg = cfg.with_poll_interval(poll_interval);
            let mut p =
                PollWatcher::new(tx.clone(), cfg).map_err(|e| WatchError::Start(reason(e)))?;
            for t in to_poll {
                let mode = if t.recursive {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                scope::between_hook(&t.path, 0);
                let started = p.watch(&t.path, mode);
                scope::between_hook(&t.path, 1);
                if started.is_ok() {
                    match refusal(t) {
                        Some(why) => {
                            let _ = p.unwatch(&t.path);
                            status.refused.push((t.path.clone(), why));
                        }
                        None => status.polled += 1,
                    }
                }
            }
            Some(p)
        };
        drop(tx);
        status.repos = roots
            .iter()
            .filter(|r| !status.refused.iter().any(|(p, _)| p == *r))
            .count();

        std::thread::Builder::new()
            .name("quire-watch".into())
            .spawn({
                let raw = raw.clone();
                move || debounce_loop(&rx, states, debounce, &raw, &on_events)
            })
            .map_err(|e| WatchError::Start(e.to_string()))?;
        Ok(Self {
            _native: Some(native),
            _poll: poll,
            status,
            raw,
        })
    }
}

/// A watched repository root and its last known state.
struct Root {
    path: PathBuf,
    key: String,
    state: RootState,
}

/// Roots touched by one raw event: those that contain one of its paths, or are inside one
/// (a parent removed). An error, a rescan request or an event without paths touches all.
fn touched(event: &notify::Result<Event>, roots: &[Root], out: &mut BTreeSet<usize>) {
    let paths = match event {
        Ok(ev) if !relevant(&ev.kind) => return,
        Ok(ev) if !ev.paths.is_empty() && !ev.need_rescan() => &ev.paths,
        _ => {
            out.extend(0..roots.len());
            return;
        }
    };
    for p in paths {
        let p = comparable(p);
        for (i, r) in roots.iter().enumerate() {
            if within(&p, &r.key) || within(&r.key, &p) {
                out.insert(i);
            }
        }
    }
}

fn describe(event: &notify::Result<Event>) -> String {
    match event {
        Ok(ev) => {
            let paths: Vec<String> = ev.paths.iter().map(|p| p.display().to_string()).collect();
            format!("{:?} {}", ev.kind, paths.join(" | "))
        }
        Err(e) => format!("error: {e}"),
    }
}

fn debounce_loop(
    rx: &mpsc::Receiver<notify::Result<Event>>,
    mut roots: Vec<Root>,
    debounce: Duration,
    raw: &RawLog,
    on_events: &impl Fn(Vec<WatchEvent>),
) {
    let max_wait = Duration::from_secs(1);
    loop {
        // Wait for the first event of a burst. Access events (including the reads made by
        // `snapshot` itself) never start one and are not logged.
        let first = loop {
            match rx.recv() {
                Ok(Ok(ev)) if !relevant(&ev.kind) => {}
                Ok(e) => break e,
                Err(_) => return,
            }
        };
        let mut hit: BTreeSet<usize> = BTreeSet::new();
        let mut add = |e: notify::Result<Event>| {
            if e.as_ref().is_ok_and(|ev| !relevant(&ev.kind)) {
                return;
            }
            raw.add(|| describe(&e));
            touched(&e, &roots, &mut hit);
        };
        add(first);
        let start = Instant::now();
        let mut open = true;
        loop {
            let left = max_wait.saturating_sub(start.elapsed()).min(debounce);
            match rx.recv_timeout(left) {
                Ok(e) => add(e),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    open = false;
                    break;
                }
            }
            if start.elapsed() >= max_wait {
                break;
            }
        }
        // Compare the touched roots with their last state; report only real changes.
        let mut events: BTreeSet<WatchEvent> = BTreeSet::new();
        for i in hit {
            if let Some(root) = roots.get_mut(i) {
                let now = snapshot(&root.path);
                events.extend(diff(&root.path, &root.state, &now));
                root.state = now;
            }
        }
        let events: Vec<WatchEvent> = events.into_iter().collect();
        raw.add(|| format!("=> {events:?}"));
        if !events.is_empty() {
            on_events(events);
        }
        if !open {
            return;
        }
    }
}

// ------------------------------------------------------------------ scan queue (C1)

/// Work for one scan round: the spec folders reported changed since the previous round and
/// when the oldest of those reports arrived (WAT-04 measures from there).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanBatch {
    pub dirs: BTreeSet<PathBuf>,
    pub since: Option<Instant>,
}

/// Answer to [`ScanQueue::request`].
#[derive(Debug, PartialEq, Eq)]
pub enum Requested {
    /// No scan was running: the caller starts a worker with this batch.
    Start(ScanBatch),
    /// A scan is running; it picks the request up when it finishes its round.
    Queued,
}

/// Answer to [`ScanQueue::finish`].
#[derive(Debug, PartialEq, Eq)]
pub enum Finished {
    /// Requests arrived during the round: run again with them.
    Again(ScanBatch),
    /// Nothing is pending; the queue is idle and the worker must stop.
    Idle,
}

#[derive(Debug, Default)]
struct QueueState {
    running: bool,
    rerun: bool,
    batch: ScanBatch,
}

/// One scan at a time, with requests made meanwhile merged into a single next round.
///
/// The decision "run again or go idle" and the end of `running` happen in one critical
/// section ([`ScanQueue::finish`]), so a request can never land between them and be lost
/// (WAT-01, WAT-02). Before C1 the worker read `rerun` under one lock and cleared `running`
/// under another; a request in between saw `running` and only set `rerun`, which nobody read.
#[derive(Debug, Default)]
pub struct ScanQueue {
    state: Mutex<QueueState>,
}

impl ScanQueue {
    fn lock(&self) -> std::sync::MutexGuard<'_, QueueState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Adds `dirs` (reported at `at`, if they come from the watcher) to the pending work.
    pub fn request(
        &self,
        dirs: impl IntoIterator<Item = PathBuf>,
        at: Option<Instant>,
    ) -> Requested {
        let mut q = self.lock();
        q.batch.dirs.extend(dirs);
        q.batch.since = match (q.batch.since, at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        if q.running {
            q.rerun = true;
            return Requested::Queued;
        }
        q.running = true;
        q.rerun = false;
        Requested::Start(std::mem::take(&mut q.batch))
    }

    /// Ends a round: either hands over the work that arrived meanwhile or goes idle.
    pub fn finish(&self) -> Finished {
        let mut q = self.lock();
        if q.rerun {
            q.rerun = false;
            Finished::Again(std::mem::take(&mut q.batch))
        } else {
            q.running = false;
            Finished::Idle
        }
    }

    /// The worker stopped without [`ScanQueue::finish`] (a panic, or it could not start).
    /// Pending work stays for the next request.
    pub fn abort(&self) {
        let mut q = self.lock();
        q.running = false;
        q.rerun = false;
    }

    /// A worker is running.
    pub fn busy(&self) -> bool {
        self.lock().running
    }

    /// Runs rounds until the queue is idle: `scan` gets each batch, from `first` on.
    pub fn drain(&self, first: ScanBatch, scan: impl FnMut(ScanBatch)) {
        self.drain_with(first, scan, |_| {});
    }

    /// [`ScanQueue::drain`] with a hook right after each [`ScanQueue::finish`], so a test can
    /// place a request on the other side of the decision.
    pub fn drain_with(
        &self,
        first: ScanBatch,
        mut scan: impl FnMut(ScanBatch),
        mut after_finish: impl FnMut(&Finished),
    ) {
        let mut batch = first;
        loop {
            scan(batch);
            let next = self.finish();
            after_finish(&next);
            match next {
                Finished::Again(b) => batch = b,
                Finished::Idle => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    fn batch(dirs: &[&str]) -> ScanBatch {
        ScanBatch {
            dirs: dirs.iter().map(|d| p(d)).collect(),
            since: None,
        }
    }

    /// WAT-01: the worker has just decided to stop (no request pending) when a request
    /// arrives. The request must be served: it gets `Start`, because the decision and the
    /// end of `running` are one step. With the pre-C1 worker (decision under one lock,
    /// `running` cleared later under another) this request got `Queued` and was lost.
    #[test]
    fn a_request_right_after_the_worker_decides_to_stop_is_served() {
        let queue = Arc::new(ScanQueue::default());
        let gate = Arc::new(std::sync::Barrier::new(2));
        let Requested::Start(first) = queue.request([p("/r/.specs/features/a")], None) else {
            panic!("an idle queue starts a worker");
        };
        let worker = {
            let (queue, gate) = (Arc::clone(&queue), Arc::clone(&gate));
            std::thread::spawn(move || {
                let mut scanned = Vec::new();
                queue.drain_with(
                    first,
                    |b| scanned.push(b),
                    |next| {
                        if *next == Finished::Idle {
                            gate.wait(); // decided to stop
                            gate.wait(); // the request below is in
                        }
                    },
                );
                scanned
            })
        };
        gate.wait();
        let answer = queue.request([p("/r/.specs/features/b")], None);
        gate.wait();
        let scanned = worker.join().unwrap();
        assert_eq!(scanned, vec![batch(&["/r/.specs/features/a"])]);
        assert_eq!(
            answer,
            Requested::Start(batch(&["/r/.specs/features/b"])),
            "the request must start a new round, not wait for a worker that is leaving"
        );
        assert!(queue.busy(), "the caller now owns the round it was given");
    }

    /// WAT-01: a request made while a round runs is picked up by that worker, merged with
    /// every other request of the same round.
    #[test]
    fn requests_during_a_round_run_once_more_together() {
        let queue = Arc::new(ScanQueue::default());
        let gate = Arc::new(std::sync::Barrier::new(2));
        let Requested::Start(first) = queue.request([], None) else {
            panic!("an idle queue starts a worker");
        };
        let worker = {
            let (queue, gate) = (Arc::clone(&queue), Arc::clone(&gate));
            std::thread::spawn(move || {
                let mut scanned = Vec::new();
                queue.drain(first, |b| {
                    if scanned.is_empty() {
                        gate.wait(); // the round started
                        gate.wait(); // the requests below are in
                    }
                    scanned.push(b);
                });
                scanned
            })
        };
        gate.wait();
        assert_eq!(queue.request([p("/r/a")], None), Requested::Queued);
        assert_eq!(
            queue.request([p("/r/b"), p("/r/a")], None),
            Requested::Queued
        );
        gate.wait();
        let scanned = worker.join().unwrap();
        assert_eq!(scanned, vec![batch(&[]), batch(&["/r/a", "/r/b"])]);
        assert!(!queue.busy());
    }

    #[test]
    fn the_oldest_event_time_is_kept_and_abort_keeps_pending_work() {
        let queue = ScanQueue::default();
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(5);
        assert!(matches!(queue.request([], None), Requested::Start(_)));
        assert_eq!(queue.request([p("/r/a")], Some(t1)), Requested::Queued);
        assert_eq!(queue.request([], Some(t0)), Requested::Queued);
        queue.abort();
        assert!(!queue.busy());
        assert_eq!(
            queue.request([], None),
            Requested::Start(ScanBatch {
                dirs: [p("/r/a")].into(),
                since: Some(t0),
            })
        );
        assert_eq!(queue.finish(), Finished::Idle);
    }

    #[test]
    fn paths_compare_without_verbatim_prefix_or_separator_style() {
        assert_eq!(comparable(&p(r"\\?\C:\r\a\")), comparable(&p("C:/r/a")));
        assert_eq!(comparable(&p(r"\\?\UNC\srv\share\r")), "//srv/share/r");
        assert_eq!(comparable(&p("/r/a/")), "/r/a");
        assert!(within("/r/a/.specs/x", "/r/a"));
        assert!(within("/r/a", "/r/a"));
        assert!(!within("/r/ab", "/r/a"));
        assert!(within("/r/a", "/"));
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn state_changes_decide_the_events() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("r");
        let features = root.join(".specs/features");
        let x = features.join("x");
        write(&x.join("spec.md"), "# x\n");
        let mut state = snapshot(&root);
        let mut step = |f: &dyn Fn()| {
            f();
            let now = snapshot(&root);
            let events = diff(&root, &state, &now);
            state = now;
            events
        };

        // Nothing changed for real: no events (a file outside, a hidden or backup file).
        assert!(step(&|| write(&root.join("README.md"), "noise\n")).is_empty());
        assert!(step(&|| write(&root.join(".specs/STATE.md"), "s\n")).is_empty());
        assert!(step(&|| write(&x.join(".spec.md.swp"), "swap\n")).is_empty());
        // Atomic save: temporary file renamed over the original is one content change.
        let events = step(&|| {
            write(&x.join(".spec.md.tmp"), "# x\n\nsaved\n");
            std::fs::rename(x.join(".spec.md.tmp"), x.join("spec.md")).unwrap();
        });
        assert_eq!(events, [WatchEvent::SpecChanged(x.clone())]);
        // A new file in a spec is a change of that spec, not of the list.
        let events = step(&|| write(&x.join("tasks.md"), "- [ ] T1: a\n"));
        assert_eq!(events, [WatchEvent::SpecChanged(x.clone())]);
        // A folder with a file is a new spec; an empty folder is not one yet.
        assert!(step(&|| std::fs::create_dir(features.join("empty")).unwrap()).is_empty());
        let y = features.join("y");
        let events = step(&|| write(&y.join("spec.md"), "# y\n"));
        assert_eq!(
            events,
            [
                WatchEvent::SpecChanged(y.clone()),
                WatchEvent::ListChanged(root.clone())
            ]
        );
        // Removing a spec folder, then the whole root (worktree removed).
        let events = step(&|| std::fs::remove_dir_all(&y).unwrap());
        assert_eq!(
            events,
            [
                WatchEvent::SpecChanged(y.clone()),
                WatchEvent::ListChanged(root.clone())
            ]
        );
        let events = step(&|| std::fs::remove_dir_all(&root).unwrap());
        assert_eq!(
            events,
            [
                WatchEvent::SpecChanged(x.clone()),
                WatchEvent::ListChanged(root.clone())
            ]
        );
    }

    #[test]
    fn polling_detection_rules() {
        for t in ["9p", "drvfs", "cifs", "nfs4", "fuse.sshfs"] {
            assert!(fs_needs_polling(t), "{t}");
        }
        for t in ["ext4", "btrfs", "xfs", "tmpfs", "ntfs3"] {
            assert!(!fs_needs_polling(t), "{t}");
        }
        assert!(windows_path_needs_polling(r"\\wsl$\Ubuntu\home\dev"));
        assert!(windows_path_needs_polling(r"\\wsl.localhost\Ubuntu\home"));
        assert!(windows_path_needs_polling(r"\\server\share\repo"));
        assert!(windows_path_needs_polling(r"\\?\UNC\server\share"));
        assert!(!windows_path_needs_polling(r"\\?\C:\repos"));
        assert!(!windows_path_needs_polling(r"C:\repos"));
    }

    /// WAT-04: time from a write to the debounced callback, measured apart for native events
    /// and for polling. Polling must answer within one interval plus the debounce (no
    /// regression); native events within the debounce plus scheduling.
    #[test]
    fn native_and_polled_latencies_are_measured_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let debounce = Duration::from_millis(150);
        let interval = Duration::from_millis(400);
        // notify's PollWatcher compares write times in whole seconds: each version gets its
        // own second, so an edit is newer than the last one polled even within one second.
        let base = SystemTime::now() + Duration::from_secs(60);
        let save = |path: &Path, text: &str, second: u64| {
            write(path, text);
            std::fs::File::options()
                .write(true)
                .open(path)
                .and_then(|f| f.set_modified(base + Duration::from_secs(second)))
                .unwrap();
        };
        let measure = |name: &str, poll: bool| -> Vec<Duration> {
            let root = tmp.path().canonicalize().unwrap().join(name);
            let spec = root.join(".specs/features/x/spec.md");
            save(&spec, "# x\n", 0);
            let targets = [
                WatchTarget {
                    path: root.clone(),
                    recursive: false,
                    poll,
                    reason: None,
                },
                WatchTarget {
                    path: root.join(".specs"),
                    recursive: true,
                    poll,
                    reason: None,
                },
            ];
            let (tx, rx) = mpsc::channel();
            let watcher = SpecWatcher::start(&targets, interval, debounce, move |events| {
                let _ = tx.send((Instant::now(), events));
            })
            .unwrap();
            assert_eq!(watcher.status.polled > 0, poll);
            // Each edit is made right after the previous callback, so the edits land at
            // different points of the polling cycle.
            (1..=4)
                .map(|n| {
                    let wrote = Instant::now();
                    save(&spec, &format!("# x\n\nedit {n}\n"), n);
                    let (at, events) =
                        rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| {
                            panic!("no event ({name}):\n{}", watcher.raw_events().join("\n"))
                        });
                    assert_eq!(
                        events,
                        [WatchEvent::SpecChanged(root.join(".specs/features/x"))]
                    );
                    at - wrote
                })
                .collect()
        };
        let native = measure("native", false);
        let polled = measure("polled", true);
        eprintln!(
            "WAT-04: write -> watcher callback: native {native:?}; polling {polled:?} \
             (interval {interval:?}, debounce {debounce:?})"
        );
        for d in &native {
            assert!(*d < Duration::from_secs(1), "native {native:?}");
        }
        for d in &polled {
            assert!(
                *d < interval + debounce + Duration::from_secs(1),
                "polled {polled:?}"
            );
        }
    }

    /// A name that exists only in the folder outside.
    const SENTINEL: &str = "sentinel-9f3c";

    /// `work` with the spec `acme-1`, and the folder `away` laid out as a `.specs`, whose spec is
    /// [`SENTINEL`]. Both resolved.
    fn project_and_outside(tmp: &Path) -> (PathBuf, PathBuf) {
        let base = tmp.canonicalize().unwrap();
        let (work, away) = (base.join("work"), base.join("away"));
        write(&work.join(".specs/features/acme-1/spec.md"), "# a\n");
        write(
            &away.join("features").join(SENTINEL).join("spec.md"),
            "# s\n",
        );
        (work, away)
    }

    /// The window of a watch that starts by path: the folder leads to `away` while the watch
    /// starts, and is itself again before the second check.
    fn swapped_while_the_watch_starts(at: &Path, away: &Path) -> scope::swap_hook::Installed {
        let (at, away) = (at.to_owned(), away.to_owned());
        let turns = std::cell::Cell::new(0);
        scope::swap_hook::install(move |path, n| {
            if path != at || turns.get() != n {
                return;
            }
            turns.set(n + 1);
            if n == 0 {
                return scope::folder_link::swap(&away, &at);
            }
            #[cfg(unix)]
            std::fs::remove_file(&at).unwrap();
            #[cfg(windows)]
            std::fs::remove_dir(&at).unwrap();
            let mut aside = at.clone().into_os_string();
            aside.push("-before");
            std::fs::rename(aside, &at).unwrap();
        })
    }

    /// ESC-01, ESC-03: the limit of a watch by path. The folder outside is observed, the two
    /// checks see nothing, and still no name of it gets out: its events only make the project be
    /// read again, and that reading lists the project alone.
    #[test]
    fn esc_01_a_folder_observed_in_the_window_gives_no_name_to_any_output() {
        for poll in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let (work, away) = project_and_outside(tmp.path());
            let mut plan = plan(std::slice::from_ref(&work), &Config::default());
            plan.targets.iter_mut().for_each(|t| t.poll = poll);
            let hook = swapped_while_the_watch_starts(&work.join(".specs"), &away);
            let (tx, rx) = mpsc::channel();
            let ms = Duration::from_millis;
            let w = SpecWatcher::start(&plan.targets, ms(200), ms(100), move |events| {
                let _ = tx.send(events);
            })
            .unwrap();
            drop(hook);
            assert!(!work.join(".specs-before").exists(), "put back");
            // Neither check saw it: this is the window that remains.
            assert!(w.status.refused.is_empty(), "{:?}", w.status);
            assert_eq!(w.status.native + w.status.polled, 2, "{:?}", w.status);

            // The swap itself is over for the watcher before the files change. The time of each
            // file is ahead, because the polling compares whole seconds.
            std::thread::sleep(ms(600));
            let edit = |path: PathBuf| {
                write(&path, "# edited\n");
                std::fs::File::options()
                    .write(true)
                    .open(path)
                    .and_then(|f| f.set_modified(SystemTime::now() + Duration::from_secs(60)))
                    .unwrap();
            };
            edit(work.join(".specs/features/acme-1/spec.md"));
            let outside = away.join("features").join(SENTINEL);
            edit(outside.join("spec.md"));
            edit(outside.join(format!("{SENTINEL}.md")));
            std::fs::rename(&outside, away.join(format!("{SENTINEL}-moved"))).unwrap();

            let mut events = rx
                .recv_timeout(Duration::from_secs(10))
                .unwrap_or_else(|_| panic!("poll {poll}:\n{}", w.raw_events().join("\n")));
            while let Ok(more) = rx.recv_timeout(ms(500)) {
                events.extend(more);
            }
            events.dedup();
            let acme = work.join(".specs/features/acme-1");
            assert_eq!(events, [WatchEvent::SpecChanged(acme)], "poll {poll}");
            let raw = w.raw_events().join("\n");
            if cfg!(debug_assertions) {
                assert!(raw.contains(SENTINEL), "poll {poll}: not observed\n{raw}");
            } else {
                assert!(raw.is_empty(), "a release build keeps no raw event");
            }
            let found = crate::scan::specs_in(&work, &crate::scan::generic_filter);
            let out = format!(
                "{w:?} {:?} {events:?} {:?} {found:?}",
                w.status,
                snapshot(&work)
            );
            assert!(out.contains("acme-1"), "{out}");
            assert!(!out.contains(SENTINEL) && !out.contains("away"), "{out}");
        }
    }

    /// ESC-03: the system refuses a folder in the middle of the one outside, and the error it
    /// gives names that folder. The reason kept for the status bar does not.
    #[cfg(target_os = "linux")]
    #[test]
    fn esc_03_the_reason_of_a_fallback_names_no_folder_outside() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (work, away) = project_and_outside(tmp.path());
        let locked = away.join("features").join(SENTINEL);
        let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m));
        mode(0).unwrap();
        let root = std::fs::read_dir(&locked).is_ok();
        let plan = plan(std::slice::from_ref(&work), &Config::default());
        let specs = work.join(".specs");
        let hook = swapped_while_the_watch_starts(&specs, &away);
        let long = Duration::from_secs(60);
        let w = SpecWatcher::start(&plan.targets, long, long, |_| {}).unwrap();
        drop(hook);
        mode(0o755).unwrap();
        if root {
            return; // the system refuses nothing to root
        }
        let [(path, why)] = &w.status.fallbacks[..] else {
            panic!("one fallback: {:?}", w.status);
        };
        assert_eq!(*path, specs);
        assert!(why.contains("denied"), "{why}");
        let out = format!("{w:?}");
        assert!(!out.contains(SENTINEL) && !out.contains("away"), "{out}");
    }

    #[test]
    fn plan_watches_roots_and_specs_with_config_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(a.join(".specs")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let text = format!("[watch.paths]\n'{}' = 'poll'\n", b.display());
        let config = Config::parse(&text).unwrap();
        let Plan { targets, refused } = plan(&[b.clone(), a.clone(), a.clone()], &config);
        assert!(refused.is_empty());
        let summary: Vec<(PathBuf, bool, bool)> = targets
            .iter()
            .map(|t| (t.path.clone(), t.recursive, t.poll))
            .collect();
        assert_eq!(
            summary,
            [
                (a.clone(), false, false),
                (a.join(".specs"), true, false),
                (b.clone(), false, true)
            ]
        );
        assert_eq!(targets[2].reason.as_deref(), Some("config"));
    }
}
