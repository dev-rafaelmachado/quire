//! The queue: reasons grouped by project and spec (R3), in a stable order (TRG-05, TRG-06).

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use super::{CopyIdentity, CopyReport, Signal, SignalKind, Unknown, Unverifiable, Waiting};

/// The reasons of one copy inside a group, most urgent first. Origins stay per worktree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CopyReasons {
    pub copy: CopyIdentity,
    pub signals: Vec<Signal>,
}

/// One content of the spec and the copies that have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Version {
    pub content_hash: String,
    pub copies: Vec<CopyIdentity>,
}

/// What the single divergence reason of a group opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum DivergenceAction {
    /// Two versions: the pair is opened directly (one copy of each).
    Pair { a: CopyIdentity, b: CopyIdentity },
    /// Three or more versions: the author picks which two to compare.
    Choose,
}

/// The one divergence reason of a group (TRG-05).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Divergence {
    /// Distinct contents, each with its copies; copies with equal content share a version.
    pub versions: Vec<Version>,
    pub action: DivergenceAction,
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub at: Option<i64>,
}

/// One spec of one project that needs the author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct QueueGroup {
    /// Project key (R3).
    pub project: String,
    /// Spec folder.
    pub spec: String,
    /// Lowest weight of its reasons.
    pub weight: u8,
    /// Most recent date of the reasons of that weight.
    #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
    pub at: Option<i64>,
    /// Copies with at least one reason besides divergence, by identity.
    pub copies: Vec<CopyReasons>,
    pub divergence: Option<Divergence>,
}

/// Everything the "Precisa de mim" screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Queue {
    pub groups: Vec<QueueGroup>,
    /// "Esperando outra coisa": tasks of category `ci`, by identity. Not in the queue.
    pub waiting: Vec<Waiting>,
    /// Results left unknown (TRG-02), by identity. Never in the queue.
    pub unknown: Vec<Unknown>,
    /// Done tasks without a commit (E1), by identity. Never in the queue.
    pub unverifiable: Vec<Unverifiable>,
}

/// Groups the reports of every copy and orders the groups: lowest weight, then most recent date
/// of the reasons of that weight, then identity (project, spec), so ties are deterministic.
pub fn build<'a>(reports: impl IntoIterator<Item = &'a CopyReport>) -> Queue {
    let mut specs: BTreeMap<(&str, &str), Vec<&CopyReport>> = BTreeMap::new();
    let mut queue = Queue::default();
    for r in reports {
        specs
            .entry((r.identity.project.as_str(), r.identity.spec.as_str()))
            .or_default()
            .push(r);
        queue.waiting.extend(r.waiting.iter().cloned());
        queue.unknown.extend(r.unknown.iter().cloned());
        queue.unverifiable.extend(r.unverifiable.iter().cloned());
    }
    for ((project, spec), mut copies) in specs {
        copies.sort_by(|a, b| a.identity.cmp(&b.identity));
        if let Some(g) = group(project, spec, &copies) {
            queue.groups.push(g);
        }
    }
    queue.groups.sort_by(|a, b| {
        (a.weight, Reverse(a.at), &a.project, &a.spec).cmp(&(
            b.weight,
            Reverse(b.at),
            &b.project,
            &b.spec,
        ))
    });
    queue
        .waiting
        .sort_by(|a, b| (&a.copy, a.line).cmp(&(&b.copy, b.line)));
    queue
        .unknown
        .sort_by(|a, b| (&a.copy, a.kind, &a.task).cmp(&(&b.copy, b.kind, &b.task)));
    queue
        .unverifiable
        .sort_by(|a, b| (&a.copy, a.line).cmp(&(&b.copy, b.line)));
    queue
}

fn group(project: &str, spec: &str, copies: &[&CopyReport]) -> Option<QueueGroup> {
    let mut reasons = Vec::new();
    let mut diverged_at: Option<Option<i64>> = None;
    for c in copies {
        let (div, rest): (Vec<&Signal>, Vec<&Signal>) = c
            .signals
            .iter()
            .partition(|s| s.kind == SignalKind::Diverged);
        for s in div {
            diverged_at = Some(diverged_at.flatten().max(s.at));
        }
        if !rest.is_empty() {
            reasons.push(CopyReasons {
                copy: c.identity.clone(),
                signals: rest.into_iter().cloned().collect(),
            });
        }
    }
    let divergence = diverged_at.and_then(|at| divergence(copies, at));
    let mut dated: Vec<(u8, Option<i64>)> = reasons
        .iter()
        .flat_map(|c| &c.signals)
        .map(|s| (s.kind.weight(), s.at))
        .collect();
    if let Some(d) = &divergence {
        dated.push((SignalKind::Diverged.weight(), d.at));
    }
    let weight = dated.iter().map(|(w, _)| *w).min()?;
    let at = dated
        .iter()
        .filter(|(w, _)| *w == weight)
        .filter_map(|(_, at)| *at)
        .max();
    Some(QueueGroup {
        project: project.to_owned(),
        spec: spec.to_owned(),
        weight,
        at,
        copies: reasons,
        divergence,
    })
}

/// The copies by content, in identity order; `None` when they all agree.
fn divergence(copies: &[&CopyReport], at: Option<i64>) -> Option<Divergence> {
    let mut versions: Vec<Version> = Vec::new();
    for c in copies {
        match versions
            .iter_mut()
            .find(|v| v.content_hash == c.content_hash)
        {
            Some(v) => v.copies.push(c.identity.clone()),
            None => versions.push(Version {
                content_hash: c.content_hash.clone(),
                copies: vec![c.identity.clone()],
            }),
        }
    }
    let action = match versions.as_slice() {
        [] | [_] => return None,
        [a, b] => DivergenceAction::Pair {
            a: a.copies.first()?.clone(),
            b: b.copies.first()?.clone(),
        },
        _ => DivergenceAction::Choose,
    };
    Some(Divergence {
        versions,
        action,
        at,
    })
}
