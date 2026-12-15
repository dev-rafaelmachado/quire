//! Loading copies from the index and disk, and the per-copy cache (TEC-10).
//!
//! The cache key of a copy is its identity plus a stamp: size and mtime of its files (from the
//! index), its content hash, the content hashes of its sibling copies (for `diverged`), the stat
//! of the repository's `STATE.md` (read by the lint), whether git is present and what A3c fed.
//! A change in one copy recomputes only that copy and, when its content hash changed, its
//! siblings of the same spec. A copy with a file that could not be read is the exception: a
//! permission change moves neither size nor mtime, so it is read again on every refresh until
//! everything reads (only those copies pay for it).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use super::resolve::{resolve_in, resolve_waiting_in};
use super::{
    ChangedInput, CopyIdentity, CopyInput, CopyReport, GatesInput, Input, PairResolution, Queue,
    Resolution, Sibling, Signal, SummaryInput, UnreadableFile, Waiting, evaluate, queue,
    resolve_pair,
};
use crate::config::Config;
use crate::error::IndexError;
use crate::index::Index;
use crate::lint::{self, Levels, SkipReason, SpecInput};
use crate::model;
use crate::parse::{self, TasksDoc};
use crate::preset::{Preset, TasksGrammar};
use crate::scan;
use crate::scope::{self, ScopeError};
use crate::state::{self, StateVocabulary};

/// What a copy is read with: the preset, the state vocabulary and the lint levels of its
/// project and spec. Shared by the copies of one spec; after a config change, rebuild the
/// sources and call [`Triage::clear`].
#[derive(Debug, Clone)]
pub struct CopySettings {
    pub preset: Preset,
    pub vocab: StateVocabulary,
    pub levels: Levels,
}

impl CopySettings {
    pub fn resolve(config: &Config, project_name: &str, folder: &str) -> Self {
        let preset = config.preset_for(project_name).clone();
        let (vocab, _) = StateVocabulary::resolve(config, project_name, &preset);
        let (levels, _) = Levels::resolve(config, project_name, &preset.name, folder);
        Self {
            preset,
            vocab,
            levels,
        }
    }
}

/// One copy as the index knows it, before anything is read.
#[derive(Debug, Clone)]
pub struct CopySource {
    pub identity: CopyIdentity,
    pub dir: PathBuf,
    pub repo_root: PathBuf,
    pub content_hash: String,
    /// Files of the copy: name, size and mtime (ms), as indexed.
    pub files: Vec<(String, u64, Option<i64>)>,
    /// Whether the project is in a git repository.
    pub git: bool,
    pub settings: Arc<CopySettings>,
    /// Fed by A3c; `None` leaves `changed` unknown.
    pub changed: Option<ChangedInput>,
}

impl CopySource {
    fn has(&self, name: &str) -> bool {
        self.files.iter().any(|f| f.0 == name)
    }
}

/// Every copy of the index, ready for [`Triage::refresh`].
pub fn sources_from_index(index: &Index, config: &Config) -> Result<Vec<CopySource>, IndexError> {
    let mut out = Vec::new();
    for project in index.list()? {
        let key = project.key.to_string_lossy().into_owned();
        for spec in &project.specs {
            let settings = Arc::new(CopySettings::resolve(config, &project.name, &spec.folder));
            for inst in &spec.instances {
                out.push(CopySource {
                    identity: CopyIdentity {
                        project: key.clone(),
                        spec: spec.folder.clone(),
                        copy: inst.path.to_string_lossy().into_owned(),
                    },
                    dir: inst.path.clone(),
                    repo_root: inst.repo_root.clone(),
                    content_hash: inst.content_hash.clone(),
                    files: index.files(inst.id)?,
                    git: project.git_warning.is_none(),
                    settings: Arc::clone(&settings),
                    changed: None,
                });
            }
        }
    }
    Ok(out)
}

/// Why a file or the folder was left out: a stable code the UI translates when Quire is the one
/// that refused it, else the words of the system (as [`ScopeError::reason`]).
fn skip_reason(reason: &SkipReason) -> String {
    match reason {
        SkipReason::TooLarge => format!("larger than {} bytes", lint::MAX_BYTES),
        SkipReason::NotText => "not UTF-8 text".to_owned(),
        SkipReason::Unreadable(e) => e.clone(),
        SkipReason::Special => ScopeError::NotAFile.reason(),
        SkipReason::Refused(why) => why.code().to_owned(),
    }
}

/// Reads one copy: its Markdown files and `STATE.md` once (for the lint, `tasks.md` and
/// `summary.md`), and `gates.jsonl`, all through `scope` (C4a). Returns the input and the number
/// of files read.
pub fn load(source: &CopySource, siblings: Vec<Sibling>) -> (CopyInput, usize) {
    let (input, read, _) = load_checked(source, siblings);
    (input, read)
}

/// [`load`], plus whether some read failed (a file, the folder or `STATE.md` could not be read).
fn load_checked(source: &CopySource, siblings: Vec<Sibling>) -> (CopyInput, usize, bool) {
    let settings = &source.settings;
    let spec = SpecInput::read(&source.dir, &source.repo_root);
    let mut files_read = spec.files.len() + spec.skipped.len() + usize::from(spec.state.is_some());

    let skipped = |name: &str| {
        let path = source.dir.join(name);
        spec.skipped
            .iter()
            .find(|s| s.path == path)
            .map(|s| skip_reason(&s.reason))
    };
    let tasks = match (spec.files.get("tasks.md"), skipped("tasks.md")) {
        (_, Some(reason)) => Input::Unreadable { reason },
        (None, None) => Input::Missing,
        (Some(_), None) if settings.preset.tasks != TasksGrammar::Phases => Input::NotApplicable,
        (Some(text), None) => {
            let mut doc: TasksDoc = parse::tasks(text, settings.preset.id_pattern.as_ref());
            doc.classify(&settings.vocab);
            Input::Read(doc)
        }
    };
    let summary = match (spec.files.get("summary.md"), skipped("summary.md")) {
        (_, Some(reason)) => Input::Unreadable { reason },
        (None, None) => Input::Missing,
        (Some(text), None) => Input::Read(SummaryInput {
            blockers: settings.vocab.blockers(Some(text)),
            line: state::blockers_line(text),
        }),
    };
    let gates = if source.has("gates.jsonl") {
        files_read += 1;
        match scope::read_if_present(&source.repo_root, &source.dir.join("gates.jsonl")) {
            Ok(Some(bytes)) => Input::Read(GatesInput::parse(&String::from_utf8_lossy(&bytes))),
            // Gone since the index saw it, or a link out of the worktree (excluded by C4a).
            Ok(None) | Err(ScopeError::Outside | ScopeError::Broken | ScopeError::Missing) => {
                Input::Missing
            }
            Err(
                e @ (ScopeError::Changed
                | ScopeError::NotAFile
                | ScopeError::NotAFolder
                | ScopeError::Io(_)),
            ) => Input::Unreadable { reason: e.reason() },
        }
    } else {
        Input::Missing
    };
    let unreadable = spec
        .skipped
        .iter()
        .filter(|s| s.reason.is_failure())
        .filter_map(|s| {
            let file = if s.path == source.dir {
                ".".to_owned()
            } else if s.path.parent() == Some(source.dir.as_path()) {
                s.path.file_name()?.to_string_lossy().into_owned()
            } else {
                return None; // STATE.md belongs to the repository, not to the spec
            };
            (file != "tasks.md" && file != "summary.md").then(|| UnreadableFile {
                file,
                reason: skip_reason(&s.reason),
            })
        })
        .collect();
    let read_failed = matches!(gates, Input::Unreadable { .. }) || spec.is_incomplete();
    let lint = lint::lint(&spec, &settings.preset, &settings.levels);
    let mtimes: BTreeMap<String, i64> = source
        .files
        .iter()
        .filter_map(|(name, _, m)| m.map(|m| (name.clone(), m)))
        .collect();
    let input = CopyInput {
        identity: source.identity.clone(),
        content_hash: source.content_hash.clone(),
        siblings,
        git: source.git,
        tasks,
        summary,
        gates,
        lint,
        unreadable,
        changed: source.changed.clone(),
        mtimes,
    };
    (input, files_read, read_failed)
}

/// Counters of the last [`Triage::refresh`] or [`Triage::resolve`], for TEC-10.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TriageStats {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub copies_recomputed: usize,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub files_read: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Stamp {
    files: Vec<(String, u64, Option<i64>)>,
    content_hash: String,
    siblings: Vec<Sibling>,
    state: Option<(u64, Option<i64>)>,
    git: bool,
    changed: Option<ChangedInput>,
}

#[derive(Debug)]
struct Entry {
    stamp: Stamp,
    report: CopyReport,
    /// Some read failed: the stamp cannot tell when it reads again, so the next refresh
    /// recomputes the copy whatever the stamp says.
    read_failed: bool,
}

/// The triage of a workspace with a per-copy cache.
#[derive(Debug, Default)]
pub struct Triage {
    cache: HashMap<CopyIdentity, Entry>,
    stats: TriageStats,
}

fn state_stat(repo_root: &Path) -> Option<(u64, Option<i64>)> {
    let meta = std::fs::metadata(repo_root.join(".specs").join("STATE.md")).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok());
    Some((meta.len(), mtime))
}

fn stamp_of(
    source: &CopySource,
    siblings: Vec<Sibling>,
    state: Option<(u64, Option<i64>)>,
) -> Stamp {
    Stamp {
        files: source.files.clone(),
        content_hash: source.content_hash.clone(),
        siblings,
        state,
        git: source.git,
        changed: source.changed.clone(),
    }
}

/// The other copies of every spec, by identity.
fn siblings_of(sources: &[CopySource]) -> HashMap<&CopyIdentity, Vec<Sibling>> {
    let mut specs: HashMap<(&str, &str), Vec<&CopySource>> = HashMap::new();
    for s in sources {
        specs
            .entry((&s.identity.project, &s.identity.spec))
            .or_default()
            .push(s);
    }
    let mut out = HashMap::new();
    for copies in specs.values() {
        for s in copies {
            let mut sib: Vec<Sibling> = copies
                .iter()
                .filter(|o| o.identity != s.identity)
                .map(|o| Sibling {
                    identity: o.identity.clone(),
                    content_hash: o.content_hash.clone(),
                })
                .collect();
            sib.sort_by(|a, b| a.identity.cmp(&b.identity));
            out.insert(&s.identity, sib);
        }
    }
    out
}

impl Triage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Counters of the last refresh (or resolve).
    pub fn stats(&self) -> TriageStats {
        self.stats
    }

    /// Forgets every copy: the next refresh recomputes all (after a config change).
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// The last report of a copy.
    pub fn report(&self, identity: &CopyIdentity) -> Option<&CopyReport> {
        self.cache.get(identity).map(|e| &e.report)
    }

    /// Brings every copy of `sources` up to date, recomputing only those whose stamp changed,
    /// drops copies that are gone, and builds the queue.
    pub fn refresh(&mut self, sources: &[CopySource]) -> Queue {
        self.stats = TriageStats::default();
        let mut siblings = siblings_of(sources);
        let mut states: HashMap<&Path, Option<(u64, Option<i64>)>> = HashMap::new();
        for source in sources {
            let state = *states
                .entry(source.repo_root.as_path())
                .or_insert_with(|| state_stat(&source.repo_root));
            let siblings = siblings.remove(&source.identity).unwrap_or_default();
            let stamp = stamp_of(source, siblings, state);
            if self
                .cache
                .get(&source.identity)
                .is_some_and(|e| e.stamp == stamp && !e.read_failed)
            {
                continue;
            }
            let (input, read, read_failed) = load_checked(source, stamp.siblings.clone());
            self.stats.copies_recomputed += 1;
            self.stats.files_read += read;
            self.cache.insert(
                source.identity.clone(),
                Entry {
                    stamp,
                    report: evaluate(&input),
                    read_failed,
                },
            );
        }
        let live: std::collections::HashSet<&CopyIdentity> =
            sources.iter().map(|s| &s.identity).collect();
        self.cache.retain(|id, _| live.contains(id));
        queue::build(self.cache.values().map(|e| &e.report))
    }

    /// Acting on a reason (TRG-07, R4): reads its copy again, by identity, and re-resolves the
    /// origin there. The copy's report is replaced by the one of that read, so acting again on
    /// a reason that did not change finds it, and the next refresh shows what was read; on
    /// `Gone` or `Ambiguous` the caller warns and refreshes the queue. Never another copy.
    pub fn resolve(&mut self, sources: &[CopySource], signal: &Signal) -> Resolution {
        self.reread(sources, &signal.copy, |input, report| {
            resolve_in(signal, input, report)
        })
    }

    /// Opening a task waiting for something else (R4): the same read as [`Triage::resolve`],
    /// and the task found again by its id while it still waits. Never another copy.
    pub fn resolve_waiting(&mut self, sources: &[CopySource], waiting: &Waiting) -> Resolution {
        self.reread(sources, &waiting.copy, |input, report| {
            resolve_waiting_in(waiting, input, report)
        })
    }

    /// Reads the copy `identity` again, resolves with `f` on that read and keeps its report.
    fn reread(
        &mut self,
        sources: &[CopySource],
        identity: &CopyIdentity,
        f: impl FnOnce(&CopyInput, &CopyReport) -> Resolution,
    ) -> Resolution {
        self.stats = TriageStats::default();
        let Some(source) = sources.iter().find(|s| s.identity == *identity) else {
            self.cache.remove(identity);
            return Resolution::Gone;
        };
        let siblings = siblings_of(sources)
            .remove(&source.identity)
            .unwrap_or_default();
        let stamp = stamp_of(source, siblings, state_stat(&source.repo_root));
        let (input, read, read_failed) = load_checked(source, stamp.siblings.clone());
        self.stats.copies_recomputed = 1;
        self.stats.files_read = read;
        let report = evaluate(&input);
        let resolution = f(&input, &report);
        self.cache.insert(
            source.identity.clone(),
            Entry {
                stamp,
                report,
                read_failed,
            },
        );
        resolution
    }
}

/// [`check_pair`]: the answer, and whether the index is behind the disk for one of the two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairCheck {
    pub resolution: PairResolution,
    /// The content read now differs from the indexed one, or a copy is gone from disk: the
    /// queue was built from an old index and a scan of these copies is due.
    pub index_behind: bool,
}

/// Acting on a divergence (TRG-05, R4): reads the primary files of `a` and `b` again, by
/// identity, and checks that both are still copies of the spec and still differ. Never another
/// copy; nothing is cached.
pub fn check_pair(sources: &[CopySource], a: &CopyIdentity, b: &CopyIdentity) -> PairCheck {
    let now = |id: &CopyIdentity| {
        let source = sources.iter().find(|s| &s.identity == id)?;
        let hash = content_now(source);
        Some((hash.as_deref() != Some(source.content_hash.as_str()), hash))
    };
    let (now_a, now_b) = (now(a), now(b));
    let index_behind = [&now_a, &now_b]
        .into_iter()
        .any(|n| n.as_ref().is_some_and(|(behind, _)| *behind));
    let hash = |n: &Option<(bool, Option<String>)>| n.as_ref().and_then(|(_, h)| h.clone());
    let (hash_a, hash_b) = (hash(&now_a), hash(&now_b));
    PairCheck {
        resolution: resolve_pair(a, hash_a.as_deref(), b, hash_b.as_deref()),
        index_behind,
    }
}

/// The content hash of the copy on disk now, computed as the index does; `None` when the
/// folder is gone, leads out of the worktree, or no longer has a primary file of its preset.
fn content_now(source: &CopySource) -> Option<String> {
    let files = scan::list_files(&source.repo_root, &source.dir);
    let preset = &source.settings.preset;
    if !files.iter().any(|f| preset.is_primary(f)) {
        return None;
    }
    // Read through the scope reader: a file pointed out of the worktree after the listing
    // above is refused when it is opened, never read (SCP-02, SCP-05).
    Some(
        model::fingerprint(&source.repo_root, &source.dir, &files, &|f| {
            preset.is_primary(f)
        })
        .0,
    )
}
