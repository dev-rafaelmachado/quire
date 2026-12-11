//! R4: acting on a reason resolves its origin again, in the same copy, by a stable key (TRG-07).
//!
//! Keys: a gate by its date, level, command and head; a lint problem by file, rule and
//! parameters; the blocker by its text; a task by its id; a file by its name. The same place →
//! `Found`; exactly one match elsewhere → `Moved`; none → `Gone`; several → `Ambiguous`. An
//! input of another copy is refused: there is never a silent jump to another copy.

use serde::Serialize;

use super::{CopyInput, Origin, Signal, SignalKind, SummaryInput, evaluate, task_origin};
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
    /// No longer there (or the copy is gone): warn and refresh the queue.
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
    if signal.copy != copy.identity {
        return Resolution::OtherCopy;
    }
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
        Origin::File { file, .. } => same_kind(signal.kind, copy)
            .filter(|o| matches!(o, Origin::File { file: f, .. } if f == file))
            .collect(),
        Origin::Compare { .. } => same_kind(signal.kind, copy).collect(),
        Origin::Changed { file } => copy
            .changed
            .iter()
            .flat_map(|c| &c.files)
            .filter(|f| *f == file)
            .map(|f| Origin::Changed { file: f.clone() })
            .collect(),
    };
    locate(old, candidates)
}

/// Origins of the reasons of `kind` in `copy`, computed again.
fn same_kind(kind: SignalKind, copy: &CopyInput) -> impl Iterator<Item = Origin> {
    evaluate(copy)
        .signals
        .into_iter()
        .filter(move |s| s.kind == kind)
        .map(|s| s.origin)
}
