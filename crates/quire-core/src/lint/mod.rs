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

use crate::fingerprint::Fingerprint;
use crate::scope::{Dir, Refusal, ScopeError};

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
    /// Version of each of `files`: the fingerprint of the bytes that were read (LED-03), so a
    /// result is never taken for one of a newer or older text.
    pub versions: BTreeMap<String, Fingerprint>,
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
    /// A named pipe, socket or device in the place of a file: it is never read (MSG-04), so the
    /// lint is incomplete.
    Special,
    /// The spec folder itself was not listed: it leads out of the project (ESC-03).
    Refused(Refusal),
}

impl SkipReason {
    /// Whether what was left out was meant to be read, so the lint of the spec is incomplete.
    pub fn is_failure(&self) -> bool {
        match self {
            Self::TooLarge | Self::NotText => false,
            Self::Unreadable(_) | Self::Special | Self::Refused(_) => true,
        }
    }
}

/// A file left out of the lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: SkipReason,
}

impl SpecInput {
    /// Whether some file, or the folder, could not be read at all (not merely too large or
    /// binary).
    pub fn is_incomplete(&self) -> bool {
        self.skipped.iter().any(|s| s.reason.is_failure())
    }
}

/// Larger files are skipped, like the index does (A8).
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The text of `path` and the version of its bytes; `Ok(None)` when it is missing, a folder, or
/// not a file of the worktree
/// `root` (a link out of it or a broken link, C4a). The file is opened through the scope reader
/// and only the open file is read, so a link pointed out of the worktree after the check is
/// never read (SCP-04, SCP-05). The reader refuses a folder, named pipe, socket or device
/// without waiting on it, and the size is the open file's.
fn read_text(root: &Path, path: &Path) -> Result<Option<(String, Fingerprint)>, SkipReason> {
    use std::io::Read;
    let unreadable = |e: std::io::Error| SkipReason::Unreadable(e.to_string());
    let (mut file, _, meta) = match crate::scope::open_checked_meta(root, path) {
        Ok(opened) => opened,
        Err(ScopeError::Outside | ScopeError::Broken | ScopeError::Missing) => return Ok(None),
        // A folder named `*.md` is no file of the spec.
        Err(ScopeError::NotAFile) if path.is_dir() => return Ok(None),
        Err(ScopeError::NotAFile) => return Err(SkipReason::Special),
        // Gone between the listing and the read: as if it was never there.
        Err(ScopeError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(ScopeError::Io(e)) => return Err(unreadable(e)),
        Err(e @ (ScopeError::Changed | ScopeError::NotAFolder)) => {
            return Err(SkipReason::Unreadable(e.to_string()));
        }
    };
    if meta.len() > MAX_BYTES {
        return Err(SkipReason::TooLarge);
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(unreadable)?;
    let version = Fingerprint::of_bytes(&bytes);
    String::from_utf8(bytes)
        .map(|t| Some((t.trim_start_matches('\u{feff}').to_owned(), version)))
        .map_err(|_| SkipReason::NotText)
}

impl SpecInput {
    /// Reads the Markdown files of `dir` and the `STATE.md` of `repo_root`. Unreadable, binary
    /// or oversized files are left out and listed in [`SpecInput::skipped`], and so is the folder
    /// itself when it leads out of `repo_root` or cannot be listed (ESC-01). Reads only.
    pub fn read(dir: &Path, repo_root: &Path) -> Self {
        let mut files = BTreeMap::new();
        let mut versions = BTreeMap::new();
        let mut skipped = Vec::new();
        let mut keep = |path: PathBuf, read: Result<Option<_>, SkipReason>| match read {
            Ok(found) => found,
            Err(reason) => {
                skipped.push(Skipped { path, reason });
                None
            }
        };
        match Dir::open(repo_root, dir).and_then(|d| Ok(d.entries()?)) {
            Ok(entries) => {
                for (name, _) in entries {
                    let path = dir.join(&name);
                    let name = name.to_string_lossy().into_owned();
                    if !name.to_ascii_lowercase().ends_with(".md")
                        || crate::write::is_quire_temp(&name)
                    {
                        continue;
                    }
                    if let Some((text, version)) = keep(path.clone(), read_text(repo_root, &path)) {
                        versions.insert(name.clone(), version);
                        files.insert(name, text);
                    }
                }
            }
            Err(e) => {
                let reason = e.refusal().map_or_else(
                    || SkipReason::Unreadable(e.to_string()),
                    SkipReason::Refused,
                );
                keep(dir.to_path_buf(), Err(reason));
            }
        }
        let state_path = repo_root.join(".specs").join("STATE.md");
        let state =
            keep(state_path.clone(), read_text(repo_root, &state_path)).map(|(text, _)| text);
        Self {
            dir: dir.to_path_buf(),
            repo_root: repo_root.to_path_buf(),
            files,
            versions,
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

/// Why a reference or a link does not work, in plain English (MSG-03). The code itself goes only
/// in `params.reason`, where scripts read it.
fn reason_en(code: &str, lines: &str) -> String {
    match code {
        "missing_definition" => "it is not defined",
        "missing_file" => "the file does not exist",
        "not_a_file" => "it points to a folder or a special file, not to a file",
        "line_out_of_range" => {
            return match lines {
                "1" => "the line is past the end of the file, which has 1 line".to_owned(),
                n => format!("the line is past the end of the file, which has {n} lines"),
            };
        }
        "outside_repo" => {
            "it leads outside the repository, and Quire only accepts relative paths that stay \
             inside it"
        }
        "no_state_file" => "this repository has no .specs/STATE.md",
        "missing_anchor" => "the section does not exist in the file",
        _ => "Quire could not follow it",
    }
    .to_owned()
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
        Rule::BrokenReference => format!(
            "the reference {} does not work: {}",
            get("key"),
            reason_en(get("reason"), get("lines"))
        ),
        Rule::DeadLink => format!(
            "the link to {} does not work: {}",
            get("target"),
            reason_en(get("reason"), get("lines"))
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

// The tests here build symlinks and named pipes, so the module is Unix-only.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// C4a (SCP-02, SCP-04, SCP-05): a Markdown file of the spec and `STATE.md` are links inside
    /// the worktree when they are checked and are pointed out of it between the open and the
    /// second check. The lint never gets the outside text.
    #[cfg(unix)]
    #[test]
    fn files_swapped_out_of_the_worktree_are_not_linted() {
        use std::fs;
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let (work, away) = (tmp.path().join("work"), tmp.path().join("away"));
        let dir = work.join(".specs/features/acme-1");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(work.join("notes")).unwrap();
        fs::create_dir_all(&away).unwrap();
        fs::write(dir.join("spec.md"), "# Spec\n").unwrap();
        fs::write(work.join("notes/design.md"), "# Inside\n").unwrap();
        fs::write(work.join("notes/STATE.md"), "# Inside\n").unwrap();
        fs::write(away.join("secret.md"), "# OUTSIDE-MARKER\n").unwrap();
        let links = [dir.join("design.md"), work.join(".specs/STATE.md")];
        symlink(work.join("notes/design.md"), &links[0]).unwrap();
        symlink(work.join("notes/STATE.md"), &links[1]).unwrap();

        let (ls, secret) = (links.clone(), away.join("secret.md"));
        let hook = crate::scope::swap_hook::install(move |path, _| {
            if let Some(l) = ls.iter().find(|l| path == l.as_path())
                && fs::read_link(l).is_ok_and(|t| t != secret)
            {
                fs::remove_file(l).unwrap();
                symlink(&secret, l).unwrap();
            }
        });
        let input = SpecInput::read(&dir, &work);
        drop(hook);
        for l in &links {
            assert_eq!(
                fs::read_link(l).unwrap(),
                away.join("secret.md"),
                "the hook ran"
            );
        }
        assert!(input.files.contains_key("spec.md"));
        assert!(!input.files.contains_key("design.md"), "{:?}", input.files);
        assert_eq!(input.state, None);
        assert!(!format!("{input:?}").contains("OUTSIDE-MARKER"));
    }

    /// A named pipe as a Markdown file of the spec and as `STATE.md` does not hold the lint up:
    /// both are said to be special files, without waiting for a writer (MSG-04). A folder named
    /// `*.md` is no file of the spec, and nothing is said about it.
    #[test]
    fn named_pipes_do_not_block_the_lint() {
        use crate::scope::pipe;
        use std::fs;
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().to_path_buf();
        let dir = work.join(".specs/features/acme-1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("spec.md"), "# Spec\n").unwrap();
        fs::create_dir_all(dir.join("notes.md")).unwrap();
        let pipes = [dir.join("design.md"), work.join(".specs/STATE.md")];
        pipes.iter().for_each(|p| pipe::make(p));

        let input = pipe::within(move || SpecInput::read(&dir, &work));
        assert_eq!(input.files.keys().collect::<Vec<_>>(), ["spec.md"]);
        assert_eq!(input.state, None);
        let skipped = pipes.map(|path| Skipped {
            path,
            reason: SkipReason::Special,
        });
        assert_eq!(input.skipped, skipped);
        assert!(input.is_incomplete());
    }
}
