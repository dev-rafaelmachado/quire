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
//! `config.toml`, or a native watch that fails to start. There the snapshot is simply taken
//! again every interval, by Quire and not by `notify`, whose polling opens the folder by its path
//! each time: one that became a link to outside after the start would be listed, over and over.
//! The snapshot opens nothing through a link (see [`snapshot`]), so no cycle lists a folder out of
//! the project. A native watch is still `notify`'s and starts by path: what is left there is said
//! in [`SpecWatcher::start`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use notify::{
    Config as NotifyConfig, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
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

/// The root, when it is still the one of the index, which stores it with every link resolved: one
/// that resolves to another path now was swapped, or is below a folder that was.
fn resolved_root(root: &Path) -> Result<PathBuf, ScopeError> {
    match root.canonicalize() {
        Ok(real) if comparable(&real) == comparable(root) => Ok(real),
        Ok(_) => Err(ScopeError::Outside),
        Err(_) if std::fs::symlink_metadata(root).is_ok_and(|m| m.is_symlink()) => {
            Err(ScopeError::Broken)
        }
        Err(_) => Err(ScopeError::Missing),
    }
}

/// Why a repository root is neither watched nor read. `None` for a root that is where it was, and
/// for one that is gone.
fn root_refusal(root: &Path) -> Option<Refusal> {
    resolved_root(root).err()?.refusal()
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
    /// `features`, or the root, as a whole). Nothing about what they hold is read (ESC-01); they
    /// are kept so that one that appears, or goes away, brings a new scan and its message.
    pub refused: BTreeSet<String>,
}

/// Reads the state of a repository root from disk; a missing root or `.specs` is empty. Folders
/// are listed through [`Dir`], so one that leads out of the project gives no name, size or time,
/// and neither does a root that became a link.
///
/// The root is resolved once, and what is opened is proven to be at that path with no link on the
/// way, so a root (or a folder above it) swapped for a link at any moment is refused, never taken
/// for the root. A root removed and made again is an ordinary folder at the same path, and is read.
pub fn snapshot(root: &Path) -> RootState {
    let mut out = RootState::default();
    let listed = resolved_root(root)
        .and_then(|real| Dir::open_in(&real, &root.join(".specs").join("features")))
        .and_then(|d| Ok((d.entries()?, d)));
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
    lines: Arc<Mutex<std::collections::VecDeque<String>>>,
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
    _native: RecommendedWatcher,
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
    /// events, at most `debounce` after the last raw event of a burst (capped at 1 s). The roots
    /// that are polled are read every `poll_interval`, counted from the end of the last reading,
    /// on a thread of their own: a slow network folder does not hold back the events of the others.
    pub fn start(
        targets: &[WatchTarget],
        poll_interval: Duration,
        debounce: Duration,
        on_events: impl Fn(Vec<WatchEvent>) + Send + 'static,
    ) -> Result<Self, WatchError> {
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
        // The project a target belongs to: the innermost root that holds it.
        let owner = |t: &WatchTarget| {
            (0..roots.len())
                .filter(|i| t.path.starts_with(&roots[*i]))
                .max_by_key(|i| roots[*i].as_os_str().len())
        };

        // A native watch starts by the path of the folder. Where that leads is checked before and
        // after, and a watch that leads out of the project is taken back. Were the folder swapped
        // and put back in between, the watch would bring events of another folder: `notify` takes
        // a path, not an open folder, so this window cannot be closed here. Nothing those events
        // say gets out: they only tell which project to look at, `snapshot` then reads that
        // project alone (ESC-01), and the reason of a failure is kept without its paths.
        let refusal = |t: &WatchTarget| -> Option<Refusal> {
            if !t.recursive {
                return root_refusal(&t.path);
            }
            let root = owner(t).map(|i| &roots[i]);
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
        // Both loops hear every event, and each looks only at its own roots.
        let (to_native, native_events) = mpsc::channel();
        let (to_polled, polled_events) = mpsc::channel();
        let log = raw.clone();
        let on_raw = move |event: notify::Result<Event>| {
            // The reads made by `snapshot` itself are events too.
            if event.as_ref().is_ok_and(|ev| !relevant(&ev.kind)) {
                return;
            }
            log.add(|| describe(&event));
            let event = Arc::new(event);
            for tx in [&to_native, &to_polled] {
                let _ = tx.send(Arc::clone(&event));
            }
        };
        let cfg = NotifyConfig::default().with_follow_symlinks(false);
        let mut native =
            RecommendedWatcher::new(on_raw, cfg).map_err(|e| WatchError::Start(reason(e)))?;
        let mut polled: BTreeSet<usize> = BTreeSet::new();
        for t in targets {
            if let Some(why) = refusal(t) {
                status.refused.push((t.path.clone(), why));
                continue;
            }
            let mode = if t.recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            scope::between_hook(&t.path, 0);
            let started = (!t.poll).then(|| native.watch(&t.path, mode));
            scope::between_hook(&t.path, 1);
            if let Some(why) = refusal(t) {
                // A start that failed can have left a part of the folder watched.
                if started.is_some() {
                    let _ = native.unwatch(&t.path);
                }
                status.refused.push((t.path.clone(), why));
                continue;
            }
            match started {
                Some(Ok(())) => {
                    status.native += 1;
                    continue;
                }
                Some(Err(e)) => status.fallbacks.push((t.path.clone(), reason(e))),
                None => {}
            }
            status.polled += 1;
            polled.extend(owner(t));
        }
        status.repos = roots
            .iter()
            .filter(|r| !status.refused.iter().any(|(p, _)| p == *r))
            .count();

        let (polled, watched): (Vec<_>, Vec<_>) = states
            .into_iter()
            .enumerate()
            .partition(|(i, _)| polled.contains(i));
        let on_events = Arc::new(Mutex::new(on_events));
        for (roots, events, cycle) in [
            (watched, native_events, None),
            (polled, polled_events, Some(poll_interval)),
        ] {
            if roots.is_empty() {
                continue;
            }
            let roots = roots.into_iter().map(|(_, root)| root).collect();
            let (raw, on_events) = (raw.clone(), Arc::clone(&on_events));
            let report = move |batch| {
                on_events
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)(batch);
            };
            std::thread::Builder::new()
                .name("quire-watch".into())
                .spawn(move || watch_loop(&events, roots, cycle, debounce, &raw, &report))
                .map_err(|e| WatchError::Start(e.to_string()))?;
        }
        Ok(Self {
            _native: native,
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

/// Reads the roots the events are about and, with a `cycle`, all of them every time it passes.
/// Ends when the sender of the events is dropped, without waiting for the cycle.
fn watch_loop(
    rx: &mpsc::Receiver<Arc<notify::Result<Event>>>,
    mut roots: Vec<Root>,
    cycle: Option<Duration>,
    debounce: Duration,
    raw: &RawLog,
    on_events: &impl Fn(Vec<WatchEvent>),
) {
    let max_wait = Duration::from_secs(1);
    let mut next = cycle.map(|c| Instant::now() + c);
    loop {
        // Wait for the first event of a burst, or for the cycle.
        let first = match next {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
        };
        if matches!(first, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        let mut hit: BTreeSet<usize> = BTreeSet::new();
        let mut open = true;
        if let Ok(first) = &first {
            touched(first, &roots, &mut hit);
        }
        // An event about no root of this loop is no burst.
        if !hit.is_empty() {
            let start = Instant::now();
            loop {
                let left = max_wait.saturating_sub(start.elapsed()).min(debounce);
                match rx.recv_timeout(left) {
                    Ok(e) => touched(&e, &roots, &mut hit),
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
        }
        // Looked at after every burst too, so events that never stop do not put the cycle off.
        let due = next.is_some_and(|at| at <= Instant::now());
        if due {
            hit.extend(0..roots.len());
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
        if !events.is_empty() {
            let events: Vec<WatchEvent> = events.into_iter().collect();
            raw.add(|| format!("=> {events:?}"));
            on_events(events);
        }
        if !open {
            return;
        }
        // Counted from here, so cycles slower than the interval never pile up.
        if due {
            next = cycle.map(|c| Instant::now() + c);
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
        // Each version gets its own second, so an edit is newer than the last one polled whatever
        // the precision of the file system.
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
            // file is ahead, so the edit shows whatever the precision of the file system.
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
            if poll {
                // Nothing is observed there: the cycle reads only the project.
                assert!(!raw.contains(SENTINEL) && !raw.contains("away"), "{raw}");
            } else if cfg!(debug_assertions) {
                assert!(raw.contains(SENTINEL), "not observed\n{raw}");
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

    /// `away`, which no cycle may list, and who looks: the folders [`Dir`] listed and, on Linux,
    /// the kernel, which also sees what is opened by other means than [`Dir`].
    struct Outside {
        away: PathBuf,
        #[cfg(target_os = "linux")]
        kernel: (RecommendedWatcher, mpsc::Receiver<notify::Result<Event>>),
    }

    impl Outside {
        /// Laid out to pass for a root, a `.specs`, a `features` and a spec folder alike.
        fn new(away: PathBuf) -> Self {
            let inner = [".specs/features", "features", ""].map(|f| away.join(f).join(SENTINEL));
            for spec in inner.iter().chain([&away]) {
                write(&spec.join("spec.md"), "# s\n");
            }
            #[cfg(target_os = "linux")]
            let kernel = {
                let (tx, rx) = mpsc::channel();
                let mut w = notify::recommended_watcher(tx).unwrap();
                w.watch(&away, RecursiveMode::Recursive).unwrap();
                (w, rx)
            };
            let out = Self {
                away,
                #[cfg(target_os = "linux")]
                kernel,
            };
            out.opened("settled"); // the watch itself looked around
            out
        }

        /// The folders opened to be listed since the last call, according to the kernel, whose
        /// events come in order: those before the file `mark`, made here.
        #[cfg(target_os = "linux")]
        fn opened(&self, mark: &str) -> Vec<PathBuf> {
            use notify::event::{AccessKind, CreateKind};
            let mark = self.away.join(mark);
            std::fs::write(&mark, "").unwrap();
            let mut out = Vec::new();
            loop {
                let event = self.kernel.1.recv_timeout(Duration::from_secs(10));
                let event = event.expect("the mark").unwrap();
                match event.kind {
                    EventKind::Create(CreateKind::File) if event.paths == [mark.clone()] => {
                        return out;
                    }
                    EventKind::Access(AccessKind::Open(_)) => {
                        out.extend(event.paths.into_iter().filter(|p| p.is_dir()));
                    }
                    _ => {}
                }
            }
        }

        #[cfg(not(target_os = "linux"))]
        fn opened(&self, _: &str) -> Vec<PathBuf> {
            Vec::new()
        }

        /// No folder of `away` was listed; and one that is does not go unseen.
        fn never_listed(&self, case: &str) {
            assert_eq!(self.opened("done"), [] as [PathBuf; 0], "{case}");
            assert_eq!(
                scope::listed::under(&self.away),
                [] as [PathBuf; 0],
                "{case}"
            );
            assert!(std::fs::read_dir(&self.away).unwrap().count() > 0);
            if cfg!(target_os = "linux") {
                assert_eq!(self.opened("proof"), vec![self.away.clone()], "{case}");
            }
            let dir = Dir::open(&self.away, &self.away).unwrap();
            dir.entries().unwrap();
            assert_eq!(scope::listed::under(&self.away), vec![self.away.clone()]);
        }
    }

    /// Runs `act`, which Windows refuses while a cycle has the folder open, until it works.
    fn insist(mut act: impl FnMut() -> std::io::Result<()>) {
        let start = Instant::now();
        while let Err(e) = act() {
            assert!(start.elapsed() < Duration::from_secs(10), "{e}");
            std::thread::yield_now();
        }
    }

    /// The folders of a project that can become a link, from the root down.
    const LEVELS: [&str; 4] = ["", ".specs", ".specs/features", ".specs/features/acme-1"];

    /// Where `features` really is when it is a link inside the project (ESC-04).
    const ELSEWHERE: &str = "elsewhere";

    /// Moves `features` of `work` to [`ELSEWHERE`] and leaves a link in its place.
    fn link_features(work: &Path) {
        let features = work.join(".specs").join("features");
        std::fs::rename(&features, work.join(ELSEWHERE)).unwrap();
        scope::folder_link::make(&work.join(ELSEWHERE), &features);
    }

    /// The folder `level` of `root`, without the separator that `join("")` leaves at the end.
    fn folder(root: &Path, level: &str) -> PathBuf {
        root.join(level).components().collect()
    }

    /// `work`, with the spec `acme-1`, and `near`, with the spec `n`: both resolved.
    fn two_projects(tmp: &Path) -> (PathBuf, PathBuf) {
        let base = tmp.canonicalize().unwrap();
        let (work, near) = (base.join("work"), base.join("zz-near"));
        write(&work.join(".specs/features/acme-1/spec.md"), "# a\n");
        write(&near.join(".specs/features/n/spec.md"), "# n\n");
        (work, near)
    }

    fn all_polled(roots: &[PathBuf]) -> Vec<WatchTarget> {
        let mut plan = plan(roots, &Config::default());
        plan.targets.iter_mut().for_each(|t| t.poll = true);
        plan.targets
    }

    /// M1: a folder of the project becomes a link to outside after the start. No cycle lists what
    /// it leads to, which is more than keeping its names out of the events.
    #[test]
    fn esc_01_no_cycle_lists_what_a_swapped_folder_leads_to() {
        for level in LEVELS.into_iter().chain([ELSEWHERE]) {
            let tmp = tempfile::tempdir().unwrap();
            let (work, near) = two_projects(tmp.path());
            if level == ELSEWHERE {
                link_features(&work);
            }
            let outside = Outside::new(work.with_file_name("away"));
            let (tx, rx) = mpsc::channel();
            let ms = Duration::from_millis;
            let targets = all_polled(&[work.clone(), near.clone()]);
            let w = SpecWatcher::start(&targets, ms(30), ms(10), move |events| {
                let _ = tx.send(events);
            })
            .unwrap();
            let at = folder(&work, level);
            insist(|| std::fs::rename(&at, work.with_file_name("before")));
            scope::folder_link::make(&outside.away, &at);

            // Each file seen in `near` is the end of one more cycle over both projects.
            let mut seen = Vec::new();
            let spec = near.join(".specs/features/n");
            for n in 0..5 {
                write(&spec.join(format!("{n}.md")), "# n\n");
                loop {
                    let events = rx.recv_timeout(Duration::from_secs(10)).expect("a cycle");
                    let here = events.contains(&WatchEvent::SpecChanged(spec.clone()));
                    seen.extend(events);
                    if here {
                        break;
                    }
                }
            }
            drop(w);
            assert!(seen.contains(&WatchEvent::ListChanged(work)), "{seen:?}");
            let seen = format!("{seen:?}");
            assert!(!seen.contains(SENTINEL) && !seen.contains("away"), "{seen}");
            outside.never_listed(level);
        }
    }

    /// Runs the loop of the polled roots here, where the hook works, until `near` was read `turns`
    /// times, and gives what it reported. `moment` is called at each step of each reading with the
    /// path, the step (`usize::MAX` when a root was judged and nothing is open yet) and the number
    /// of the reading.
    fn cycles(
        roots: &[PathBuf],
        turns: usize,
        cycle: Duration,
        mut moment: impl FnMut(&Path, usize, usize) + 'static,
    ) -> Vec<WatchEvent> {
        let states = roots.iter().map(|r| Root {
            path: r.clone(),
            key: comparable(r),
            state: snapshot(r),
        });
        let states = states.collect();
        let last = roots.last().unwrap().join(".specs").join("features");
        let (tx, rx) = mpsc::channel();
        let (mut tx, mut turn) = (Some(tx), 1);
        let hook = scope::swap_hook::install(move |path, step| {
            moment(path, step, turn);
            if path == last && step == usize::MAX {
                turn += 1;
                if turn > turns {
                    tx.take();
                }
            }
        });
        let seen = Mutex::new(Vec::new());
        let debounce = Duration::from_millis(1);
        watch_loop(
            &rx,
            states,
            Some(cycle),
            debounce,
            &RawLog::default(),
            &|e| {
                seen.lock().unwrap().extend(e);
            },
        );
        drop(hook);
        seen.into_inner().unwrap()
    }

    /// M1: the swap comes in the middle of a cycle, when the root was judged and is about to be
    /// opened, or when `features` was listed and the spec folder is about to be.
    #[test]
    fn esc_01_a_swap_in_the_middle_of_a_cycle_lists_nothing_outside() {
        for level in LEVELS {
            let tmp = tempfile::tempdir().unwrap();
            let (work, near) = two_projects(tmp.path());
            let outside = Outside::new(work.with_file_name("away"));
            let at = folder(&work, level);
            let (on, step) = match level {
                ".specs/features/acme-1" => (at.clone(), 0),
                _ => (folder(&work, ".specs/features"), usize::MAX),
            };
            let (away, before) = (outside.away.clone(), work.with_file_name("before"));
            let swapped = std::rc::Rc::new(std::cell::Cell::new(0));
            let count = std::rc::Rc::clone(&swapped);
            let roots = [work.clone(), near];
            let seen = cycles(&roots, 5, Duration::from_millis(1), move |path, n, turn| {
                if path == on && n == step && turn == 2 {
                    std::fs::rename(&at, &before).unwrap();
                    scope::folder_link::make(&away, &at);
                    count.set(count.get() + 1);
                }
            });
            assert_eq!(swapped.get(), 1, "{level}");
            outside.never_listed(level);
            let acme = folder(&work, ".specs/features/acme-1");
            let gone = [WatchEvent::SpecChanged(acme), WatchEvent::ListChanged(work)];
            assert_eq!(seen, gone, "{level}");
        }
    }

    /// ESC-04: what the polling follows is the same as before: an edit, a new spec and a removed
    /// one, also when `.specs` or `features` is a link inside the project.
    #[test]
    fn esc_04_the_cycle_sees_edits_new_and_removed_specs_through_links_inside() {
        for linked in ["", ".specs", ".specs/features"] {
            let tmp = tempfile::tempdir().unwrap();
            let (work, _) = two_projects(tmp.path());
            if !linked.is_empty() {
                let at = folder(&work, linked);
                std::fs::rename(&at, work.join(ELSEWHERE)).unwrap();
                scope::folder_link::make(&work.join(ELSEWHERE), &at);
            }
            let (tx, rx) = mpsc::channel();
            let ms = Duration::from_millis;
            let targets = all_polled(std::slice::from_ref(&work));
            let w = SpecWatcher::start(&targets, ms(30), ms(10), move |events| {
                let _ = tx.send(events);
            })
            .unwrap();
            assert_eq!((w.status.native, w.status.polled), (0, targets.len()));
            let until = |wanted: &WatchEvent| {
                while !rx
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or_else(|_| panic!("{linked:?}: no {wanted:?}"))
                    .contains(wanted)
                {}
            };
            let features = work.join(".specs").join("features");
            let (acme, new) = (features.join("acme-1"), features.join("acme-2"));
            write(&acme.join("spec.md"), "# longer\n");
            until(&WatchEvent::SpecChanged(acme));
            write(&new.join("spec.md"), "# new\n");
            until(&WatchEvent::ListChanged(work.clone()));
            insist(|| match std::fs::remove_dir_all(&new) {
                Err(e) if new.exists() => Err(e),
                _ => Ok(()),
            });
            until(&WatchEvent::ListChanged(work.clone()));
        }
    }

    /// A root that is removed and made again (`git worktree remove` and `add`) is another folder
    /// at the same path, with no link on the way: it goes, and comes back with what it has now.
    #[test]
    fn a_root_made_again_is_followed_by_the_cycle() {
        let tmp = tempfile::tempdir().unwrap();
        let (work, near) = two_projects(tmp.path());
        let features = work.join(".specs").join("features");
        let (root, spec) = (work.clone(), features.join("acme-2").join("spec.md"));
        let seen = cycles(
            &[work.clone(), near.clone()],
            6,
            Duration::from_millis(1),
            {
                let near = near.join(".specs").join("features");
                move |path, step, turn| {
                    // While `near` is read, nothing of `work` is open.
                    if path != near || step != usize::MAX {
                        return;
                    }
                    match turn {
                        2 => std::fs::remove_dir_all(&root).unwrap(),
                        4 => write(&spec, "# again\n"),
                        _ => {}
                    }
                }
            },
        );
        assert_eq!(
            seen,
            [
                WatchEvent::SpecChanged(features.join("acme-1")),
                WatchEvent::ListChanged(work.clone()),
                WatchEvent::SpecChanged(features.join("acme-2")),
                WatchEvent::ListChanged(work),
            ]
        );
    }

    /// The interval is counted from the end of a reading, so slow ones never pile up.
    #[test]
    fn slow_cycles_do_not_pile_up() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, near) = two_projects(tmp.path());
        let (slow, cycle) = (Duration::from_millis(60), Duration::from_millis(20));
        let starts = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&starts);
        cycles(&[near], 4, cycle, move |_, step, _| {
            if step == usize::MAX {
                log.lock().unwrap().push(Instant::now());
                std::thread::sleep(slow);
            }
        });
        let starts = starts.lock().unwrap();
        assert_eq!(starts.len(), 4);
        for two in starts.windows(2) {
            assert!(two[1] - two[0] >= slow + cycle, "{starts:?}");
        }
    }

    /// Native events that never stop, of another root or of none, do not put the cycle off.
    #[test]
    fn the_cycle_comes_even_when_events_never_stop() {
        for about in ["nowhere", "work"] {
            let tmp = tempfile::tempdir().unwrap();
            let (work, near) = two_projects(tmp.path());
            let path = work.with_file_name(about);
            // Nothing was read yet, so the first reading of `near` has something to say.
            let roots = [&work, &near].map(|r| Root {
                path: r.clone(),
                key: comparable(r),
                state: RootState::default(),
            });
            let (tx, rx) = mpsc::channel();
            let (found, seen) = mpsc::channel();
            let feeder = std::thread::spawn(move || {
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(10) {
                    let event = Event::new(EventKind::Any).add_path(path.clone());
                    if tx.send(Arc::new(Ok(event))).is_err() || seen.try_recv().is_ok() {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                false
            });
            let ms = Duration::from_millis;
            let raw = RawLog::default();
            watch_loop(&rx, roots.into(), Some(ms(20)), ms(50), &raw, &|events| {
                if events.contains(&WatchEvent::ListChanged(near.clone())) {
                    let _ = found.send(());
                }
            });
            assert!(feeder.join().unwrap(), "{about}: no cycle in 10 s");
        }
    }

    /// Dropping the watcher ends its threads at once, not when the interval passes.
    #[test]
    fn dropping_the_watcher_does_not_wait_for_the_cycle() {
        let tmp = tempfile::tempdir().unwrap();
        let (work, near) = two_projects(tmp.path());
        let mut targets = all_polled(&[work, near]);
        targets[0].poll = false; // one root of each kind
        targets[1].poll = false;
        let (alive, ended) = mpsc::channel::<()>();
        let hour = Duration::from_secs(3600);
        let w = SpecWatcher::start(&targets, hour, Duration::from_millis(10), move |_| {
            let _ = &alive;
        })
        .unwrap();
        assert_eq!((w.status.native, w.status.polled), (2, 2));
        assert_eq!(ended.try_recv(), Err(mpsc::TryRecvError::Empty));
        drop(w);
        // The callback is gone once both threads are.
        assert_eq!(
            ended.recv_timeout(Duration::from_secs(10)),
            Err(RecvTimeoutError::Disconnected)
        );
    }

    /// WAT-04: what one cycle costs in a project of 200 specs with 5 files each.
    #[test]
    fn the_cost_of_a_cycle_is_measured() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for spec in 0..200 {
            for file in [
                "spec.md",
                "design.md",
                "tasks.md",
                "summary.md",
                "gates.jsonl",
            ] {
                write(
                    &root.join(format!(".specs/features/acme-{spec}/{file}")),
                    "# x\n",
                );
            }
        }
        let mut took: Vec<Duration> = (0..20)
            .map(|_| {
                let start = Instant::now();
                assert_eq!(snapshot(&root).specs.len(), 200);
                start.elapsed()
            })
            .collect();
        took.sort();
        eprintln!(
            "WAT-04: one cycle, 200 specs, 1000 files: median {:?}, slowest {:?}",
            took[10], took[19]
        );
        // Well under the default interval of 3 s.
        assert!(took[10] < Duration::from_secs(1), "{took:?}");
    }

    /// A root that is not there when the watch starts cannot be watched by the system. The cycle
    /// follows it, and sees it come.
    #[test]
    fn a_fallback_is_followed_by_the_cycle_even_when_the_folder_comes_later() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("later");
        let target = WatchTarget {
            path: root.clone(),
            recursive: false,
            poll: false,
            reason: None,
        };
        let (tx, rx) = mpsc::channel();
        let ms = Duration::from_millis;
        let w = SpecWatcher::start(&[target], ms(30), ms(10), move |events| {
            let _ = tx.send(events);
        })
        .unwrap();
        assert_eq!((w.status.native, w.status.polled), (0, 1), "{:?}", w.status);
        assert_eq!(w.status.fallbacks.len(), 1);
        write(&root.join(".specs/features/x/spec.md"), "# x\n");
        let events = rx.recv_timeout(Duration::from_secs(10)).expect("the spec");
        assert!(
            events.contains(&WatchEvent::ListChanged(root)),
            "{events:?}"
        );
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
