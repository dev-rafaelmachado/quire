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
    /// Files that exist but were left out, with the reason (LNT-07): a lint that could not read
    /// a file must not pass as clean. A missing optional file (`STATE.md`) is not listed.
    pub skipped: Vec<Skipped>,
}

/// Why a file was left out of the lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// Larger than the intentional limit, like the index (A8). Not an error.
    TooLarge,
    /// Not UTF-8 text. Not an error.
    NotText,
    /// The system refused to read it (permission, lock, I/O error): the lint is incomplete.
    Unreadable(String),
}

/// A file left out of the lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: SkipReason,
}

impl SpecInput {
    /// Whether some file could not be read at all (not merely too large or binary).
    pub fn is_incomplete(&self) -> bool {
        self.skipped
            .iter()
            .any(|s| matches!(s.reason, SkipReason::Unreadable(_)))
    }
}

/// Larger files are skipped, like the index does (A8).
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The text of `path`; `Ok(None)` when it is missing, not a file, or not a file of the worktree
/// `root` (a link out of it or a broken link, C4a).
fn read_text(root: &Path, path: &Path) -> Result<Option<String>, SkipReason> {
    if !matches!(
        crate::scope::check(root, path),
        crate::scope::Scope::Inside(_)
    ) {
        return Ok(None);
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SkipReason::Unreadable(e.to_string())),
    };
    if !meta.is_file() {
        return Ok(None);
    }
    if meta.len() > MAX_BYTES {
        return Err(SkipReason::TooLarge);
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        // Gone between the listing and the read: as if it was never there.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SkipReason::Unreadable(e.to_string())),
    };
    String::from_utf8(bytes)
        .map(|t| Some(t.trim_start_matches('\u{feff}').to_owned()))
        .map_err(|_| SkipReason::NotText)
}

impl SpecInput {
    /// Reads the Markdown files of `dir` and the `STATE.md` of `repo_root`. Unreadable, binary
    /// or oversized files are left out and listed in [`SpecInput::skipped`]. Reads only.
    pub fn read(dir: &Path, repo_root: &Path) -> Self {
        let mut files = BTreeMap::new();
        let mut skipped = Vec::new();
        let mut keep = |path: PathBuf, read: Result<Option<String>, SkipReason>| match read {
            Ok(text) => text,
            Err(reason) => {
                skipped.push(Skipped { path, reason });
                None
            }
        };
        match std::fs::read_dir(dir) {
            Ok(entries) => {
                for e in entries {
                    let e = match e {
                        Ok(e) => e,
                        Err(err) => {
                            keep(
                                dir.to_path_buf(),
                                Err(SkipReason::Unreadable(err.to_string())),
                            );
                            continue;
                        }
                    };
                    let name = e.file_name().to_string_lossy().into_owned();
                    if !name.to_ascii_lowercase().ends_with(".md")
                        || crate::write::is_quire_temp(&name)
                    {
                        continue;
                    }
                    let path = e.path();
                    if let Some(text) = keep(path.clone(), read_text(repo_root, &path)) {
                        files.insert(name, text);
                    }
                }
            }
            Err(err) => {
                keep(
                    dir.to_path_buf(),
                    Err(SkipReason::Unreadable(err.to_string())),
                );
            }
        }
        let state_path = repo_root.join(".specs").join("STATE.md");
        let state = keep(state_path.clone(), read_text(repo_root, &state_path));
        Self {
            dir: dir.to_path_buf(),
            repo_root: repo_root.to_path_buf(),
            files,
            state,
            skipped,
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
