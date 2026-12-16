//! "Copiar contexto" (SKI-44): the plain text that describes a spec, a task or a criterion of one
//! copy, ready to be reviewed and copied by the interface.
//!
//! - Only the planned fields, only from the selected copy, read through the scope reader
//!   (CTX-07): a file that leads out of the worktree is named, not read. The files a spec refers
//!   to are never quoted, only their `path:line`.
//! - The finished text goes through [`redact`]: titles, free text and references alike. The one
//!   absolute path that may appear is the worktree folder, written here when the caller asks for
//!   it (CTX-02), after the filter; the option opens no door for a path that the source brings.
//! - [`CopyContext::version`] covers every file that was read and the text itself, so
//!   [`freshness`] can say that the source changed since the review (CTX-05).
//!
//! The module writes nothing and knows no clipboard: the interface copies `text` as it is.
//! The labels are here, in the two languages of the app, because the text leaves the app as one
//! piece that has to be filtered and versioned whole; the interface says which language it shows.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::criteria::{self, Criteria, Criterion};
use crate::fingerprint::Fingerprint;
use crate::index::{self, InstanceMeta};
use crate::inspect::{self, LeakKind};
use crate::parse::{self, Fence, TasksDoc};
use crate::preset::{Preset, TasksGrammar};
use crate::redact::{self, Hidden, HiddenKind, Known};
use crate::refs::{self, Broken, FileRole, Occurrence, RefKind};
use crate::scope::{self, Dir, Item, ScopeError};
use crate::status::{TasksStatus, tasks_status};

/// What to describe.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ContextTarget {
    Spec,
    Task { id: String },
    Criterion { id: String },
}

/// The language of the labels: the one the interface is showing. `pt-BR` is the source and `en`
/// its mirror, as in the catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Locale {
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "en")]
    En,
}

/// Options of one preview. `absolute_path` starts off in every preview (CTX-02): nothing here
/// remembers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ContextOptions {
    pub locale: Locale,
    /// Adds the absolute path of the selected copy, and nothing else.
    #[serde(default)]
    pub absolute_path: bool,
}

/// The selected copy.
#[derive(Debug, Clone, Copy)]
pub struct ContextSource<'a> {
    /// Root of the worktree: nothing outside it is read.
    pub worktree: &'a Path,
    /// The spec folder.
    pub dir: &'a Path,
    /// Files of the spec folder, as the index lists them.
    pub files: &'a [String],
    pub preset: &'a Preset,
    pub repository: &'a str,
    /// `None` when HEAD is detached.
    pub branch: Option<&'a str>,
    /// Places of this machine (see [`crate::inspect::find`]).
    pub places: &'a [(LeakKind, String)],
}

/// A file of the spec that could not be used, and why (a stable code of [`ScopeError`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct UnreadFile {
    /// Relative to the copy.
    pub path: String,
    pub reason: String,
}

/// The finished text and what the preview says about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CopyContext {
    /// Copied exactly as it is (CTX-04).
    pub text: String,
    /// Opaque: hand it back to know whether the source is still the reviewed one (CTX-05).
    pub version: String,
    /// Files of the copy that were read, relative to it.
    pub files: Vec<String>,
    pub unread: Vec<UnreadFile>,
    /// What was hidden, by kind: never the value.
    pub hidden: Vec<Hidden>,
    /// References that do not resolve in this copy.
    pub unresolved: u32,
    /// References that lead out of the worktree: they were not read (CTX-07).
    pub outside_references: u32,
    /// The task names no requirement (CTX-06).
    pub without_criterion: bool,
}

/// Whether a reviewed text still matches its source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ContextFreshness {
    /// What was reviewed can be copied.
    Current,
    /// The source changed: refresh and review again before copying.
    Stale,
    /// The text can no longer be built: the task is gone, the file is unreadable.
    Unavailable { reason: String },
}

#[derive(Debug, Error)]
pub enum ContextError {
    #[error("no task with this id in this copy")]
    TaskNotFound,
    #[error("no criterion with this id in this copy")]
    CriterionNotFound,
    /// The file that holds the target cannot be read.
    #[error(transparent)]
    Scope(#[from] ScopeError),
}

impl ContextError {
    /// Stable code, translated by the interface.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TaskNotFound => "task_not_found",
            Self::CriterionNotFound => "criterion_not_found",
            Self::Scope(e) => e.code(),
        }
    }
}

/// Labels of the text. Both languages fill every field, or it does not compile.
struct Labels {
    context_spec: &'static str,
    context_task: &'static str,
    context_criterion: &'static str,
    repository: &'static str,
    copy: &'static str,
    detached: &'static str,
    file: &'static str,
    folder: &'static str,
    absolute: &'static str,
    status: &'static str,
    progress: &'static str,
    of: &'static str,
    one_task: &'static str,
    many_tasks: &'static str,
    no_tasks: &'static str,
    next: &'static str,
    none: &'static str,
    requirements: &'static str,
    no_requirements: &'static str,
    task: &'static str,
    criterion: &'static str,
    depends_on: &'static str,
    dependency_done: &'static str,
    dependency_open: &'static str,
    done_when: &'static str,
    criteria: &'static str,
    without_criterion: &'static str,
    references: &'static str,
    not_found: &'static str,
    outside: &'static str,
    not_a_file: &'static str,
    missing_line: &'static str,
    missing_anchor: &'static str,
    repeated: &'static str,
    unknown: &'static str,
    unread: &'static str,
    unread_missing: &'static str,
    unread_outside: &'static str,
    unread_error: &'static str,
    hidden_secret: &'static str,
    hidden_path: &'static str,
    hidden_remote: &'static str,
}

const PT_BR: Labels = Labels {
    context_spec: "Contexto da spec",
    context_task: "Contexto da tarefa",
    context_criterion: "Contexto do critério",
    repository: "Repositório",
    copy: "Branch · worktree",
    detached: "HEAD destacada",
    file: "Arquivo",
    folder: "Pasta",
    absolute: "Pasta da cópia",
    status: "Status",
    progress: "Progresso",
    of: "de",
    one_task: "tarefa",
    many_tasks: "tarefas",
    no_tasks: "sem tarefas",
    next: "Próxima tarefa",
    none: "nenhuma",
    requirements: "Requisitos",
    no_requirements: "nenhum",
    task: "Tarefa",
    criterion: "Critério",
    depends_on: "Depende de",
    dependency_done: "feita",
    dependency_open: "pendente",
    done_when: "Pronto quando",
    criteria: "Critérios",
    without_criterion: "sem critério vinculado",
    references: "Referências",
    not_found: "não encontrada",
    outside: "fora da worktree, não lida",
    not_a_file: "não é um arquivo",
    missing_line: "linha não encontrada",
    missing_anchor: "seção não encontrada",
    repeated: "id repetido",
    unknown: "desconhecido",
    unread: "Não lido",
    unread_missing: "não encontrado",
    unread_outside: "fora da worktree",
    unread_error: "erro de leitura",
    hidden_secret: "[oculto: segredo]",
    hidden_path: "[oculto: caminho local]",
    hidden_remote: "[oculto: endereço de remoto]",
};

const EN: Labels = Labels {
    context_spec: "Context of spec",
    context_task: "Context of task",
    context_criterion: "Context of criterion",
    repository: "Repository",
    copy: "Branch · worktree",
    detached: "detached HEAD",
    file: "File",
    folder: "Folder",
    absolute: "Folder of the copy",
    status: "Status",
    progress: "Progress",
    of: "of",
    one_task: "task",
    many_tasks: "tasks",
    no_tasks: "no tasks",
    next: "Next task",
    none: "none",
    requirements: "Requirements",
    no_requirements: "none",
    task: "Task",
    criterion: "Criterion",
    depends_on: "Depends on",
    dependency_done: "done",
    dependency_open: "pending",
    done_when: "Done when",
    criteria: "Criteria",
    without_criterion: "no linked criterion",
    references: "References",
    not_found: "not found",
    outside: "outside the worktree, not read",
    not_a_file: "not a file",
    missing_line: "line not found",
    missing_anchor: "section not found",
    repeated: "repeated id",
    unknown: "unknown",
    unread: "Not read",
    unread_missing: "not found",
    unread_outside: "outside the worktree",
    unread_error: "read error",
    hidden_secret: "[hidden: secret]",
    hidden_path: "[hidden: local path]",
    hidden_remote: "[hidden: remote address]",
};

impl Locale {
    fn labels(self) -> &'static Labels {
        match self {
            Self::PtBr => &PT_BR,
            Self::En => &EN,
        }
    }
}

impl Labels {
    fn mark(&self, kind: HiddenKind) -> &'static str {
        match kind {
            HiddenKind::Secret => self.hidden_secret,
            HiddenKind::LocalPath => self.hidden_path,
            HiddenKind::RemoteUrl => self.hidden_remote,
        }
    }

    fn reason(&self, code: &str) -> &'static str {
        match code {
            "missing" | "broken_link" => self.unread_missing,
            "outside_worktree" => self.unread_outside,
            "special_file" => self.not_a_file,
            _ => self.unread_error,
        }
    }
}

/// One field on one line: no control or invisible formatting character, one space between words.
/// An invisible character inside a secret would otherwise hide it from the filter.
fn one_line(s: &str) -> String {
    let visible: String = s
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
                    | '\u{e0000}'..='\u{e007f}'
            )
        })
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    criteria::squeeze(&visible)
}

/// `path` from the root of the copy, with `/`.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .replace('\\', "/")
}

/// The files of one build, each read once, with what the version and the preview need.
struct Files<'a> {
    src: &'a ContextSource<'a>,
    tokens: BTreeMap<String, String>,
    read: Vec<String>,
    unread: Vec<UnreadFile>,
}

impl Files<'_> {
    fn text(&mut self, path: &Path) -> Result<String, ScopeError> {
        let name = relative(self.src.worktree, path);
        match scope::read(self.src.worktree, path) {
            Ok(bytes) => {
                self.tokens
                    .insert(name.clone(), Fingerprint::of_bytes(&bytes).token());
                self.read.push(name);
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            }
            Err(e) => {
                self.tokens.insert(name.clone(), e.code().to_owned());
                // Without `tasks.md` or `STATE.md` the text already says that there are no tasks or
                // that the decision was not found; without `spec.md` every criterion is missing.
                if !matches!(e, ScopeError::Missing) || name.ends_with("spec.md") {
                    self.unread.push(UnreadFile {
                        path: name,
                        reason: e.code().to_owned(),
                    });
                }
                Err(e)
            }
        }
    }
}

/// The text while it is written, and what the result says about it.
struct Builder<'a> {
    src: &'a ContextSource<'a>,
    l: &'static Labels,
    files: Files<'a>,
    out: String,
    /// Where in `out` the line with the path of the copy goes when it is asked for.
    path_at: usize,
    /// References that lead out of the worktree, as written.
    outside: Vec<String>,
    /// How many of them were written already hidden.
    outside_hidden: u32,
    unresolved: BTreeSet<String>,
    without_criterion: bool,
}

/// `spec.md` and its criteria; both empty when it cannot be read.
#[derive(Default)]
struct SpecFile {
    text: String,
    criteria: Criteria,
}

impl<'a> Builder<'a> {
    /// What is not known says so instead of staying empty.
    fn line(&mut self, label: &str, value: &str) {
        self.out.push_str(label);
        self.out.push_str(": ");
        let value = one_line(value);
        self.out.push_str(if value.is_empty() {
            self.l.unknown
        } else {
            &value
        });
        self.out.push('\n');
    }

    fn item(&mut self, value: &str) {
        self.out.push_str("- ");
        self.out.push_str(&one_line(value));
        self.out.push('\n');
    }

    /// A blank line between two parts.
    fn gap(&mut self) {
        self.out.push('\n');
    }

    fn heading(&mut self, label: &str) {
        self.out.push_str(label);
        self.out.push_str(":\n");
    }

    /// `path:line` of a file of the spec folder.
    fn at(&self, name: &str, line: usize) -> String {
        format!(
            "{}:{line}",
            relative(self.src.worktree, &self.src.dir.join(name))
        )
    }

    fn spec_file(&mut self) -> Result<SpecFile, ScopeError> {
        let text = self.files.text(&self.src.dir.join("spec.md"))?;
        Ok(SpecFile {
            criteria: criteria::read(&text, self.src.preset).unwrap_or_default(),
            text,
        })
    }

    /// Where a criterion is, and whether its id has another one.
    fn found_at(&self, c: &Criterion, repeated: bool) -> String {
        let mut at = format!("spec.md:{}", c.line);
        if repeated {
            at.push_str(", ");
            at.push_str(self.l.repeated);
        }
        at
    }

    /// The criteria of `ids`, each with its line and text. Those not defined here say so.
    fn criteria(&mut self, spec: &SpecFile, ids: &[String]) {
        for id in ids {
            let found = spec.criteria.by_id.get(id).map_or(&[][..], Vec::as_slice);
            if found.is_empty() {
                self.unresolved.insert(id.clone());
                self.item(&format!("{id}: {}", self.l.not_found));
            }
            for c in found {
                let at = self.found_at(c, found.len() > 1);
                self.item(&format!("{id} ({at}): {}", c.text));
            }
        }
    }

    /// The references in the given lines of each file, resolved in this copy (CTX-01). `listed`
    /// are requirement ids already shown with their text.
    fn references(
        &mut self,
        spec: &SpecFile,
        sources: &[(&str, Vec<Occurrence>)],
        listed: &[String],
    ) {
        let root = self.src.worktree;
        let grammar = self.src.preset.references();
        let has_decision = sources
            .iter()
            .flat_map(|(_, o)| o)
            .any(|o| o.kind == RefKind::Decision);
        let state_path = root.join(".specs").join("STATE.md");
        let decisions = has_decision
            .then(|| self.files.text(&state_path).ok())
            .flatten()
            .map(|t| {
                refs::definitions(
                    &refs::extract(&t, FileRole::State, &grammar),
                    RefKind::Decision,
                )
            });
        // Each line once, and the key to hide in it.
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        for (file, occurrences) in sources {
            let from = self.src.dir.join(file);
            for o in occurrences {
                let key = o.key.as_str();
                let resolved = match o.kind {
                    RefKind::Requirement => continue,
                    // TD-39: prose never makes a broken reference, except for an issue key like
                    // the one of this spec.
                    RefKind::Token => match spec.criteria.by_id.get(key).and_then(|c| c.first()) {
                        Some(_) if listed.iter().any(|l| l == key) => continue,
                        Some(c) => Ok(format!("{key}: {}", self.found_at(c, false))),
                        None if self.is_other_issue(key) => self
                            .folder_of(key)
                            .map(|folder| format!("{key}: {folder}/"))
                            .ok_or(Broken::MissingDefinition),
                        None => continue,
                    },
                    RefKind::Decision => refs::resolve_decision(decisions.as_ref(), key).map(|l| {
                        format!(
                            "{key}: {}:{}",
                            relative(root, &state_path),
                            l.first().copied().unwrap_or(1)
                        )
                    }),
                    RefKind::FileLine => refs::resolve_file_line_in(root, self.src.dir, key)
                        .map(|(p, n)| format!("{}:{n}", relative(root, &p))),
                    RefKind::Link => refs::resolve_link(root, &from, key).map(|(p, anchor)| {
                        let anchor = anchor.filter(|a| !a.is_empty());
                        let anchor = anchor.map(|a| format!("#{a}")).unwrap_or_default();
                        format!("{}{anchor}", relative(root, &p))
                    }),
                };
                let mut hide = None;
                let line = match resolved {
                    Ok(text) => text,
                    Err(why) => {
                        self.unresolved.insert(key.to_owned());
                        if why == Broken::OutsideRepo {
                            self.outside.push(key.to_owned());
                            // Hidden here, where its end is known: the filter would take the
                            // reason along.
                            hide = names_another_place(key).then(|| key.to_owned());
                        }
                        let says = match why {
                            Broken::OutsideRepo => self.l.outside,
                            Broken::NotAFile => self.l.not_a_file,
                            Broken::LineOutOfRange { .. } => self.l.missing_line,
                            Broken::MissingAnchor => self.l.missing_anchor,
                            _ => self.l.not_found,
                        };
                        format!("{key}: {says}")
                    }
                };
                if !out.iter().any(|(l, _)| *l == line) {
                    out.push((line, hide));
                }
            }
        }
        if !out.is_empty() {
            self.gap();
            self.heading(self.l.references);
            for (line, hide) in out {
                match hide.and_then(|key| line.strip_prefix(key.as_str())) {
                    Some(reason) => {
                        self.outside_hidden += 1;
                        self.item(&format!("{}{reason}", self.l.hidden_path));
                    }
                    None => self.item(&line),
                }
            }
        }
    }

    /// Whether `key` is an issue of the same tracker as the one of this spec.
    fn is_other_issue(&self, key: &str) -> bool {
        let Some(own) = self.issue_key() else {
            return false;
        };
        let prefix = |k: &str| k.rsplit_once('-').map(|(p, _)| p.to_uppercase());
        !own.eq_ignore_ascii_case(key) && prefix(&own) == prefix(key)
    }

    /// The folder of the spec of `key` next to this one, in the same worktree. Only the names of
    /// the folders are read, from a folder already open and proven to be inside the worktree
    /// (ESC-01); a link there that leads out of it is not a spec of this copy.
    fn folder_of(&self, key: &str) -> Option<String> {
        let around = self.src.dir.parent()?;
        let open = Dir::open(self.src.worktree, around).ok()?;
        // Sorted by name, so the first one found is always the same.
        for (name, kind) in open.entries().ok()? {
            let own = self.src.preset.issue_key(&name.to_string_lossy());
            if own.is_some_and(|k| k.eq_ignore_ascii_case(key))
                && open.item(&name, kind) == Item::Folder
            {
                return Some(relative(self.src.worktree, &around.join(name)));
            }
        }
        None
    }

    fn folder(&self) -> String {
        let name = self.src.dir.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    fn issue_key(&self) -> Option<String> {
        self.src.preset.issue_key(&self.folder())
    }

    /// The key of the spec (or its folder, without one) and its title without that key.
    fn name(&self, meta: &InstanceMeta) -> (String, String) {
        let key = self.issue_key().unwrap_or_else(|| self.folder());
        let title = one_line(meta.title.as_deref().unwrap_or_default());
        let title = match title.get(..key.len()) {
            Some(start)
                if start.eq_ignore_ascii_case(&key)
                    && !title[key.len()..].starts_with(char::is_alphanumeric) =>
            {
                title[key.len()..]
                    .trim_start_matches(|c: char| c.is_whitespace() || "-–—:·|".contains(c))
            }
            _ => &title,
        };
        let title = if title.is_empty() {
            self.l.unknown
        } else {
            title
        };
        (key, title.to_owned())
    }

    /// The first line of the text.
    fn title(&mut self, title: &str) {
        self.out.push_str(&one_line(title));
        self.out.push_str("\n\n");
    }

    /// The repository and the copy.
    fn place(&mut self) {
        let src = self.src;
        self.line(self.l.repository, src.repository);
        let worktree = src.worktree.file_name().unwrap_or_default();
        let copy = format!(
            "{} · {}",
            src.branch.unwrap_or(self.l.detached),
            worktree.to_string_lossy()
        );
        self.line(self.l.copy, &copy);
    }

    /// The first lines of a task or of a criterion, which is at `at`.
    fn opening(&mut self, label: &str, id: &str, at: &str) {
        let (key, title) = self.name(&self.meta());
        self.title(&format!("{label} {id} · {key} {title}"));
        self.place();
        self.line(self.l.file, at);
        self.path_at = self.out.len();
        self.gap();
    }

    fn spec(&mut self) {
        let spec = self.spec_file();
        let tasks = match self.files.text(&self.src.dir.join("tasks.md")) {
            Ok(text) => tasks_status(&text, self.src.preset),
            Err(ScopeError::Missing) => TasksStatus::Missing,
            Err(e) => TasksStatus::Unreadable {
                reason: e.code().to_owned(),
            },
        };
        // The same title and status as the list of specs (`derive_meta`).
        let meta = self.meta();
        let (key, title) = self.name(&meta);
        let l = self.l;
        self.title(&format!("{} {key} · {title}", l.context_spec));
        self.line(l.status, meta.status.as_deref().unwrap_or_default());
        let (progress, next) = match tasks {
            TasksStatus::Missing | TasksStatus::Empty => (l.no_tasks.to_owned(), l.none.to_owned()),
            TasksStatus::NotApplicable | TasksStatus::Unreadable { .. } => {
                (String::new(), String::new())
            }
            TasksStatus::Read { done, total, next } => {
                let tasks = if total == 1 { l.one_task } else { l.many_tasks };
                let next = next.map(|n| format!("{} · {}", n.id, n.title));
                (
                    format!("{done} {} {total} {tasks}", l.of),
                    next.unwrap_or_else(|| l.none.to_owned()),
                )
            }
        };
        self.line(l.progress, &progress);
        self.line(l.next, &next);
        let requirements = match spec {
            Ok(s) if self.src.preset.id_pattern.is_some() => {
                if s.criteria.order.is_empty() {
                    l.no_requirements.to_owned()
                } else {
                    s.criteria.order.join(", ")
                }
            }
            _ => String::new(),
        };
        self.line(l.requirements, &requirements);
        self.place();
        self.line(
            l.folder,
            &format!("{}/", relative(self.src.worktree, self.src.dir)),
        );
        self.path_at = self.out.len();
    }

    fn task(&mut self, id: &str) -> Result<(), ContextError> {
        if self.src.preset.tasks != TasksGrammar::Phases {
            return Err(ContextError::TaskNotFound);
        }
        let text = self.files.text(&self.src.dir.join("tasks.md"))?;
        let doc = parse::tasks(&text, self.src.preset.id_pattern.as_ref());
        let detail = doc.detail(id);
        let (title, at) = match (doc.task(id), detail) {
            (Some(t), _) => (&t.title, t.line),
            (None, Some(d)) => (&d.title, d.line),
            (None, None) => return Err(ContextError::TaskNotFound),
        };
        let spec = self.spec_file().unwrap_or_default();
        self.opening(self.l.context_task, id, &self.at("tasks.md", at));
        self.line(&format!("{} {id}", self.l.task), title);
        let done = detail.and_then(|d| d.field("Pronto quando"));
        match done.filter(|f| !f.text.is_empty() || !f.items.is_empty()) {
            None => self.line(self.l.done_when, ""),
            Some(f) if f.items.is_empty() => self.line(self.l.done_when, &f.text),
            Some(f) => {
                if f.text.is_empty() {
                    self.heading(self.l.done_when);
                } else {
                    self.line(self.l.done_when, &f.text);
                }
                for i in &f.items {
                    self.item(i);
                }
            }
        }

        let depends = self.depends(&doc, id);
        self.line(self.l.depends_on, &depends);

        let ids = requirements(&doc, id);
        self.gap();
        if ids.is_empty() {
            self.without_criterion = true;
            self.line(self.l.criteria, self.l.without_criterion);
        } else {
            self.heading(self.l.criteria);
            self.criteria(&spec, &ids);
        }

        let grammar = self.src.preset.references();
        let mut own = refs::extract(&text, FileRole::Tasks, &grammar);
        let section = detail.map(|d| section_of(&text, d.line));
        let row = doc.task(id).map(|t| t.line);
        own.retain(|o| {
            Some(o.line) == row || section.as_ref().is_some_and(|s| s.contains(&o.line))
        });
        let cited = self.occurrences_of(&spec, &ids);
        self.references(&spec, &[("tasks.md", own), ("spec.md", cited)], &ids);
        Ok(())
    }

    fn criterion(&mut self, id: &str) -> Result<(), ContextError> {
        let spec = self.spec_file()?;
        let found = spec
            .criteria
            .by_id
            .get(id)
            .ok_or(ContextError::CriterionNotFound)?;
        let first = found.first().map_or(1, |c| c.line);
        self.opening(self.l.context_criterion, id, &self.at("spec.md", first));
        for c in found {
            let at = if found.len() > 1 {
                format!(" ({})", self.found_at(c, true))
            } else {
                String::new()
            };
            self.line(&format!("{} {id}{at}", self.l.criterion), &c.text);
        }
        let ids = [id.to_owned()];
        let cited = self.occurrences_of(&spec, &ids);
        self.references(&spec, &[("spec.md", cited)], &ids);
        Ok(())
    }

    /// References inside the lines of the given criteria.
    fn occurrences_of(&self, spec: &SpecFile, ids: &[String]) -> Vec<Occurrence> {
        let lines: BTreeSet<usize> = ids
            .iter()
            .filter_map(|id| spec.criteria.by_id.get(id))
            .flatten()
            .flat_map(|c| c.lines.iter().copied())
            .collect();
        let grammar = self.src.preset.references();
        let mut all = refs::extract(&spec.text, FileRole::Spec, &grammar);
        all.retain(|o| lines.contains(&o.line));
        all
    }

    /// "Depende de": the tasks by id and state, or what the field says when it names none.
    fn depends(&mut self, doc: &TasksDoc, id: &str) -> String {
        let Some(detail) = doc.detail(id) else {
            return String::new();
        };
        let ids = detail.depends_on();
        if ids.is_empty() {
            let field = detail.field("Depende de");
            return field.map(|f| f.text.clone()).unwrap_or_default();
        }
        let mut out = Vec::new();
        for d in ids {
            let state = match doc.task(&d) {
                Some(t) if t.done => self.l.dependency_done,
                Some(_) => self.l.dependency_open,
                None if doc.detail(&d).is_some() => self.l.unknown,
                None => {
                    self.unresolved.insert(d.clone());
                    self.l.not_found
                }
            };
            out.push(format!("{d} ({state})"));
        }
        out.join(", ")
    }

    fn meta(&self) -> InstanceMeta {
        index::derive_meta(
            self.src.worktree,
            self.src.dir,
            self.src.files,
            self.src.preset,
        )
    }
}

/// A key that says where something outside the copy is. The name of a link inside the copy that
/// leads out says nothing about the other side.
fn names_another_place(key: &str) -> bool {
    let key = key.replace('\\', "/");
    key.starts_with('/') || key.contains("../") || key.as_bytes().get(1) == Some(&b':')
}

/// The place a reference names, whatever line, section or punctuation follows it: the same one is
/// counted once.
fn place_of(key: &str) -> String {
    let key = key.replace('\\', "/");
    let key = key.split('#').next().unwrap_or_default();
    let key = key.trim_end_matches(|c: char| ".,;:!?*_".contains(c));
    match key.rsplit_once(':') {
        Some((path, line)) if line.bytes().all(|b| b.is_ascii_digit()) => path.to_owned(),
        _ => key.to_owned(),
    }
}

/// What in `text` points out of the copy, as written: links and `path:line` as the app reads them,
/// and any other path that goes up past the root. Titles and free text bring them too, not only
/// the lines whose references are listed.
fn leaving(src: &ContextSource, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let from = src.dir.join("spec.md");
    for o in refs::extract(text, FileRole::Other, &src.preset.references()) {
        let away = match o.kind {
            RefKind::Link => refs::resolve_link(src.worktree, &from, &o.key).err(),
            RefKind::FileLine => refs::resolve_file_line_in(src.worktree, src.dir, &o.key).err(),
            _ => None,
        };
        if away == Some(Broken::OutsideRepo) && names_another_place(&o.key) {
            out.push(o.key);
        }
    }
    let depth = relative(src.worktree, src.dir).split('/').count();
    for word in text.split(|c: char| c.is_whitespace() || "\"'`<>()[]|".contains(c)) {
        let mut level = depth;
        for part in word.split(['/', '\\']) {
            match part {
                "" | "." => {}
                ".." if level == 0 => {
                    out.push(word.to_owned());
                    break;
                }
                ".." => level -= 1,
                _ => level += 1,
            }
        }
    }
    out
}

/// Requirement ids of a task, in order and without repeats.
fn requirements(doc: &TasksDoc, id: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in doc.task(id).map_or(&[][..], |t| &t.requirements) {
        if !out.contains(r) {
            out.push(r.clone());
        }
    }
    out
}

/// Lines of the detail section that starts at `start`: to the next heading or `---`, as in
/// [`parse::tasks()`].
fn section_of(text: &str, start: usize) -> RangeInclusive<usize> {
    let mut fence = Fence::default();
    let mut end = start;
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let code = fence.step(line);
        if n <= start {
            continue;
        }
        let t = line.trim();
        if !code && (t.starts_with('#') || t == "---") {
            break;
        }
        end = n;
    }
    start..=end
}

/// Builds the text of `target` (CTX-01). Reads only inside the worktree; changes nothing.
pub fn build(
    src: &ContextSource,
    target: &ContextTarget,
    options: &ContextOptions,
) -> Result<CopyContext, ContextError> {
    let l = options.locale.labels();
    let mut b = Builder {
        src,
        l,
        files: Files {
            src,
            tokens: BTreeMap::new(),
            read: Vec::new(),
            unread: Vec::new(),
        },
        out: String::new(),
        path_at: 0,
        outside: Vec::new(),
        outside_hidden: 0,
        unresolved: BTreeSet::new(),
        without_criterion: false,
    };
    match target {
        ContextTarget::Spec => b.spec(),
        ContextTarget::Task { id } => b.task(id)?,
        ContextTarget::Criterion { id } => b.criterion(id)?,
    }
    let unread = std::mem::take(&mut b.files.unread);
    if !unread.is_empty() {
        b.gap();
    }
    for u in &unread {
        b.line(l.unread, &format!("{} ({})", u.path, l.reason(&u.reason)));
    }

    // The text is filtered as it will be read, labels included. The path of the copy goes in
    // afterwards: it is the only one the app writes itself (CTX-02).
    let mut outside = std::mem::take(&mut b.outside);
    outside.extend(leaving(src, &b.out));
    let away: Vec<String> = outside
        .iter()
        .filter(|k| names_another_place(k))
        .cloned()
        .collect();
    let known = Known {
        places: src.places,
        external: &away,
    };
    let (head, body) = b.out.split_at(b.path_at);
    let (head, head_hidden) = redact::redact(head, known, |k| l.mark(k));
    let (body, body_hidden) = redact::redact(body, known, |k| l.mark(k));
    let listed = [Hidden {
        kind: HiddenKind::LocalPath,
        count: b.outside_hidden,
    }];
    let mut text = head;
    if options.absolute_path {
        let path = inspect::plain(src.worktree);
        text.push_str(&format!("{}: {path}\n", l.absolute));
    }
    text.push_str(&body);
    let outside: BTreeSet<String> = outside.iter().map(|k| place_of(k)).collect();

    let mut seal = String::new();
    for (path, token) in &b.files.tokens {
        seal.push_str(&format!("{path}\0{token}\0"));
    }
    seal.push_str(&text);
    Ok(CopyContext {
        version: Fingerprint::of_bytes(seal.as_bytes()).token(),
        files: b.files.read,
        unread,
        hidden: total([&head_hidden, &body_hidden, &listed]),
        unresolved: u32::try_from(b.unresolved.len()).unwrap_or(u32::MAX),
        outside_references: u32::try_from(outside.len()).unwrap_or(u32::MAX),
        without_criterion: b.without_criterion,
        text,
    })
}

/// Whether the text reviewed as `version` is still what [`build`] gives (CTX-05).
pub fn freshness(
    src: &ContextSource,
    target: &ContextTarget,
    options: &ContextOptions,
    version: &str,
) -> ContextFreshness {
    match build(src, target, options) {
        Ok(now) if now.version == version => ContextFreshness::Current,
        Ok(_) => ContextFreshness::Stale,
        Err(e) => ContextFreshness::Unavailable {
            reason: e.code().to_owned(),
        },
    }
}

fn total(parts: [&[Hidden]; 3]) -> Vec<Hidden> {
    let count = |kind| {
        parts
            .into_iter()
            .flatten()
            .filter(|h| h.kind == kind)
            .map(|h| h.count)
            .sum()
    };
    HiddenKind::ALL
        .iter()
        .map(|kind| Hidden {
            kind: *kind,
            count: count(*kind),
        })
        .filter(|h| h.count > 0)
        .collect()
}
