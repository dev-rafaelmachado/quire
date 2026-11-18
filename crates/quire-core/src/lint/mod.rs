//! Structure lint of a spec folder (LNT-01..LNT-08, PRG-02; TD-29, TD-39).
//!
//! Pure and read-only: [`lint`] takes the files of one spec read from disk ([`SpecInput`]) and
//! returns problems; nothing is written, and the index is not needed, so `quire lint` runs on a
//! fresh clone. Every rule has a stable name and a default severity, and fires only on the
//! structures the preset recognizes (LNT-06). Messages are codes with parameters: the UI
//! translates them, and [`message_en`] is the English text of the CLI.

mod config;
mod rules;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use config::{Levels, LintWarning};

/// How much a problem matters (LNT-03). `Off` silences a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Severity {
    Error,
    Warning,
    Info,
    Off,
}

impl Severity {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "error" => Self::Error,
            "warning" => Self::Warning,
            "info" => Self::Info,
            "off" => Self::Off,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Off => "off",
        }
    }
}

/// The rules of LNT-02, with stable names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Rule {
    DuplicateId,
    UnknownId,
    UnknownDependency,
    CriterionWithoutTask,
    TaskWithoutRequirement,
    TaskWithoutDoneWhen,
    BrokenReference,
    DeadLink,
    ProgressMismatch,
    CriterionWithoutEvidence,
}

impl Rule {
    pub const ALL: [Rule; 10] = [
        Rule::DuplicateId,
        Rule::UnknownId,
        Rule::UnknownDependency,
        Rule::CriterionWithoutTask,
        Rule::TaskWithoutRequirement,
        Rule::TaskWithoutDoneWhen,
        Rule::BrokenReference,
        Rule::DeadLink,
        Rule::ProgressMismatch,
        Rule::CriterionWithoutEvidence,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::DuplicateId => "duplicate-id",
            Self::UnknownId => "unknown-id",
            Self::UnknownDependency => "unknown-dependency",
            Self::CriterionWithoutTask => "criterion-without-task",
            Self::TaskWithoutRequirement => "task-without-requirement",
            Self::TaskWithoutDoneWhen => "task-without-done-when",
            Self::BrokenReference => "broken-reference",
            Self::DeadLink => "dead-link",
            Self::ProgressMismatch => "progress-mismatch",
            Self::CriterionWithoutEvidence => "criterion-without-evidence",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == s)
    }

    /// Conservative defaults (TD-29): errors only for what is certainly broken.
    pub fn default_severity(self) -> Severity {
        match self {
            Self::DuplicateId | Self::UnknownId | Self::UnknownDependency => Severity::Error,
            Self::CriterionWithoutEvidence => Severity::Info,
            _ => Severity::Warning,
        }
    }
}

/// One problem: where, which rule, how severe, and the parameters of its message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Problem {
    pub rule: Rule,
    pub severity: Severity,
    /// File name in the spec folder.
    pub file: String,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub line: usize,
    /// Message parameters, e.g. `id`, `task`, `reason`.
    pub params: BTreeMap<String, String>,
}

/// The files of one spec, read from disk: its Markdown files and the repository's `STATE.md`.
#[derive(Debug, Clone, Default)]
pub struct SpecInput {
    pub dir: PathBuf,
    pub repo_root: PathBuf,
    /// Markdown files of the folder, by name.
    pub files: BTreeMap<String, String>,
    /// `.specs/STATE.md` of the repository, if any.
    pub state: Option<String>,
}

/// Larger files are skipped, like the index does (A8).
const MAX_BYTES: u64 = 4 * 1024 * 1024;

fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    String::from_utf8(bytes)
        .ok()
        .map(|t| t.trim_start_matches('\u{feff}').to_owned())
}

impl SpecInput {
    /// Reads the Markdown files of `dir` and the `STATE.md` of `repo_root`. Unreadable, binary
    /// or oversized files are skipped. Reads only.
    pub fn read(dir: &Path, repo_root: &Path) -> Self {
        let mut files = BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.to_ascii_lowercase().ends_with(".md") || crate::write::is_quire_temp(&name)
                {
                    continue;
                }
                if let Some(text) = read_text(&e.path()) {
                    files.insert(name, text);
                }
            }
        }
        Self {
            dir: dir.to_path_buf(),
            repo_root: repo_root.to_path_buf(),
            files,
            state: read_text(&repo_root.join(".specs").join("STATE.md")),
        }
    }
}

/// Lints one spec (LNT-02): every rule whose level is not `off`, in file and line order.
pub fn lint(input: &SpecInput, preset: &crate::preset::Preset, levels: &Levels) -> Vec<Problem> {
    let mut out: Vec<Problem> = rules::run(input, preset)
        .into_iter()
        .filter_map(|(rule, file, line, params)| {
            let severity = levels.of(rule);
            (severity != Severity::Off).then_some(Problem {
                rule,
                severity,
                file,
                line,
                params,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        (&a.file, a.line, a.rule, &a.params).cmp(&(&b.file, b.line, b.rule, &b.params))
    });
    // The same reference twice on one line is one problem.
    out.dedup();
    out
}

/// The English message of a problem (the CLI's; the UI translates the rule and parameters).
pub fn message_en(p: &Problem) -> String {
    let get = |k: &str| p.params.get(k).map_or("", String::as_str);
    match p.rule {
        Rule::DuplicateId => format!(
            "{} is defined more than once (first on line {})",
            get("id"),
            get("first")
        ),
        Rule::UnknownId => format!("{} is not defined in spec.md", get("id")),
        Rule::UnknownDependency => format!(
            "{} depends on {}, which does not exist",
            get("task"),
            get("dependency")
        ),
        Rule::CriterionWithoutTask => format!("no task cites {}", get("id")),
        Rule::TaskWithoutRequirement => format!("{} has no Requirement field", get("task")),
        Rule::TaskWithoutDoneWhen => format!("{} has no Pronto quando field", get("task")),
        Rule::BrokenReference => format!("{} does not resolve ({})", get("key"), get("reason")),
        Rule::DeadLink => format!(
            "link to {} does not resolve ({})",
            get("target"),
            get("reason")
        ),
        Rule::ProgressMismatch => format!(
            "phase {}: summary.md says {}, tasks.md has {}",
            get("phase"),
            get("summary"),
            get("tasks")
        ),
        Rule::CriterionWithoutEvidence => format!("{} has no row in validation.md", get("id")),
    }
}
