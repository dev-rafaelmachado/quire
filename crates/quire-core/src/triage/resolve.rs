//! R4: acting on a reason resolves its origin again, in the same copy, by a stable key (TRG-07).
//!
//! Keys: a gate by its date, level, command and head; a lint problem by file, rule and
//! parameters; the blocker by its text; a task by its id; a file by its name. A match counts
//! only while the reason still holds there: the same kind of reason at that origin, computed
//! again (a gate still the last of its level and still failing, a task still waiting on the
//! author…). The same place → `Found`; exactly one match elsewhere → `Moved`; none → `Gone`;
//! several → `Ambiguous`. An input of another copy is refused: there is never a silent jump to
//! another copy.
//!
//! A task waiting for something else (a `ci` note, listed apart) is not a reason, but opening it
//! follows the same rule: [`resolve_waiting`] finds it again by its id in the same copy, while it
//! still waits.
//!
//! The divergence of a spec has no origin in one copy: [`resolve_pair`] checks the two copies
//! picked to compare, by identity, against their content now.

use serde::Serialize;

use super::{
    CopyIdentity, CopyInput, CopyReport, Origin, Signal, SummaryInput, Waiting, evaluate,
    task_origin,
};
use crate::lint::Severity;
use crate::state::Blockers;

/// Where a reason's origin is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Resolution {
    /// Still where it was.
    Found { origin: Origin },
    /// Found once, elsewhere in the same copy: open the new position.
    Moved { from: Origin, to: Origin },
    /// No longer there, no longer a reason there (a gate that passed, a task that stopped
    /// waiting), or the copy is gone: warn and refresh the queue.
    Gone,
    /// Several matches: warn and refresh the queue, open none.
    Ambiguous { candidates: Vec<Origin> },
    /// The input read is of another copy; nothing is opened.
    OtherCopy,
}

fn line_of(o: &Origin) -> Option<u32> {
    match o {
        Origin::Gate { line, .. }
        | Origin::Lint { line, .. }
        | Origin::Blockers { line, .. }
        | Origin::Task { line, .. } => Some(*line),
        Origin::File { .. } | Origin::Compare { .. } | Origin::Changed { .. } => None,
    }
}

fn locate(old: &Origin, mut candidates: Vec<Origin>) -> Resolution {
    if let Some(i) = candidates.iter().position(|c| line_of(c) == line_of(old)) {
        return Resolution::Found {
            origin: candidates.swap_remove(i),
        };
    }
    match candidates.len() {
        0 => Resolution::Gone,
        1 => Resolution::Moved {
            from: old.clone(),
            to: candidates.remove(0),
        },
        _ => Resolution::Ambiguous { candidates },
    }
}

/// Re-resolves the origin of `signal` in `copy`, which must be the same copy (R3 identity).
pub fn resolve(signal: &Signal, copy: &CopyInput) -> Resolution {
    resolve_in(signal, copy, &evaluate(copy))
}

/// [`resolve`] with `report`, the evaluation of `copy` already made.
pub(super) fn resolve_in(signal: &Signal, copy: &CopyInput, report: &CopyReport) -> Resolution {
    if signal.copy != copy.identity {
        return Resolution::OtherCopy;
    }
    // The origins of the reasons of this kind now: a key match that is not one of them is a
    // place where the reason no longer holds.
    let live: Vec<&Origin> = report
        .signals
        .iter()
        .filter(|s| s.kind == signal.kind)
        .map(|s| &s.origin)
        .collect();
    let old = &signal.origin;
    let candidates: Vec<Origin> = match old {
        Origin::Gate {
            ts,
            level,
            cmd,
            head,
            ..
        } => copy
            .gates
            .read()
            .map(|g| {
                g.runs
                    .iter()
                    .filter(|(_, r)| (&r.ts, &r.level, &r.cmd, &r.head) == (ts, level, cmd, head))
                    .map(|(line, r)| Origin::Gate {
                        line: super::n32(*line),
                        ts: r.ts.clone(),
                        level: r.level.clone(),
                        cmd: r.cmd.clone(),
                        head: r.head.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Origin::Lint {
            file, rule, params, ..
        } => copy
            .lint
            .iter()
            .filter(|p| {
                p.severity == Severity::Error
                    && (&p.file, p.rule, &p.params) == (file, *rule, params)
            })
            .map(|p| Origin::Lint {
                file: p.file.clone(),
                line: super::n32(p.line),
                rule: p.rule,
                params: p.params.clone(),
            })
            .collect(),
        Origin::Blockers { text, .. } => match copy.summary.read() {
            Some(SummaryInput {
                blockers: Blockers::Blocked { text: now },
                line,
            }) if now == text => vec![Origin::Blockers {
                line: super::n32(line.unwrap_or(0)),
                text: now.clone(),
            }],
            _ => vec![],
        },
        Origin::Task { id, .. } => copy
            .tasks
            .read()
            .map(|doc| {
                doc.phases
                    .iter()
                    .flat_map(|p| &p.tasks)
                    .filter(|t| &t.id == id)
                    .map(task_origin)
                    .collect()
            })
            .unwrap_or_default(),
        Origin::File { file, .. } => live
            .iter()
            .filter(|o| matches!(o, Origin::File { file: f, .. } if f == file))
            .map(|o| (*o).clone())
            .collect(),
        Origin::Compare { .. } => live.iter().map(|o| (*o).clone()).collect(),
        Origin::Changed { file } => copy
            .changed
            .iter()
            .flat_map(|c| &c.files)
            .filter(|f| *f == file)
            .map(|f| Origin::Changed { file: f.clone() })
            .collect(),
    };
    let holding = candidates
        .into_iter()
        .filter(|c| live.contains(&c))
        .collect();
    locate(old, holding)
}

/// R4 for a task waiting for something else, in `copy`, which must be the same copy (R3
/// identity): the tasks with its id that still wait there. The same line → `Found`; exactly one
/// elsewhere → `Moved`; none (the task is gone or no longer waits) → `Gone`; several →
/// `Ambiguous`. The origins are tasks, as of a reason on a task.
pub fn resolve_waiting(waiting: &Waiting, copy: &CopyInput) -> Resolution {
    resolve_waiting_in(waiting, copy, &evaluate(copy))
}

/// [`resolve_waiting`] with `report`, the evaluation of `copy` already made.
pub(super) fn resolve_waiting_in(
    waiting: &Waiting,
    copy: &CopyInput,
    report: &CopyReport,
) -> Resolution {
    if waiting.copy != copy.identity {
        return Resolution::OtherCopy;
    }
    let still = |id: &str, line: u32| {
        report
            .waiting
            .iter()
            .any(|w| w.task == id && w.line == line)
    };
    let holding: Vec<Origin> = copy
        .tasks
        .read()
        .map(|doc| {
            doc.phases
                .iter()
                .flat_map(|p| &p.tasks)
                .filter(|t| t.id == waiting.task && still(&t.id, super::n32(t.line)))
                .map(task_origin)
                .collect()
        })
        .unwrap_or_default();
    let old = Origin::Task {
        id: waiting.task.clone(),
        line: waiting.line,
        requirements: vec![],
    };
    locate(&old, holding)
}

/// Two copies picked to compare (the divergence of a spec, TRG-05), checked again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum PairResolution {
    /// Both copies are still there and their contents still differ: compare them.
    Diverged { a: CopyIdentity, b: CopyIdentity },
    /// Both are still there with the same content now: nothing to compare.
    Converged,
    /// One of them, or both, is no longer a copy of the spec.
    Gone,
    /// Not two different copies of one spec; nothing is opened.
    OtherSpec,
}

/// R4 for a divergence: `a` and `b`, with the content hash each has now (`None`: the copy is
/// gone), must be two copies of the same spec whose contents still differ.
pub fn resolve_pair(
    a: &CopyIdentity,
    now_a: Option<&str>,
    b: &CopyIdentity,
    now_b: Option<&str>,
) -> PairResolution {
    if a == b || (&a.project, &a.spec) != (&b.project, &b.spec) {
        return PairResolution::OtherSpec;
    }
    match (now_a, now_b) {
        (Some(x), Some(y)) if x == y => PairResolution::Converged,
        (Some(_), Some(_)) => PairResolution::Diverged {
            a: a.clone(),
            b: b.clone(),
        },
        _ => PairResolution::Gone,
    }
}
