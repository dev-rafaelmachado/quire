//! "Precisa de mim": the reasons each copy of each spec needs the author (A2a, TRG-01..TRG-09).
//!
//! Pure core, no UI: [`signals`] reads one [`CopyInput`] and returns its reasons; every signal
//! reads only its own inputs, in that copy (TRG-01). A missing input leaves only the results that
//! depend on it [`Unknown`], which never become a queue item (TRG-02). [`queue::build`] groups the
//! reasons by project and spec (R3) and orders them (TRG-05, TRG-06); [`engine::Triage`] keeps a
//! per-copy cache with counters for TEC-10; [`resolve::resolve`] applies R4 when a reason is
//! acted on (TRG-07).

pub mod engine;
pub mod queue;
pub mod resolve;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::evidence::MIN_HASH;
use crate::gate::{self, GateOutcome};
use crate::lint::{Problem, Rule, Severity};
use crate::parse::{GateRun, TasksDoc};
use crate::state::{Blockers, NoteCategory};

pub use engine::{
    CopySettings, CopySource, PairCheck, Triage, TriageStats, check_pair, load, sources_from_index,
};
pub use queue::{CopyReasons, Divergence, DivergenceAction, Queue, QueueGroup, Version, build};
pub use resolve::{PairResolution, Resolution, resolve, resolve_pair, resolve_waiting};

/// Identity of one copy (R3): the project key (git common dir), the spec folder and the copy's
/// folder. Same keys in different repositories are different projects (TRG-06).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CopyIdentity {
    pub project: String,
    pub spec: String,
    pub copy: String,
}

/// The eight signals, in weight order (the lower, the more urgent). Also read back from the UI,
/// as the type filter of the queue (QUE-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SignalKind {
    GateFailed,
    Unreadable,
    LintError,
    Blocked,
    AwaitingReview,
    Diverged,
    DoneWithoutGate,
    /// Changed since last seen: fed by A3c ([`ChangedInput`]).
    Changed,
}

impl SignalKind {
    pub const ALL: [Self; 8] = [
        Self::GateFailed,
        Self::Unreadable,
        Self::LintError,
        Self::Blocked,
        Self::AwaitingReview,
        Self::Diverged,
        Self::DoneWithoutGate,
        Self::Changed,
    ];

    /// Weight in the queue: the group is ordered by its lowest weight.
    pub fn weight(self) -> u8 {
        match self {
            Self::GateFailed | Self::Unreadable => 1,
            Self::LintError => 2,
            Self::Blocked => 3,
            Self::AwaitingReview => 4,
            Self::Diverged => 5,
            Self::DoneWithoutGate => 6,
            Self::Changed => 7,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::GateFailed => "gate-failed",
            Self::Unreadable => "unreadable",
            Self::LintError => "lint-error",
            Self::Blocked => "blocked",
            Self::AwaitingReview => "awaiting-review",
            Self::Diverged => "diverged",
            Self::DoneWithoutGate => "done-without-gate",
            Self::Changed => "changed",
        }
    }

    /// Whether marking the files as seen (A3b) clears this reason. Only "changed since seen" is
    /// computed from the seen marks; every other signal is cleared by a change in its own inputs
    /// (a gate that passes, a file that reads, a blocker removed…), so seeing never hides it.
    pub fn cleared_by_seen(self) -> bool {
        matches!(self, Self::Changed)
    }
}

/// What a reason opens, with the stable keys R4 re-resolves it by (TRG-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Origin {
    /// A record of `gates.jsonl`: the physical line and the fields that identify it.
    Gate {
        line: u32,
        ts: Option<String>,
        level: Option<String>,
        cmd: Option<String>,
        head: Option<String>,
    },
    /// A file of the spec that could not be read, with the reason (TRG-08).
    File { file: String, reason: String },
    /// A lint problem: file, rule (the code) and its parameters (the anchor).
    Lint {
        file: String,
        line: u32,
        rule: Rule,
        params: BTreeMap<String, String>,
    },
    /// The `Bloqueios` item of `summary.md`.
    Blockers { line: u32, text: String },
    /// A task of `tasks.md`; `requirements` lead to its evidence chain.
    Task {
        id: String,
        line: u32,
        requirements: Vec<String>,
    },
    /// "Comparar cópias": the other copies of the spec with different content.
    Compare { with: Vec<CopyIdentity> },
    /// A file changed since last seen (A3c), opened with its diff.
    Changed { file: String },
}

/// One reason a copy needs the author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Signal {
    pub kind: SignalKind,
    pub copy: CopyIdentity,
    pub origin: Origin,
    /// Short text as written (blocker text, note, gate level); the UI adds the words.
    pub detail: Option<String>,
    /// When the reason happened, in ms since the epoch: the gate date, else the file's mtime.
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub at: Option<i64>,
}

/// Why a result could not be computed (TRG-02). Never a queue item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum UnknownCause {
    /// No `gates.jsonl` in the copy.
    NoGates,
    /// `gates.jsonl` exists but could not be read (the `unreadable` reason says why).
    GatesUnreadable,
    /// No `tasks.md` in the copy.
    NoTasks,
    TasksUnreadable,
    /// The preset has no task grammar (`generic`).
    NoTaskGrammar,
    /// No `summary.md`.
    NoSummary,
    SummaryUnreadable,
    /// `summary.md` has no `Bloqueios` item.
    NoBlockersField,
    /// The project is not in a git repository (or git is missing).
    NoGit,
    /// The matching gate runs have no readable outcome (C2 `unknown`).
    GateOutcomeUnknown,
    /// Change detection (A3c) did not feed this copy.
    NotTracked,
}

/// A result left unknown, with the input it lacked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Unknown {
    pub kind: SignalKind,
    pub copy: CopyIdentity,
    pub cause: UnknownCause,
    /// The task, when the result is per task.
    pub task: Option<String>,
}

/// A task of category `ci`: waiting for something else, not for the author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Waiting {
    pub copy: CopyIdentity,
    pub task: String,
    pub line: u32,
    pub note: Option<String>,
}

/// A done task without a recorded commit: "não verificável", shown in the task detail only (E1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Unverifiable {
    pub copy: CopyIdentity,
    pub task: String,
    pub line: u32,
}

/// One input of a copy, as far as it could be read.
#[derive(Debug, Clone, PartialEq)]
pub enum Input<T> {
    Read(T),
    /// The copy has no such file.
    Missing,
    /// The preset does not read it (no task grammar).
    NotApplicable,
    /// The file exists but could not be read.
    Unreadable {
        reason: String,
    },
}

impl<T> Input<T> {
    pub fn read(&self) -> Option<&T> {
        match self {
            Self::Read(t) => Some(t),
            _ => None,
        }
    }
}

/// `summary.md` as far as triage reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct SummaryInput {
    pub blockers: Blockers,
    /// 1-based line of the `Bloqueios` item.
    pub line: Option<usize>,
}

/// `gates.jsonl` read by C2: truncated or malformed lines are skipped, never `unreadable`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GatesInput {
    /// Every run with its 1-based physical line, in file order.
    pub runs: Vec<(usize, GateRun)>,
    pub skipped_lines: Vec<usize>,
}

impl GatesInput {
    /// Parses `gates.jsonl` (C2) and keeps the physical line of every run.
    pub fn parse(text: &str) -> Self {
        let parsed = crate::parse::jsonl::<GateRun>(text);
        let lines = text
            .lines()
            .enumerate()
            .filter(|(i, l)| !l.trim().is_empty() && !parsed.skipped_lines.contains(&(i + 1)))
            .map(|(i, _)| i + 1);
        Self {
            runs: lines.zip(parsed.items).collect(),
            skipped_lines: parsed.skipped_lines,
        }
    }
}

/// What A3c says changed since the author last saw the copy. `None` in [`CopyInput::changed`]
/// means A3c did not feed it, so `changed` is unknown.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ChangedInput {
    pub files: Vec<String>,
}

/// Another copy of the same spec in the same project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sibling {
    pub identity: CopyIdentity,
    pub content_hash: String,
}

/// A file of the spec, other than `tasks.md`, `summary.md` and `gates.jsonl`, that could not be
/// read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableFile {
    pub file: String,
    pub reason: String,
}

/// Everything the signals of one copy read: built by [`engine::load`] from the index and reads
/// through `scope`, or by hand in tests.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyInput {
    pub identity: CopyIdentity,
    /// Hash of the primary files (the index's), compared with the siblings for `diverged`.
    pub content_hash: String,
    pub siblings: Vec<Sibling>,
    /// Whether the project is in a git repository.
    pub git: bool,
    /// `tasks.md`, parsed and classified with the state vocabulary (A1b).
    pub tasks: Input<TasksDoc>,
    pub summary: Input<SummaryInput>,
    pub gates: Input<GatesInput>,
    /// Lint problems of every severity; only `error` is a reason. Always computed.
    pub lint: Vec<Problem>,
    pub unreadable: Vec<UnreadableFile>,
    pub changed: Option<ChangedInput>,
    /// mtime (ms) of the files of the copy, by name: the date of reasons without their own.
    pub mtimes: BTreeMap<String, i64>,
}

impl CopyInput {
    /// An input with nothing read: no files, no siblings, git present, `changed` not fed.
    pub fn empty(identity: CopyIdentity) -> Self {
        Self {
            identity,
            content_hash: String::new(),
            siblings: vec![],
            git: true,
            tasks: Input::Missing,
            summary: Input::Missing,
            gates: Input::Missing,
            lint: vec![],
            unreadable: vec![],
            changed: None,
            mtimes: BTreeMap::new(),
        }
    }
}

/// Everything triage concludes about one copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CopyReport {
    pub identity: CopyIdentity,
    pub content_hash: String,
    pub signals: Vec<Signal>,
    pub unknown: Vec<Unknown>,
    pub waiting: Vec<Waiting>,
    pub unverifiable: Vec<Unverifiable>,
}

/// The reasons of one copy (TRG-01). See [`evaluate`] for what is left unknown.
pub fn signals(copy: &CopyInput) -> Vec<Signal> {
    evaluate(copy).signals
}

fn n32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

fn cause_of<T>(input: &Input<T>, missing: UnknownCause, unreadable: UnknownCause) -> UnknownCause {
    match input {
        Input::Unreadable { .. } => unreadable,
        Input::NotApplicable => UnknownCause::NoTaskGrammar,
        _ => missing,
    }
}

/// Signals, unknown results, waiting tasks and unverifiable tasks of one copy.
pub fn evaluate(copy: &CopyInput) -> CopyReport {
    let mut r = Report::new(copy);
    r.unreadable();
    r.gate_failed();
    r.lint_error();
    r.blocked();
    r.tasks();
    r.diverged();
    r.done_without_gate();
    r.changed();
    let mut report = r.out;
    report
        .signals
        .sort_by_key(|s| (s.kind, std::cmp::Reverse(s.at)));
    report
}

struct Report<'a> {
    copy: &'a CopyInput,
    out: CopyReport,
}

impl<'a> Report<'a> {
    fn new(copy: &'a CopyInput) -> Self {
        Self {
            copy,
            out: CopyReport {
                identity: copy.identity.clone(),
                content_hash: copy.content_hash.clone(),
                signals: vec![],
                unknown: vec![],
                waiting: vec![],
                unverifiable: vec![],
            },
        }
    }

    fn mtime(&self, file: &str) -> Option<i64> {
        self.copy.mtimes.get(file).copied()
    }

    fn signal(
        &mut self,
        kind: SignalKind,
        origin: Origin,
        detail: Option<String>,
        at: Option<i64>,
    ) {
        self.out.signals.push(Signal {
            kind,
            copy: self.copy.identity.clone(),
            origin,
            detail,
            at,
        });
    }

    fn unknown(&mut self, kind: SignalKind, cause: UnknownCause, task: Option<String>) {
        self.out.unknown.push(Unknown {
            kind,
            copy: self.copy.identity.clone(),
            cause,
            task,
        });
    }

    /// TRG-03, TRG-08: every file that exists and could not be read, once each.
    fn unreadable(&mut self) {
        let named = [
            ("tasks.md", reason_of(&self.copy.tasks)),
            ("summary.md", reason_of(&self.copy.summary)),
            ("gates.jsonl", reason_of(&self.copy.gates)),
        ];
        let files: Vec<(String, String)> = named
            .into_iter()
            .filter_map(|(f, r)| r.map(|r| (f.to_owned(), r.to_owned())))
            .chain(
                self.copy
                    .unreadable
                    .iter()
                    .map(|u| (u.file.clone(), u.reason.clone())),
            )
            .collect();
        for (file, reason) in files {
            let at = self.mtime(&file);
            self.signal(
                SignalKind::Unreadable,
                Origin::File { file, reason },
                None,
                at,
            );
        }
    }

    /// The last gate (R2) of every level that failed (C2).
    fn gate_failed(&mut self) {
        let gates = match &self.copy.gates {
            Input::Read(g) => g,
            other => {
                let cause = cause_of(other, UnknownCause::NoGates, UnknownCause::GatesUnreadable);
                self.unknown(SignalKind::GateFailed, cause, None);
                return;
            }
        };
        let runs: Vec<GateRun> = gates.runs.iter().map(|(_, r)| r.clone()).collect();
        let file_at = self.mtime("gates.jsonl");
        for (_, i) in gate::last_per_level(&runs) {
            let (line, run) = &gates.runs[i];
            if run.outcome != GateOutcome::Failed {
                continue;
            }
            let at = run
                .ts
                .as_deref()
                .and_then(gate::parse_ts)
                .and_then(|ns| i64::try_from(ns / 1_000_000).ok())
                .or(file_at);
            self.signal(
                SignalKind::GateFailed,
                Origin::Gate {
                    line: n32(*line),
                    ts: run.ts.clone(),
                    level: run.level.clone(),
                    cmd: run.cmd.clone(),
                    head: run.head.clone(),
                },
                run.level.clone(),
                at,
            );
        }
    }

    /// Lint problems of severity `error`; always visible, whatever else is missing (TRG-02).
    fn lint_error(&mut self) {
        let errors: Vec<&Problem> = self
            .copy
            .lint
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .collect();
        for p in errors {
            let at = self.mtime(&p.file);
            self.signal(
                SignalKind::LintError,
                Origin::Lint {
                    file: p.file.clone(),
                    line: n32(p.line),
                    rule: p.rule,
                    params: p.params.clone(),
                },
                None,
                at,
            );
        }
    }

    /// `Bloqueios` with text (A1b); a remark after `nenhum.` is not a blocker.
    fn blocked(&mut self) {
        let cause = match &self.copy.summary {
            Input::Read(SummaryInput {
                blockers: Blockers::Blocked { text },
                line,
            }) => {
                let at = self.mtime("summary.md");
                self.signal(
                    SignalKind::Blocked,
                    Origin::Blockers {
                        line: n32(line.unwrap_or(0)),
                        text: text.clone(),
                    },
                    Some(text.clone()),
                    at,
                );
                return;
            }
            Input::Read(SummaryInput {
                blockers: Blockers::Clear { .. },
                ..
            }) => return,
            Input::Read(_) => UnknownCause::NoBlockersField,
            other => cause_of(
                other,
                UnknownCause::NoSummary,
                UnknownCause::SummaryUnreadable,
            ),
        };
        self.unknown(SignalKind::Blocked, cause, None);
    }

    /// Notes: `blocked` is a blocker of the task, `review` waits for the author, `ci` waits for
    /// something else; `other` is text only.
    fn tasks(&mut self) {
        let doc = match &self.copy.tasks {
            Input::Read(doc) => doc,
            other => {
                let cause = cause_of(other, UnknownCause::NoTasks, UnknownCause::TasksUnreadable);
                self.unknown(SignalKind::AwaitingReview, cause, None);
                return;
            }
        };
        let at = self.mtime("tasks.md");
        for task in doc.phases.iter().flat_map(|p| &p.tasks) {
            let kind = match task.category {
                Some(NoteCategory::Blocked) => SignalKind::Blocked,
                Some(NoteCategory::Review) => SignalKind::AwaitingReview,
                Some(NoteCategory::Ci) => {
                    self.out.waiting.push(Waiting {
                        copy: self.copy.identity.clone(),
                        task: task.id.clone(),
                        line: n32(task.line),
                        note: task.note.clone(),
                    });
                    continue;
                }
                Some(NoteCategory::Other) | None => continue,
            };
            self.signal(kind, task_origin(task), task.note.clone(), at);
        }
    }

    /// Another copy of the same spec has different primary content.
    fn diverged(&mut self) {
        let with: Vec<CopyIdentity> = self
            .copy
            .siblings
            .iter()
            .filter(|s| s.content_hash != self.copy.content_hash)
            .map(|s| s.identity.clone())
            .collect();
        if with.is_empty() {
            return;
        }
        let at = self.copy.mtimes.values().max().copied();
        self.signal(SignalKind::Diverged, Origin::Compare { with }, None, at);
    }

    /// A done task with a commit and a readable gate history, and no passed gate whose `head`
    /// starts with one of its commits (evidence chain of v0.3). Each task on its own, so of two
    /// tasks of the same criterion only the one without approval fires (TRG-04).
    fn done_without_gate(&mut self) {
        const KIND: SignalKind = SignalKind::DoneWithoutGate;
        let doc = match &self.copy.tasks {
            Input::Read(doc) => doc,
            other => {
                let cause = cause_of(other, UnknownCause::NoTasks, UnknownCause::TasksUnreadable);
                self.unknown(KIND, cause, None);
                return;
            }
        };
        let mut verifiable = Vec::new();
        for task in doc.phases.iter().flat_map(|p| &p.tasks).filter(|t| t.done) {
            let commits: Vec<String> = task
                .commits
                .iter()
                .filter(|c| c.len() >= MIN_HASH)
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if commits.is_empty() {
                self.out.unverifiable.push(Unverifiable {
                    copy: self.copy.identity.clone(),
                    task: task.id.clone(),
                    line: n32(task.line),
                });
            } else {
                verifiable.push((task, commits));
            }
        }
        if verifiable.is_empty() {
            return;
        }
        // The history must be readable: the gate records and the repository.
        let gates = match &self.copy.gates {
            Input::Read(g) if self.copy.git => g,
            Input::Read(_) => return self.unknown(KIND, UnknownCause::NoGit, None),
            other => {
                let cause = cause_of(other, UnknownCause::NoGates, UnknownCause::GatesUnreadable);
                return self.unknown(KIND, cause, None);
            }
        };
        let at = self.mtime("tasks.md");
        for (task, commits) in verifiable {
            let outcomes: Vec<GateOutcome> = gates
                .runs
                .iter()
                .filter(|(_, r)| {
                    r.head.as_deref().is_some_and(|h| {
                        let h = h.trim().to_ascii_lowercase();
                        commits.iter().any(|c| h.starts_with(c.as_str()))
                    })
                })
                .map(|(_, r)| r.outcome)
                .collect();
            if outcomes.contains(&GateOutcome::Passed) {
                continue;
            }
            if outcomes.contains(&GateOutcome::Unknown) {
                self.unknown(
                    KIND,
                    UnknownCause::GateOutcomeUnknown,
                    Some(task.id.clone()),
                );
                continue;
            }
            self.signal(KIND, task_origin(task), Some(commits.join(" ")), at);
        }
    }

    /// Fed by A3c; until then unknown, never a reason.
    fn changed(&mut self) {
        let Some(changed) = &self.copy.changed else {
            self.unknown(SignalKind::Changed, UnknownCause::NotTracked, None);
            return;
        };
        for file in &changed.files {
            let at = self.mtime(file);
            self.signal(
                SignalKind::Changed,
                Origin::Changed { file: file.clone() },
                None,
                at,
            );
        }
    }
}

fn reason_of<T>(input: &Input<T>) -> Option<&str> {
    match input {
        Input::Unreadable { reason } => Some(reason),
        _ => None,
    }
}

fn task_origin(task: &crate::parse::Task) -> Origin {
    Origin::Task {
        id: task.id.clone(),
        line: n32(task.line),
        requirements: task.requirements.clone(),
    }
}

#[cfg(test)]
mod tests;
