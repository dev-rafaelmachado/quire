//! The rules of LNT-02. Each one fires only when the spec has the structure it checks
//! (LNT-06): requirement rules need the preset's ids, task rules a `tasks.md` read as phases,
//! the evidence rule a `validation.md`, the progress rule the summary's progress table. Prose
//! tokens never produce a problem (TD-39); only structured uses do.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use regex::Regex;

use super::{Rule, SpecInput};
use crate::parse;
use crate::preset::{Preset, TasksGrammar};
use crate::refs::{self, FileRole, Occurrence, RefKind, Role};

/// `(rule, file, line, message parameters)`.
pub(super) type Found = (Rule, String, usize, BTreeMap<String, String>);

fn params(pairs: &[(&str, String)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// Line of `**name**` inside the detail section that starts at `heading` (1-based), or the
/// heading itself when the field is not found.
fn field_line(tasks_md: &str, heading: usize, name: &str) -> usize {
    for (i, line) in tasks_md.lines().enumerate().skip(heading) {
        let t = line.trim_start();
        if t.starts_with("### ") || t.starts_with("## ") {
            break;
        }
        if parse::bold_field(line).is_some_and(|(n, _)| n == name) {
            return i + 1;
        }
    }
    heading
}

/// Leading number of a progress row's phase cell (`1: Fundações` → 1).
fn row_number(phase: &str) -> Option<u32> {
    let digits: String = phase
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

pub(super) fn run(input: &SpecInput, preset: &Preset) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let grammar = preset.references();
    let occurrences: BTreeMap<&str, Vec<Occurrence>> = input
        .files
        .iter()
        .map(|(name, text)| {
            (
                name.as_str(),
                refs::extract(text, FileRole::of(name), &grammar),
            )
        })
        .collect();
    let structured = |file: &str| -> Vec<&Occurrence> {
        occurrences
            .get(file)
            .map(|o| {
                o.iter()
                    .filter(|o| o.kind == RefKind::Requirement && o.role == Role::Use)
                    .collect()
            })
            .unwrap_or_default()
    };
    let ids = preset.id_pattern.is_some();
    let defs = occurrences
        .get("spec.md")
        .map(|o| refs::definitions(o, RefKind::Requirement))
        .unwrap_or_default();

    if ids {
        for (id, lines) in &defs {
            for line in lines.iter().skip(1) {
                out.push((
                    Rule::DuplicateId,
                    "spec.md".into(),
                    *line,
                    params(&[("id", id.clone()), ("first", lines[0].to_string())]),
                ));
            }
        }
        for file in ["tasks.md", "validation.md"] {
            for o in structured(file) {
                if !defs.contains_key(&o.key) {
                    out.push((
                        Rule::UnknownId,
                        file.into(),
                        o.line,
                        params(&[("id", o.key.clone())]),
                    ));
                }
            }
        }
    }

    if let (Some(tasks_md), TasksGrammar::Phases) = (input.files.get("tasks.md"), preset.tasks) {
        let doc = parse::tasks(tasks_md, preset.id_pattern.as_ref());
        if !doc.phases.is_empty() {
            let known: BTreeSet<&str> = doc
                .phases
                .iter()
                .flat_map(|p| p.tasks.iter().map(|t| t.id.as_str()))
                .chain(doc.details.iter().map(|d| d.id.as_str()))
                .collect();
            static TASK_REF: OnceLock<Option<Regex>> = OnceLock::new();
            let task_ref = TASK_REF
                .get_or_init(|| Regex::new(r"\bT\d+\b").ok())
                .as_ref();
            for d in &doc.details {
                let has = |name: &str| d.fields.iter().any(|f| f.name == name);
                if let (Some(re), Some(f)) =
                    (task_ref, d.fields.iter().find(|f| f.name == "Depende de"))
                {
                    for dep in re.find_iter(&f.text).map(|m| m.as_str()) {
                        if !known.contains(dep) {
                            let line = field_line(tasks_md, d.line, "Depende de");
                            out.push((
                                Rule::UnknownDependency,
                                "tasks.md".into(),
                                line,
                                params(&[("task", d.id.clone()), ("dependency", dep.to_owned())]),
                            ));
                        }
                    }
                }
                if ids && !has("Requirement") {
                    out.push((
                        Rule::TaskWithoutRequirement,
                        "tasks.md".into(),
                        d.line,
                        params(&[("task", d.id.clone())]),
                    ));
                }
                if !has("Pronto quando") {
                    out.push((
                        Rule::TaskWithoutDoneWhen,
                        "tasks.md".into(),
                        d.line,
                        params(&[("task", d.id.clone())]),
                    ));
                }
            }
            // Only a spec that traces requirements in its tasks can miss one (LNT-06).
            let traced = doc
                .details
                .iter()
                .any(|d| d.fields.iter().any(|f| f.name == "Requirement"));
            if ids && traced {
                let cited: BTreeSet<&str> = doc
                    .phases
                    .iter()
                    .flat_map(|p| {
                        p.tasks
                            .iter()
                            .flat_map(|t| t.requirements.iter().map(String::as_str))
                    })
                    .collect();
                for (id, lines) in &defs {
                    if !cited.contains(id.as_str()) {
                        out.push((
                            Rule::CriterionWithoutTask,
                            "spec.md".into(),
                            lines[0],
                            params(&[("id", id.clone())]),
                        ));
                    }
                }
            }
            if let Some(summary) = input.files.get("summary.md") {
                let numbered = doc.phases.iter().all(|p| p.number.is_some());
                for (i, row) in parse::summary_progress(summary).iter().enumerate() {
                    let phase = if numbered {
                        row_number(&row.phase)
                            .and_then(|n| doc.phases.iter().find(|p| p.number == Some(n)))
                    } else {
                        doc.phases.get(i)
                    };
                    let Some(phase) = phase else { continue };
                    let done = phase.tasks.iter().filter(|t| t.done).count();
                    let total = phase.tasks.len();
                    if (row.done as usize, row.total as usize) != (done, total) {
                        out.push((
                            Rule::ProgressMismatch,
                            "summary.md".into(),
                            row.line,
                            params(&[
                                ("phase", row.phase.clone()),
                                ("summary", format!("{}/{}", row.done, row.total)),
                                ("tasks", format!("{done}/{total}")),
                            ]),
                        ));
                    }
                }
            }
        }
    }

    if ids && input.files.contains_key("validation.md") {
        let rows: BTreeSet<&str> = structured("validation.md")
            .iter()
            .map(|o| o.key.as_str())
            .collect();
        for (id, lines) in &defs {
            if !rows.contains(id.as_str()) {
                out.push((
                    Rule::CriterionWithoutEvidence,
                    "spec.md".into(),
                    lines[0],
                    params(&[("id", id.clone())]),
                ));
            }
        }
    }

    // Decisions, paths and links of every Markdown file.
    let state = input.state.as_ref().map(|t| {
        refs::definitions(
            &refs::extract(t, FileRole::State, &grammar),
            RefKind::Decision,
        )
    });
    for (name, occ) in &occurrences {
        let from = input.dir.join(name);
        for o in occ {
            let broken = match o.kind {
                RefKind::Decision if o.role == Role::Use => {
                    refs::resolve_decision(state.as_ref(), &o.key).err()
                }
                RefKind::FileLine => {
                    refs::resolve_file_line_in(&input.repo_root, &input.dir, &o.key).err()
                }
                RefKind::Link => {
                    if let Err(b) = refs::resolve_link(&input.repo_root, &from, &o.key) {
                        out.push((
                            Rule::DeadLink,
                            (*name).to_owned(),
                            o.line,
                            params(&[("target", o.key.clone()), ("reason", b.code().to_owned())]),
                        ));
                    }
                    None
                }
                _ => None,
            };
            if let Some(b) = broken {
                out.push((
                    Rule::BrokenReference,
                    (*name).to_owned(),
                    o.line,
                    params(&[
                        ("key", o.key.clone()),
                        ("reason", b.code().to_owned()),
                        // The file's length, for "past the end of the file (N lines)".
                        (
                            "lines",
                            match b {
                                refs::Broken::LineOutOfRange { lines } => lines.to_string(),
                                _ => String::new(),
                            },
                        ),
                    ]),
                ));
            }
        }
    }
    out
}
