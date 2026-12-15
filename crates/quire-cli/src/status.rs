//! `quire status [path…]` (SKI-56, CLJ-01 to CLJ-09): what the app knows about each spec, as
//! JSON or text, without the app.
//!
//! The values come from the rules the app itself uses: `build_projects` for the copies and the
//! default one, `derive_meta` for the title and the header status, `triage` for the reasons of
//! the queue and what stayed unknown, `status` for the progress and the last gate. A value that
//! could not be read is `null` and has an entry in `unknown` that says why; it never looks like
//! a good result. No text of a document is included, and neither the index nor the personal
//! state of the app is read, so "changed since seen" does not exist here.
//!
//! Reads only, and only under the paths given: a worktree of the same repository elsewhere is
//! not followed, only counted as something not compared. No `git` is run: branches and worktrees
//! come from the files of a `.git` under the paths ([`quire_core::git::files`]); one that leads
//! out of them gives `git-not-followed`. Every string goes through [`Scrub`].
//! Exit codes: 0 when the paths were read (files left out are listed in `unread`), 2 for a
//! usage error or a `--spec` that does not name one spec, 3 when a path or the configuration
//! cannot be read, or when a folder of a project was refused, as in `quire lint` (ESC-03).

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::ArgMatches;
use quire_core::git::files::GitFiles;
use quire_core::git::{GitError, GitResolver, ProjectIdentity};
use quire_core::index::derive_meta;
use quire_core::lint::{Severity, SkipReason, SpecInput};
use quire_core::model::{self, Instance, InstanceKind, Project, Spec};
use quire_core::parse::TasksDoc;
use quire_core::refs::{self, FileRole, RefKind};
use quire_core::scan::{self, Discovery};
use quire_core::scope::Exclusion;
use quire_core::state::StateVocabulary;
use quire_core::status::{TasksStatus, tasks_status_of};
use quire_core::triage::{
    self, CopyIdentity, CopyInput, CopyReport, CopySettings, CopySource, Input, Origin, Sibling,
    SignalKind, UnknownCause,
};
use quire_core::{Config, gate};
use serde::Serialize;
use serde_json::Value;

use crate::lint::{self, Env, Fail};
use crate::roots::{Roots, early_scrub};
use crate::scrub::Scrub;

/// Version of the JSON. The format is experimental: it may change between versions.
const SCHEMA: u32 = 1;

/// A longer `--spec` names nothing.
const MAX_SELECTOR: usize = 300;

/// The arguments of `quire status`, as clap read them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusArgs {
    pub paths: Vec<PathBuf>,
    pub json: bool,
    /// `--spec`: issue key, folder name or printed path of the one spec to detail.
    pub spec: Option<String>,
    pub preset: Option<String>,
    pub config: Option<PathBuf>,
}

impl StatusArgs {
    pub(crate) fn from_matches(m: &ArgMatches) -> Self {
        let one = |name: &str| m.get_one::<String>(name).cloned();
        Self {
            paths: m
                .get_many::<String>("path")
                .map(|v| v.map(PathBuf::from).collect())
                .unwrap_or_default(),
            json: one("format").as_deref() == Some("json"),
            spec: one("spec"),
            preset: one("preset"),
            config: one("config").map(PathBuf::from),
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Report {
    schema: u32,
    experimental: bool,
    specs: Vec<SpecReport>,
    /// Files and folders that exist under the paths and were left out, with the reason.
    unread: Vec<Unread>,
    /// Whether a folder was not listed, so specs may be missing: the exit code is then 3.
    #[serde(skip)]
    incomplete: bool,
}

impl Report {
    fn code(&self) -> i32 {
        if self.incomplete { 3 } else { 0 }
    }
}

#[derive(Debug, Serialize)]
struct SpecReport {
    key: Option<String>,
    folder: String,
    title: Option<String>,
    project: String,
    preset: PresetReport,
    copies: Vec<Copy>,
}

#[derive(Debug, Clone, Serialize)]
struct PresetReport {
    name: String,
    /// `--preset`, `config.toml`, `detected` or `default`, as `quire lint` says on stderr.
    source: &'static str,
}

#[derive(Debug, Serialize)]
struct Copy {
    path: String,
    branch: Option<String>,
    /// `checkout` or `worktree`.
    kind: Option<&'static str>,
    default: bool,
    /// The `Status` of the header, as written.
    status: Option<String>,
    progress: Option<Progress>,
    next_task: Option<NextTask>,
    last_gate: Option<LastGate>,
    lint: LintCount,
    /// The reasons this copy is in "Needs me".
    queue: Vec<Reason>,
    unknown: Vec<Unknown>,
    /// Only with `--spec`.
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks: Option<Vec<Task>>,
    /// Only with `--spec`.
    #[serde(skip_serializing_if = "Option::is_none")]
    requirements: Option<Vec<Requirement>>,
}

#[derive(Debug, Serialize)]
struct Progress {
    done: u32,
    total: u32,
}

#[derive(Debug, Serialize)]
struct NextTask {
    id: String,
    title: String,
}

/// The last gate run; its command is free text and stays out.
#[derive(Debug, Serialize)]
struct LastGate {
    outcome: gate::GateOutcome,
    ts: Option<String>,
    level: Option<String>,
    head: Option<String>,
    line: u32,
}

#[derive(Debug, Serialize)]
struct LintCount {
    errors: usize,
    warnings: usize,
    info: usize,
    /// `false` when some file of the copy was left out: zero problems is then not "clean".
    complete: bool,
}

#[derive(Debug, Default, Serialize)]
struct Reason {
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rule: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    task: Option<String>,
    /// The copies that differ from this one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    with: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Unknown {
    /// The field or the reason of the queue that could not be told.
    about: &'static str,
    cause: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    task: Option<String>,
}

#[derive(Debug, Serialize)]
struct Task {
    id: String,
    title: String,
    done: bool,
    phase: Option<String>,
    category: Option<&'static str>,
    requirements: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Requirement {
    id: String,
    /// `file:line` of the definition.
    at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct Unread {
    path: String,
    /// `outside-worktree`, `broken-link`, `changed`, `unreadable`, `special-file`, `too-large`
    /// or `not-text`.
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// One spec to choose when `--spec` names several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Choice {
    pub(crate) key: Option<String>,
    pub(crate) folder: String,
    pub(crate) project: String,
    /// Path of its default copy, which names only this spec.
    pub(crate) path: String,
}

/// Why there is no report.
#[derive(Debug)]
pub(crate) enum Stop {
    Fail(Fail),
    /// `--spec` names no spec, or is not a name at all.
    Select {
        code: &'static str,
        message: String,
        choices: Vec<Choice>,
    },
}

impl From<Fail> for Stop {
    fn from(f: Fail) -> Self {
        Self::Fail(f)
    }
}

/// What to report; the roots are given apart because they are fixed at the start.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Query<'a> {
    pub(crate) spec: Option<&'a str>,
    pub(crate) preset: Option<&'a str>,
    pub(crate) config: Option<&'a Path>,
}

/// Runs `quire status` and returns the exit code.
pub fn run(a: &StatusArgs, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let config = a.config.as_deref();
    let roots = match Roots::open(&a.paths, env) {
        Ok(r) => r,
        Err((code, message)) => {
            let _ = writeln!(err, "quire: {}", early_scrub(config, env).text(&message));
            return code;
        }
    };
    let scrub = roots.scrub(config, env);
    let query = Query {
        spec: a.spec.as_deref(),
        preset: a.preset.as_deref(),
        config,
    };
    let mut notes = Vec::new();
    let result = report(&query, &roots, env, &mut notes);
    // Nothing of what was read, not even what went wrong: it can be of the other folder.
    if !roots.unchanged() {
        let _ = writeln!(
            err,
            "quire: a folder given was replaced while it was read; run the command again"
        );
        return 3;
    }
    forward(&notes, &scrub, err);
    match result {
        Ok(report) if a.json => match to_json(&report, &scrub)
            .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string()))
        {
            Ok(text) => {
                let _ = writeln!(out, "{text}");
                report.code()
            }
            Err(e) => {
                let _ = writeln!(err, "quire: cannot write the report: {}", scrub.text(&e));
                3
            }
        },
        Ok(report) => {
            for line in text_lines(&report) {
                let _ = writeln!(out, "{}", scrub.text(&line));
            }
            report.code()
        }
        Err(Stop::Fail((code, message))) => {
            let _ = writeln!(err, "quire: {}", scrub.text(&message));
            code
        }
        Err(Stop::Select {
            message, choices, ..
        }) => {
            let _ = writeln!(err, "quire: {}", scrub.text(&message));
            for c in &choices {
                let line = format!(
                    "  --spec {}  ({}, project {})",
                    c.path,
                    c.key.as_deref().unwrap_or("no key"),
                    c.project
                );
                let _ = writeln!(err, "{}", scrub.text(&line));
            }
            2
        }
    }
}

/// Writes the diagnostics collected in `notes`, each line through `scrub`.
pub(crate) fn forward(notes: &[u8], scrub: &Scrub, err: &mut dyn Write) {
    for line in String::from_utf8_lossy(notes).lines() {
        let _ = writeln!(err, "{}", scrub.text(line));
    }
}

/// The report as it is printed: the one JSON of the command line and of the MCP server.
pub(crate) fn to_json(report: &Report, scrub: &Scrub) -> Result<Value, String> {
    let mut v = serde_json::to_value(report).map_err(|e| e.to_string())?;
    scrub.value(&mut v);
    Ok(v)
}

/// A project with the preset and the configuration its specs are read with.
struct Found {
    project: Project,
    /// The name `config.toml` knows it by.
    name: String,
    config: Config,
    preset: PresetReport,
}

impl Found {
    fn title(&self) -> String {
        self.config
            .alias_for(&self.name)
            .unwrap_or(&self.name)
            .to_owned()
    }
}

/// Reads everything under `roots` again. Configuration warnings go to `err`.
pub(crate) fn report(
    q: &Query,
    roots: &Roots,
    env: &Env,
    err: &mut dyn Write,
) -> Result<Report, Stop> {
    let config = lint::load_config(q.config, q.preset, env)?;
    let found = lint::find(&roots.located, &config);
    // It runs no `git`, and reads a `.git` only under the folders scanned.
    let files = GitFiles::within(&found.roots);
    let mut git = GitResolver::within(&found.roots);

    // Folders that were not listed: the same reasons and words as `quire lint` (ESC-03).
    let mut unread = BTreeSet::new();
    for (path, e) in &found.refused {
        let (reason, error) = lint::refused_reason(e);
        let path = roots.show(path);
        let _ = writeln!(
            err,
            "quire: {}",
            lint::left_out(&path, reason, error.as_deref())
        );
        unread.insert(Unread {
            path,
            reason,
            error,
        });
    }
    let mut incomplete = !unread.is_empty();

    // Repositories and their worktrees, by the identity the app gives them.
    let mut groups: BTreeMap<PathBuf, (ProjectIdentity, Vec<Discovery>)> = BTreeMap::new();
    for d in found.specs.values() {
        if !roots.hold(&d.spec_dir) || !roots.hold(&d.repo_root) {
            continue;
        }
        let id = git.project(&d.repo_root);
        groups
            .entry(id.key.clone())
            .or_insert_with(|| (id, Vec::new()))
            .1
            .push(d.clone());
    }
    let mut projects = Vec::new();
    for (id, discoveries) in groups.into_values() {
        let name = discoveries
            .first()
            .map_or_else(|| id.name.clone(), |d| files.project_name(&d.repo_root));
        let repos: BTreeSet<&Path> = discoveries.iter().map(|d| d.repo_root.as_path()).collect();
        let folders: Vec<Vec<String>> = repos
            .iter()
            .filter_map(|r| found.all.get(*r))
            .flatten()
            .cloned()
            .collect();
        let (preset, source) = lint::choose(q.preset, &config, &name, &folders);
        // The preset of `quire lint` (argument, configuration, detected) is the project's one.
        let mut own = config.clone();
        own.projects.entry(id.name.clone()).or_default().preset = Some(preset.name.clone());
        let preset = PresetReport {
            name: preset.name.clone(),
            source,
        };
        for project in model::build_projects(&discoveries, &mut git, &own) {
            projects.push(Found {
                project,
                name: name.clone(),
                config: own.clone(),
                preset: preset.clone(),
            });
        }
    }
    projects.sort_by(|a, b| (a.title(), &a.project.key).cmp(&(b.title(), &b.project.key)));

    let wanted = q
        .spec
        .map(|s| select(s, &projects, roots, &unread))
        .transpose()?;
    let mut warned = BTreeSet::new();
    let mut specs = Vec::new();
    for (p, f) in projects.iter().enumerate() {
        for (s, spec) in f.project.specs.iter().enumerate() {
            if wanted.is_none_or(|w| w == (p, s)) {
                let mut reader = Reader {
                    roots,
                    git: &mut git,
                    detail: wanted.is_some(),
                    warned: &mut warned,
                    err,
                    unread: &mut unread,
                    incomplete: &mut incomplete,
                };
                specs.push(reader.spec(f, spec));
            }
        }
    }
    Ok(Report {
        schema: SCHEMA,
        experimental: true,
        specs,
        unread: unread.into_iter().collect(),
        incomplete,
    })
}

/// The one spec `selector` names: its issue key (in any case), its folder name or the printed
/// path of one of its copies. The selector is only compared with what was found; it never
/// reaches the file system. A folder that was refused is no spec to choose, so it fails as a
/// path that cannot be read.
fn select(
    selector: &str,
    projects: &[Found],
    roots: &Roots,
    refused: &BTreeSet<Unread>,
) -> Result<(usize, usize), Stop> {
    let wanted = selector.trim().replace('\\', "/");
    let wanted = wanted.strip_prefix("./").unwrap_or(&wanted);
    let wanted = wanted.trim_end_matches('/');
    let refuse = |code, message: &str| {
        Err(Stop::Select {
            code,
            message: message.to_owned(),
            choices: Vec::new(),
        })
    };
    let drive = wanted.as_bytes().get(1) == Some(&b':');
    if wanted.is_empty()
        || wanted.len() > MAX_SELECTOR
        || wanted.chars().any(char::is_control)
        || wanted.starts_with('/')
        || drive
        || wanted.split('/').any(|part| part == "..")
    {
        return refuse(
            "invalid-spec",
            "the spec must be an issue key, a folder name or a path as printed by `quire status`",
        );
    }
    let mut hits = Vec::new();
    for (p, f) in projects.iter().enumerate() {
        for (s, spec) in f.project.specs.iter().enumerate() {
            let key = spec.issue_key.as_deref();
            if key.is_some_and(|k| k.eq_ignore_ascii_case(wanted))
                || spec.folder == wanted
                || spec
                    .instances
                    .iter()
                    .any(|i| roots.show(&i.spec_dir) == wanted)
            {
                hits.push((p, s));
            }
        }
    }
    let named = |u: &&Unread| u.path == wanted || u.path.rsplit('/').next() == Some(wanted);
    match hits[..] {
        [one] => Ok(one),
        [] if refused.iter().any(|u| named(&u)) => Err(Stop::Fail((
            3,
            "the spec was not read: its folder was refused".to_owned(),
        ))),
        [] => refuse(
            "unknown-spec",
            "no spec under the paths has this key or folder",
        ),
        _ => Err(Stop::Select {
            code: "ambiguous-spec",
            message: format!(
                "{} specs have this key or folder; choose one by its path",
                hits.len()
            ),
            choices: hits
                .iter()
                .map(|&(p, s)| {
                    let spec = &projects[p].project.specs[s];
                    Choice {
                        key: spec.issue_key.clone(),
                        folder: spec.folder.clone(),
                        project: projects[p].title(),
                        path: spec
                            .default_instance()
                            .map(|i| roots.show(&i.spec_dir))
                            .unwrap_or_default(),
                    }
                })
                .collect(),
        }),
    }
}

/// What reading the copies needs besides the copy.
struct Reader<'a> {
    roots: &'a Roots,
    git: &'a mut GitResolver,
    detail: bool,
    warned: &'a mut BTreeSet<(String, String)>,
    err: &'a mut dyn Write,
    unread: &'a mut BTreeSet<Unread>,
    incomplete: &'a mut bool,
}

impl Reader<'_> {
    fn spec(&mut self, f: &Found, spec: &Spec) -> SpecReport {
        let preset = f.config.preset_for(&f.project.name).clone();
        let (vocab, _) = StateVocabulary::resolve(&f.config, &f.name, &preset);
        let levels = lint::warn_levels(
            &f.config,
            &f.name,
            &preset,
            &spec.folder,
            self.warned,
            self.err,
        );
        let settings = Arc::new(CopySettings {
            preset,
            vocab,
            levels,
        });
        let elsewhere = self.worktrees_elsewhere(spec);
        let mut title = None;
        let copies = spec
            .instances
            .iter()
            .enumerate()
            .map(|(i, inst)| {
                let default = i == spec.default_index;
                let (copy, own_title) = self.copy(f, spec, inst, default, &settings, elsewhere);
                if default {
                    title = own_title;
                }
                copy
            })
            .collect();
        SpecReport {
            key: spec.issue_key.clone(),
            folder: spec.folder.clone(),
            title,
            project: f.title(),
            preset: f.preset.clone(),
            copies,
        }
    }

    /// Whether the repository has a worktree that was not read, so another copy may exist and
    /// differ (`None` when its `.git` is not read).
    fn worktrees_elsewhere(&mut self, spec: &Spec) -> Option<bool> {
        let first = spec.instances.first()?;
        let known = self.git.known_worktrees(&first.repo_root).ok()?;
        let read = |w: &PathBuf| {
            self.roots.cover(w) || spec.instances.iter().any(|i| i.repo_root.starts_with(w))
        };
        Some(known.elsewhere || !known.here.iter().all(read))
    }

    fn copy(
        &mut self,
        f: &Found,
        spec: &Spec,
        inst: &Instance,
        default: bool,
        settings: &Arc<CopySettings>,
        elsewhere: Option<bool>,
    ) -> (Copy, Option<String>) {
        let has_git = f.project.git_error.is_none();
        let no_git = match f.project.git_error {
            Some(GitError::NotFollowed) => "git-not-followed",
            _ => "no-git",
        };
        let identity = |i: &Instance| CopyIdentity {
            project: f.name.clone(),
            spec: spec.folder.clone(),
            copy: self.roots.show(&i.spec_dir),
        };
        let path = self.roots.show(&inst.spec_dir);
        let siblings: Vec<Sibling> = spec
            .instances
            .iter()
            .filter(|o| o.spec_dir != inst.spec_dir)
            .map(|o| Sibling {
                identity: identity(o),
                content_hash: o.content_hash.clone(),
            })
            .collect();
        let source = CopySource {
            identity: identity(inst),
            dir: inst.spec_dir.clone(),
            repo_root: inst.repo_root.clone(),
            content_hash: inst.content_hash.clone(),
            files: inst.files.iter().map(|n| (n.clone(), 0, None)).collect(),
            git: has_git,
            settings: Arc::clone(settings),
            changed: None,
        };
        let (input, _) = triage::load(&source, siblings);
        let report = triage::evaluate(&input);

        // Every file left out: links out of the worktree, then what could not be read as text.
        let text = SpecInput::read(&inst.spec_dir, &inst.repo_root);
        let mut left_out: BTreeSet<String> = BTreeSet::new();
        for (name, why) in scan::list(&inst.repo_root, &inst.spec_dir).excluded {
            self.unread.insert(Unread {
                path: format!("{path}/{name}"),
                reason: match why {
                    Exclusion::Outside => "outside-worktree",
                    Exclusion::Broken => "broken-link",
                },
                error: None,
            });
            left_out.insert(name);
        }
        for s in &text.skipped {
            let (reason, error) = lint::skip_reason(&s.reason);
            if matches!(s.reason, SkipReason::Refused(_)) {
                // It stopped being a folder of the project after it was found.
                *self.incomplete = true;
            }
            self.unread.insert(Unread {
                path: self.roots.show(&s.path),
                reason,
                error,
            });
            if s.path.parent() == Some(inst.spec_dir.as_path())
                && let Some(name) = s.path.file_name()
            {
                left_out.insert(name.to_string_lossy().into_owned());
            }
        }
        if let Input::Unreadable { reason } = &input.gates {
            self.unread.insert(Unread {
                path: format!("{path}/gates.jsonl"),
                reason: "unreadable",
                error: Some(reason.clone()),
            });
            left_out.insert("gates.jsonl".to_owned());
        }
        // `STATE.md` is shared by the copies of one worktree: it counts for each of them.
        let complete = left_out.is_empty() && text.skipped.is_empty();

        let mut unknown = Unknowns {
            left_out: &left_out,
            no_git,
            list: Vec::new(),
        };
        let meta = derive_meta(
            &inst.repo_root,
            &inst.spec_dir,
            &inst.files,
            &settings.preset,
        );
        if meta.title.is_none() && default {
            unknown.add("title", "no-title");
        }
        if meta.status.is_none() {
            let headers = &settings.preset.header_files;
            unknown.add(
                "status",
                match headers.iter().find(|h| left_out.contains(*h)) {
                    Some(_) => "header-unreadable",
                    None if headers.is_empty() => "no-header-grammar",
                    None => "no-status-field",
                },
            );
        }
        if inst.branch.is_none() {
            let cause = match has_git {
                false => no_git,
                true if self.git.head_is_known(&inst.repo_root) => "detached-head",
                true => "head-unreadable",
            };
            unknown.add("branch", cause);
        }
        if !has_git {
            unknown.add("kind", no_git);
        }
        let (progress, next_task) = tasks_of(&input, &mut unknown);
        let last_gate = gate_of(&input, &mut unknown);
        unknown.triage(&report);
        if !report
            .signals
            .iter()
            .any(|s| s.kind == SignalKind::Diverged)
        {
            match elsewhere {
                Some(true) => unknown.add("diverged", "worktrees-outside-paths"),
                Some(false) => {}
                None => unknown.add("diverged", no_git),
            }
        }
        let (tasks, requirements) = if self.detail {
            (
                input.tasks.read().map(tasks_detail),
                requirements_of(&text, settings, &path, &mut unknown),
            )
        } else {
            (None, None)
        };
        let count = |s: Severity| input.lint.iter().filter(|p| p.severity == s).count();
        let copy = Copy {
            branch: inst.branch.clone(),
            kind: has_git.then_some(match inst.kind {
                InstanceKind::Checkout => "checkout",
                InstanceKind::Worktree => "worktree",
            }),
            default,
            status: meta.status,
            progress,
            next_task,
            last_gate,
            lint: LintCount {
                errors: count(Severity::Error),
                warnings: count(Severity::Warning),
                info: count(Severity::Info),
                complete,
            },
            queue: report.signals.iter().map(reason).collect(),
            unknown: unknown.list,
            tasks,
            requirements,
            path,
        };
        (copy, meta.title)
    }
}

/// What stayed unknown in one copy.
struct Unknowns<'a> {
    left_out: &'a BTreeSet<String>,
    /// Why git says nothing of the copy, when it does not.
    no_git: &'static str,
    list: Vec<Unknown>,
}

impl Unknowns<'_> {
    fn add(&mut self, about: &'static str, cause: &'static str) {
        self.list.push(Unknown {
            about,
            cause,
            task: None,
        });
    }

    /// `cause`, or the unreadable one when the file exists but was left out (a link out of the
    /// worktree): the core sees such a file as missing.
    fn cause(&self, cause: UnknownCause) -> &'static str {
        let out = |name: &str| self.left_out.contains(name);
        match cause {
            UnknownCause::NoGates if out("gates.jsonl") => "gates-unreadable",
            UnknownCause::NoTasks if out("tasks.md") => "tasks-unreadable",
            UnknownCause::NoSummary if out("summary.md") => "summary-unreadable",
            UnknownCause::NoGates => "no-gates",
            UnknownCause::GatesUnreadable => "gates-unreadable",
            UnknownCause::NoTasks => "no-tasks",
            UnknownCause::TasksUnreadable => "tasks-unreadable",
            UnknownCause::NoTaskGrammar => "no-task-grammar",
            UnknownCause::NoSummary => "no-summary",
            UnknownCause::SummaryUnreadable => "summary-unreadable",
            UnknownCause::NoBlockersField => "no-blockers-field",
            UnknownCause::NoGit => self.no_git,
            UnknownCause::GateOutcomeUnknown => "gate-outcome-unknown",
            UnknownCause::NotTracked => "not-tracked",
        }
    }

    /// What the queue could not tell. "Changed since seen" needs the personal state, which is
    /// never read here, so it is not even unknown: it is not part of the report (CLJ-04).
    fn triage(&mut self, report: &CopyReport) {
        for u in report
            .unknown
            .iter()
            .filter(|u| u.kind != SignalKind::Changed)
        {
            self.list.push(Unknown {
                about: u.kind.as_str(),
                cause: self.cause(u.cause),
                task: u.task.clone(),
            });
        }
    }
}

/// Progress and next task, by the rules of the status strip.
fn tasks_of(input: &CopyInput, unknown: &mut Unknowns) -> (Option<Progress>, Option<NextTask>) {
    let cause = match &input.tasks {
        Input::Read(doc) => match tasks_status_of(doc) {
            TasksStatus::Read { done, total, next } => {
                return (
                    Some(Progress { done, total }),
                    next.map(|n| NextTask {
                        id: n.id,
                        title: n.title,
                    }),
                );
            }
            _ => UnknownCause::NoTasks,
        },
        Input::Missing => UnknownCause::NoTasks,
        Input::NotApplicable => UnknownCause::NoTaskGrammar,
        Input::Unreadable { .. } => UnknownCause::TasksUnreadable,
    };
    let cause = unknown.cause(cause);
    unknown.add("progress", cause);
    unknown.add("next-task", cause);
    (None, None)
}

/// The last gate by the app's rule (R2).
fn gate_of(input: &CopyInput, unknown: &mut Unknowns) -> Option<LastGate> {
    let cause = match &input.gates {
        Input::Read(gates) => {
            // The newest run may be in a line that could not be read (the app says it too).
            if !gates.skipped_lines.is_empty() {
                unknown.add("last-gate", "gate-lines-skipped");
                unknown.add("gate-failed", "gate-lines-skipped");
            }
            let runs: Vec<_> = gates.runs.iter().map(|(_, r)| r.clone()).collect();
            if let Some(i) = gate::last_gate_index(&runs, None) {
                let (line, run) = &gates.runs[i];
                if run.outcome == gate::GateOutcome::Unknown {
                    unknown.add("last-gate", "gate-outcome-unknown");
                }
                return Some(LastGate {
                    outcome: run.outcome,
                    ts: run.ts.clone(),
                    level: run.level.clone(),
                    head: run.head.clone(),
                    line: n32(*line),
                });
            }
            UnknownCause::NoGates
        }
        Input::Unreadable { .. } => UnknownCause::GatesUnreadable,
        Input::Missing | Input::NotApplicable => UnknownCause::NoGates,
    };
    let cause = unknown.cause(cause);
    unknown.add("last-gate", cause);
    None
}

/// A reason of the queue without its free text (blocker, note, command).
fn reason(s: &triage::Signal) -> Reason {
    let base = Reason {
        reason: s.kind.as_str(),
        ..Reason::default()
    };
    match &s.origin {
        Origin::Gate { line, level, .. } => Reason {
            file: Some("gates.jsonl".to_owned()),
            line: Some(*line),
            level: level.clone(),
            ..base
        },
        Origin::File { file, .. } | Origin::Changed { file } => Reason {
            file: Some(file.clone()),
            ..base
        },
        Origin::Lint {
            file, line, rule, ..
        } => Reason {
            file: Some(file.clone()),
            line: Some(*line),
            rule: Some(rule.name()),
            ..base
        },
        Origin::Blockers { line, .. } => Reason {
            file: Some("summary.md".to_owned()),
            line: Some(*line),
            ..base
        },
        Origin::Task { id, line, .. } => Reason {
            file: Some("tasks.md".to_owned()),
            line: Some(*line),
            task: Some(id.clone()),
            ..base
        },
        Origin::Compare { with } => Reason {
            with: with.iter().map(|c| c.copy.clone()).collect(),
            ..base
        },
    }
}

fn tasks_detail(doc: &TasksDoc) -> Vec<Task> {
    doc.phases
        .iter()
        .flat_map(|p| p.tasks.iter().map(move |t| (p, t)))
        .map(|(p, t)| Task {
            id: t.id.clone(),
            title: t.title.clone(),
            done: t.done,
            phase: match (p.number, p.title.as_str()) {
                (None, "") => None,
                (None, title) => Some(title.to_owned()),
                (Some(n), "") => Some(n.to_string()),
                (Some(n), title) => Some(format!("{n}: {title}")),
            },
            category: t.category.map(|c| c.as_str()),
            requirements: t.requirements.clone(),
        })
        .collect()
}

/// The requirements `spec.md` defines, in the order of the file.
fn requirements_of(
    text: &SpecInput,
    settings: &CopySettings,
    path: &str,
    unknown: &mut Unknowns,
) -> Option<Vec<Requirement>> {
    const FILE: &str = "spec.md";
    let Some(spec) = text.files.get(FILE) else {
        unknown.add(
            "requirements",
            if unknown.left_out.contains(FILE) {
                "spec-unreadable"
            } else {
                "no-spec-file"
            },
        );
        return None;
    };
    let found = refs::extract(spec, FileRole::Spec, &settings.preset.references());
    let mut at: Vec<(usize, String)> = refs::definitions(&found, RefKind::Requirement)
        .into_iter()
        .flat_map(|(id, lines)| lines.into_iter().map(move |l| (l, id.clone())))
        .collect();
    at.sort();
    Some(
        at.into_iter()
            .map(|(line, id)| Requirement {
                id,
                at: format!("{path}/{FILE}:{line}"),
            })
            .collect(),
    )
}

fn n32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The text output: one block per spec, one line per fact. Unknown values are said.
fn text_lines(r: &Report) -> Vec<String> {
    let mut out = Vec::new();
    for s in &r.specs {
        out.push(format!(
            "{} [{}] {}",
            s.key.as_deref().unwrap_or(&s.folder),
            s.project,
            s.title.as_deref().unwrap_or("(no title)")
        ));
        for c in &s.copies {
            copy_lines(c, &mut out);
        }
    }
    for u in &r.unread {
        let error = u.error.as_deref().map(|e| format!(": {e}"));
        out.push(format!(
            "unread: {} ({}){}",
            u.path,
            u.reason,
            error.unwrap_or_default()
        ));
    }
    out.push(format!(
        "{} spec(s), {} file(s) not read",
        r.specs.len(),
        r.unread.len()
    ));
    out
}

fn copy_lines(c: &Copy, out: &mut Vec<String>) {
    const UNKNOWN: &str = "unknown";
    out.push(format!(
        "  {}{} ({}, branch {})",
        if c.default { "* " } else { "  " },
        c.path,
        c.kind.unwrap_or("kind unknown"),
        c.branch.as_deref().unwrap_or(UNKNOWN)
    ));
    let mut line = |name: &str, value: String| out.push(format!("      {name}: {value}"));
    line(
        "status",
        c.status.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
    );
    line(
        "tasks",
        match (&c.progress, &c.next_task) {
            (None, _) => UNKNOWN.to_owned(),
            (Some(p), None) => format!("{}/{}", p.done, p.total),
            (Some(p), Some(n)) => format!("{}/{}, next {}: {}", p.done, p.total, n.id, n.title),
        },
    );
    line(
        "last gate",
        c.last_gate.as_ref().map_or_else(
            || UNKNOWN.to_owned(),
            |g| {
                let outcome = match g.outcome {
                    gate::GateOutcome::Passed => "passed",
                    gate::GateOutcome::Failed => "failed",
                    gate::GateOutcome::Unknown => UNKNOWN,
                };
                let more: Vec<&str> = [&g.level, &g.ts]
                    .into_iter()
                    .filter_map(|v| v.as_deref())
                    .collect();
                if more.is_empty() {
                    outcome.to_owned()
                } else {
                    format!("{outcome} ({})", more.join(", "))
                }
            },
        ),
    );
    line(
        "lint",
        format!(
            "{} error(s), {} warning(s), {} information{}",
            c.lint.errors,
            c.lint.warnings,
            c.lint.info,
            if c.lint.complete { "" } else { " (incomplete)" }
        ),
    );
    for q in &c.queue {
        let at = match (&q.file, q.line) {
            (Some(f), Some(l)) => format!(" {f}:{l}"),
            (Some(f), None) => format!(" {f}"),
            _ => String::new(),
        };
        let what: String = [q.rule, q.task.as_deref(), q.level.as_deref()]
            .into_iter()
            .flatten()
            .map(|v| format!(" {v}"))
            .collect();
        let with = if q.with.is_empty() {
            String::new()
        } else {
            format!(" from {}", q.with.join(", "))
        };
        line("needs you", format!("{}{at}{what}{with}", q.reason));
    }
    for u in &c.unknown {
        let task = u.task.as_deref().map(|t| format!(" {t}"));
        line(
            "unknown",
            format!("{}{} ({})", u.about, task.unwrap_or_default(), u.cause),
        );
    }
    for t in c.tasks.iter().flatten() {
        line(
            "task",
            format!(
                "[{}] {}: {}{}",
                if t.done { 'x' } else { ' ' },
                t.id,
                t.title,
                t.category.map(|c| format!(" ({c})")).unwrap_or_default()
            ),
        );
    }
    for r in c.requirements.iter().flatten() {
        line("requirement", format!("{} at {}", r.id, r.at));
    }
}
