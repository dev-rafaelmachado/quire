//! The difference between the `spec.md` of two copies, by requirement (SKI-55).
//!
//! Which lines belong to each id comes from [`criteria::read`]. A criterion changed when its text
//! differs after line ends, repeated spaces and its list number are ignored (DIF-02): moving it
//! is not a change, and a renumbered id is one removed and one added, with no guess about it.
//!
//! An empty list never says that the copies are equal (DIF-04): [`RequirementChanges::spec_md`]
//! and [`RequirementChanges::outside_changed`] say what happened to the rest of the file, and
//! nothing here looks at the other files of the spec. Reads only, and only inside each worktree.

use std::path::Path;

use serde::Serialize;

use crate::criteria::{self, Criteria, Criterion};
use crate::preset::Preset;
use crate::scope::{self, ScopeError};

/// One of the copies: the folder of the spec and the worktree that limits the reads.
#[derive(Debug, Clone, Copy)]
pub struct SpecCopy<'a> {
    pub worktree: &'a Path,
    pub dir: &'a Path,
    /// `None` on a detached HEAD or outside git.
    pub branch: Option<&'a str>,
}

/// The pair has an order: "Antes" and "Depois".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum PairSide {
    Before,
    After,
}

/// First and last line of a criterion in one copy, 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LineRange {
    pub first: u32,
    pub last: u32,
}

/// A requirement only in one copy, or with another text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequirementItem {
    pub id: String,
    /// The whole criterion on one line, from "Depois"; from "Antes" when it was removed.
    pub text: String,
    /// Where it is in "Antes": `None` when it is new.
    pub before: Option<LineRange>,
    /// Where it is in "Depois": `None` when it was removed.
    pub after: Option<LineRange>,
}

/// An id that appears more than once in a copy, so it was not compared (DIF-05).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RepeatedRequirement {
    pub id: String,
    /// The copies where it repeats, "Antes" first. Never empty.
    pub repeated_in: Vec<PairSide>,
    /// Every place of the id in each copy; a copy may have one or none.
    pub before: Vec<LineRange>,
    pub after: Vec<LineRange>,
}

/// How the two `spec.md` files relate as files, whatever the lists say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SpecMdRelation {
    /// The same text; only line ends may differ, as in the line diff.
    Identical,
    /// The line diff shows something, but it is only spaces, blank lines, or the position
    /// and the list number of criteria.
    LayoutOnly,
    Different,
}

/// What the comparison found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequirementChanges {
    /// In both copies with another text, in the order of "Depois".
    pub changed: Vec<RequirementItem>,
    /// Only in "Depois", in its order.
    pub added: Vec<RequirementItem>,
    /// Only in "Antes", in its order.
    pub removed: Vec<RequirementItem>,
    pub repeated: Vec<RepeatedRequirement>,
    /// "Há mudanças fora dos requisitos" (DIF-04).
    pub outside_changed: bool,
    pub spec_md: SpecMdRelation,
}

/// Why the `spec.md` of a copy was not read (DIF-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SpecMdProblem {
    /// "Sem spec.md".
    Missing,
    /// The link leads out of the worktree, so it was not followed.
    OutsideWorktree,
    /// A broken link, an I/O error or a file that is not UTF-8 text.
    Unreadable,
}

/// A copy whose `spec.md` could not be compared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct UnreadSpecMd {
    pub side: PairSide,
    pub branch: Option<String>,
    pub problem: SpecMdProblem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RequirementOutcome {
    Compared {
        changes: RequirementChanges,
    },
    /// Both files were read and neither has a requirement id. When only one has ids they are
    /// compared: all of them are new, or removed.
    NoIds,
    /// At least one `spec.md` was not read; "Antes" first.
    NotRead {
        unread: Vec<UnreadSpecMd>,
    },
}

/// The summary of a pair of copies. Reasons not to compare are part of the result, not errors, so
/// they never stop the file list and the line diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequirementDiff {
    pub before_branch: Option<String>,
    pub after_branch: Option<String>,
    pub outcome: RequirementOutcome,
}

/// Reads the `spec.md` of both copies and compares their requirements (DIF-01).
pub fn compare(before: &SpecCopy, after: &SpecCopy, preset: &Preset) -> RequirementDiff {
    let outcome = match (read(before), read(after)) {
        (Ok(b), Ok(a)) => compare_text(&b, &a, preset),
        (b, a) => {
            let sides = [
                (PairSide::Before, before, b.err()),
                (PairSide::After, after, a.err()),
            ];
            RequirementOutcome::NotRead {
                unread: sides
                    .into_iter()
                    .filter_map(|(side, copy, problem)| {
                        Some(UnreadSpecMd {
                            side,
                            branch: copy.branch.map(str::to_owned),
                            problem: problem?,
                        })
                    })
                    .collect(),
            }
        }
    };
    RequirementDiff {
        before_branch: before.branch.map(str::to_owned),
        after_branch: after.branch.map(str::to_owned),
        outcome,
    }
}

fn read(copy: &SpecCopy) -> Result<String, SpecMdProblem> {
    let bytes = scope::read(copy.worktree, &copy.dir.join("spec.md")).map_err(|e| match e {
        ScopeError::Missing => SpecMdProblem::Missing,
        ScopeError::Outside => SpecMdProblem::OutsideWorktree,
        _ => SpecMdProblem::Unreadable,
    })?;
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        _ => Err(SpecMdProblem::Unreadable),
    }
}

/// Compares two `spec.md` texts.
pub fn compare_text(before: &str, after: &str, preset: &Preset) -> RequirementOutcome {
    let parse = |text: &str| {
        criteria::read(text.strip_prefix('\u{feff}').unwrap_or(text), preset).unwrap_or_default()
    };
    let (b, a) = (parse(before), parse(after));
    if b.by_id.is_empty() && a.by_id.is_empty() {
        return RequirementOutcome::NoIds;
    }

    let mut changed = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut repeated = Vec::new();
    let mut repeated_differ = false;
    let only_in_before = b.order.iter().filter(|id| !a.by_id.contains_key(*id));
    for id in a.order.iter().chain(only_in_before) {
        let (old, new) = (places(&b, id), places(&a, id));
        let item = |from: &Criterion| RequirementItem {
            id: id.clone(),
            text: from.text.clone(),
            before: old.first().map(range),
            after: new.first().map(range),
        };
        match (old, new) {
            ([], [n]) => added.push(item(n)),
            ([o], []) => removed.push(item(o)),
            ([o], [n]) => {
                if o.normalized != n.normalized {
                    changed.push(item(n));
                }
            }
            _ => {
                repeated_differ |= !old
                    .iter()
                    .map(|c| &c.normalized)
                    .eq(new.iter().map(|c| &c.normalized));
                repeated.push(RepeatedRequirement {
                    id: id.clone(),
                    repeated_in: [(PairSide::Before, old), (PairSide::After, new)]
                        .into_iter()
                        .filter(|(_, places)| places.len() > 1)
                        .map(|(side, _)| side)
                        .collect(),
                    before: old.iter().map(range).collect(),
                    after: new.iter().map(range).collect(),
                });
            }
        }
    }

    let outside_changed = b.outside != a.outside;
    let same_text = before.replace("\r\n", "\n") == after.replace("\r\n", "\n");
    let spec_md = if same_text {
        SpecMdRelation::Identical
    } else if outside_changed
        || repeated_differ
        || !(changed.is_empty() && added.is_empty() && removed.is_empty())
    {
        SpecMdRelation::Different
    } else {
        SpecMdRelation::LayoutOnly
    };
    RequirementOutcome::Compared {
        changes: RequirementChanges {
            changed,
            added,
            removed,
            repeated,
            outside_changed,
            spec_md,
        },
    }
}

fn places<'a>(criteria: &'a Criteria, id: &str) -> &'a [Criterion] {
    criteria
        .by_id
        .get(id)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn range(c: &Criterion) -> LineRange {
    let n = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    LineRange {
        first: n(c.lines.first().copied().unwrap_or(c.line)),
        last: n(c.lines.last().copied().unwrap_or(c.line)),
    }
}
