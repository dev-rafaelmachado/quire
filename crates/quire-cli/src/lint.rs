//! `quire lint [path…]` (LNT-07, TD-30): structure lint in the console, without the app.
//!
//! Reads only: the spec folders found under the paths, the `.specs/STATE.md` of their
//! repositories and the `config.toml`. No index, no network, no git process, and nothing is
//! written anywhere. Exit codes: 0 when no problem reaches `--fail-on`, 1 when one does, 2 for a
//! usage error, 3 when a path, a file of a spec or the configuration cannot be read, or when a
//! folder of the project was refused because it leads out of it (ESC-03). A file left out on
//! purpose (over the size limit, or not UTF-8 text) is named on stderr and does not change the
//! exit code.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use clap::ArgMatches;
use quire_core::lint::{self, Levels, Severity, SkipReason, SpecInput};
use quire_core::preset::{self, Preset};
use quire_core::scan::{self, Discovery, ScanEvent};
use quire_core::scope::{self, Refusal, Scope};
use quire_core::{Config, ScanError};
use serde::Serialize;

/// The arguments of `quire lint`, as clap read them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LintArgs {
    pub paths: Vec<PathBuf>,
    pub json: bool,
    /// `--fail-on warning`: warnings also exit with 1.
    pub fail_on_warning: bool,
    pub preset: Option<String>,
    pub config: Option<PathBuf>,
}

impl LintArgs {
    pub(crate) fn from_matches(m: &ArgMatches) -> Self {
        let one = |name: &str| m.get_one::<String>(name).cloned();
        Self {
            paths: m
                .get_many::<String>("path")
                .map(|v| v.map(PathBuf::from).collect())
                .unwrap_or_default(),
            json: one("format").as_deref() == Some("json"),
            fail_on_warning: one("fail-on").as_deref() == Some("warning"),
            preset: one("preset"),
            config: one("config").map(PathBuf::from),
        }
    }
}

/// What the lint reads from the process: the working directory and where the configuration
/// is. Given explicitly so tests never read the user's own configuration.
#[derive(Debug, Clone)]
pub struct Env {
    pub cwd: PathBuf,
    /// `QUIRE_CONFIG`, as the app reads it (TD-21: must be absolute).
    pub config_var: Option<OsString>,
    /// `<config dir>/quire/config.toml`.
    pub default_config: Option<PathBuf>,
}

impl Env {
    pub fn current() -> Self {
        Self {
            cwd: std::env::current_dir().unwrap_or_default(),
            config_var: std::env::var_os("QUIRE_CONFIG"),
            default_config: Config::default_path(),
        }
    }
}

#[derive(Debug, Serialize)]
struct JsonProblem<'a> {
    path: String,
    line: usize,
    severity: &'static str,
    rule: &'static str,
    message: String,
    params: &'a BTreeMap<String, String>,
}

/// A file or folder left out of the lint, in the JSON report.
#[derive(Debug, Serialize)]
struct JsonSkipped {
    path: String,
    /// `unreadable`, `special-file`, `too-large` or `not-text`; for a folder that is not listed,
    /// `outside-worktree`, `broken-link` or `changed`.
    reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize)]
struct JsonReport<'a> {
    version: u32,
    specs: usize,
    errors: usize,
    warnings: usize,
    info: usize,
    problems: Vec<JsonProblem<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<JsonSkipped>,
}

impl JsonSkipped {
    /// Whether what was left out was meant to be read: the result is incomplete (LNT-07).
    fn is_failure(&self) -> bool {
        !matches!(self.reason, "too-large" | "not-text")
    }
}

fn refusal_reason(why: Refusal) -> &'static str {
    match why {
        Refusal::Outside => "outside-worktree",
        Refusal::Broken => "broken-link",
        Refusal::Changed => "changed",
    }
}

/// The reason of a folder that was not listed, and the error of the system when there is one.
pub(crate) fn refused_reason(e: &ScanError) -> (&'static str, Option<String>) {
    match e {
        ScanError::Refused { why, .. } => (refusal_reason(*why), None),
        ScanError::Io { message, .. } => ("unreadable", Some(message.clone())),
        e => ("unreadable", Some(e.to_string())),
    }
}

/// The reason of a file that was not read, and the error of the system when there is one.
pub(crate) fn skip_reason(why: &SkipReason) -> (&'static str, Option<String>) {
    match why {
        SkipReason::Unreadable(e) => ("unreadable", Some(e.clone())),
        SkipReason::Special => ("special-file", None),
        SkipReason::TooLarge => ("too-large", None),
        SkipReason::NotText => ("not-text", None),
        SkipReason::Refused(why) => (refusal_reason(*why), None),
    }
}

/// What stderr says of something left out, named `path`.
pub(crate) fn left_out(path: &str, reason: &str, error: Option<&str>) -> String {
    match (reason, error) {
        ("unreadable", Some(e)) => format!("cannot read {path}: {e}"),
        ("special-file", _) => format!("{path}: special file, not read"),
        ("too-large", _) => format!(
            "{path}: skipped, larger than {} MiB",
            lint::MAX_BYTES / (1024 * 1024)
        ),
        ("outside-worktree", _) => {
            format!("{path}: the folder leads out of the worktree and was not read")
        }
        ("broken-link", _) => format!("{path}: the folder is a link to a missing folder"),
        ("changed", _) => format!("{path}: the folder kept changing and was not read"),
        _ => format!("{path}: skipped, not UTF-8 text"),
    }
}

/// Fails with the exit code and the message for stderr.
pub(crate) type Fail = (i32, String);

/// The configuration to read: `--config` first, then `QUIRE_CONFIG`, then the default file.
pub(crate) fn config_path(arg: Option<&Path>, env: &Env) -> Option<PathBuf> {
    match (arg, &env.config_var) {
        (Some(p), _) => Some(env.cwd.join(p)),
        (None, Some(v)) => Some(PathBuf::from(v)),
        (None, None) => env.default_config.clone(),
    }
}

/// The configuration, with the preset of `--preset` checked against it.
pub(crate) fn load_config(
    arg: Option<&Path>,
    preset: Option<&str>,
    env: &Env,
) -> Result<Config, Fail> {
    let path = config_path(arg, env);
    if let Some(p) = &path
        && !p.is_absolute()
        && arg.is_none()
        && env.config_var.is_some()
    {
        return Err((
            3,
            format!("QUIRE_CONFIG must be an absolute path, got {}", p.display()),
        ));
    }
    let config = match path {
        // `--config` names a file that must exist; the default one may be missing.
        Some(p) if arg.is_some() && !p.is_file() => {
            Err((3, format!("cannot read the configuration {}", p.display())))
        }
        Some(p) => Config::load(&p).map_err(|e| (3, format!("{}: {e}", p.display()))),
        None => Ok(Config::default()),
    }?;
    if let Some(name) = preset
        && config.preset(name).is_none()
    {
        let known: Vec<&str> = config.preset_names().collect();
        return Err((
            2,
            format!("unknown preset \"{name}\" (known: {})", known.join(", ")),
        ));
    }
    Ok(config)
}

/// The directory that holds `.specs` when `p` is inside one.
pub(crate) fn specs_parent(p: &Path) -> Option<&Path> {
    p.ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == ".specs"))
        .and_then(Path::parent)
}

/// The repository root: going up to a `.git` folder or worktree file, without running git;
/// without one, the folder that holds `.specs` (TD-30).
pub(crate) fn repo_root(specs_parent: &Path) -> PathBuf {
    specs_parent
        .ancestors()
        .find(|a| a.join(".git").exists())
        .unwrap_or(specs_parent)
        .to_path_buf()
}

/// The git common directory of `root`, following a worktree's `.git` file and `commondir`.
fn common_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let gitdir = root.join(text.trim().strip_prefix("gitdir:")?.trim());
    let common = match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(c) => gitdir.join(c.trim()),
        Err(_) => gitdir,
    };
    // `commondir` is usually `../..`: resolve it so the folder name can be read.
    Some(common.canonicalize().unwrap_or(common))
}

/// The `origin` URL of `[remote "origin"]` in the git config, read as text.
fn origin_url(common: &Path) -> Option<String> {
    let text = std::fs::read_to_string(common.join("config")).ok()?;
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.replace(' ', "") == "[remote\"origin\"]";
        } else if inside
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "url"
        {
            return Some(v.trim().to_owned());
        }
    }
    None
}

/// The project name the app would give the repository (DUP-01): the `origin` name, else the
/// folder of the main working tree.
pub(crate) fn project_name(root: &Path) -> String {
    let common = common_dir(root);
    if let Some(name) = common
        .as_deref()
        .and_then(origin_url)
        .as_deref()
        .and_then(quire_core::git::name_from_url)
    {
        return name;
    }
    let main = common
        .as_deref()
        .filter(|c| c.file_name().is_some_and(|n| n == ".git"))
        .and_then(Path::parent)
        .unwrap_or(root);
    let main = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    main.file_name().map_or_else(
        || main.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// `p` without the Windows verbatim prefix.
pub(crate) fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => PathBuf::from(format!(r"\\{rest}")),
        None => PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s)),
    }
}

/// How a path is printed: relative to the working directory when under it, with `/`.
pub(crate) fn display(p: &Path, cwd: &Path) -> String {
    let p = plain(p);
    let shown = p.strip_prefix(plain(cwd)).unwrap_or(&p);
    let parts: Vec<String> = shown
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if shown.is_absolute() {
        p.display().to_string()
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

pub(crate) struct Found {
    /// Spec folders under the paths asked, by folder.
    pub(crate) specs: BTreeMap<PathBuf, Discovery>,
    /// Every spec folder of each `.specs` parent, for the preset suggestion (PST-01).
    pub(crate) all: BTreeMap<PathBuf, Vec<Vec<String>>>,
    /// Folders under the paths asked that were not listed, by their own path, and why (ESC-03).
    pub(crate) refused: BTreeMap<PathBuf, ScanError>,
}

/// `p` without `.` and `..`. A `..` is taken from where the folder before it really is, as the
/// system does.
fn without_dots(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out = out.canonicalize().unwrap_or(out);
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// One path asked, with its links told apart from where they lead.
pub(crate) struct Asked {
    /// The folder to scan: the project of the path, or the path itself.
    pub(crate) root: PathBuf,
    /// The path as asked, inside `root`.
    pub(crate) at: PathBuf,
    /// Where it leads. For a path of a spec that leads out of the project, the last folder on
    /// the way that does not.
    real: PathBuf,
    /// Why the path itself is refused, when it is.
    pub(crate) refused: Option<Refusal>,
}

/// `None` for a file outside `.specs`, which holds no spec. A path inside `.specs` belongs to
/// that project even when a link in it leads to another one (ESC-01).
pub(crate) fn locate(asked: &Path) -> std::io::Result<Option<Asked>> {
    let path = without_dots(asked);
    if let Some(parent) = specs_parent(&path) {
        let root = parent.canonicalize()?;
        let at = root.join(path.strip_prefix(parent).unwrap_or(&path));
        let (real, refused) = match scope::check(&root, &at) {
            Scope::Inside(real) => (real, None),
            Scope::Missing => (at.canonicalize()?, None),
            here => {
                let inside = |p: &Path| match scope::check(&root, p) {
                    Scope::Inside(real) => Some(real),
                    _ => None,
                };
                let real = at.ancestors().find_map(inside);
                let why = if here == Scope::Broken {
                    Refusal::Broken
                } else {
                    Refusal::Outside
                };
                (real.unwrap_or_else(|| root.clone()), Some(why))
            }
        };
        return Ok(Some(Asked {
            root,
            at,
            real,
            refused,
        }));
    }
    let real = asked.canonicalize()?;
    let root = match specs_parent(&real) {
        Some(parent) => parent.to_path_buf(),
        None if real.is_dir() => real.clone(),
        None => return Ok(None),
    };
    Ok(Some(Asked {
        root,
        at: real.clone(),
        real,
        refused: None,
    }))
}

/// What one scan root gave: the spec folders, and the folders that could not be listed.
type Scanned = (Vec<Discovery>, Vec<(PathBuf, ScanError)>);

pub(crate) fn find(paths: &[PathBuf], config: &Config) -> Result<Found, Fail> {
    let filter = config.scan_filter();
    // Each scan root once, even when several paths fall under it.
    let mut roots: BTreeMap<PathBuf, Scanned> = BTreeMap::new();
    let mut specs = BTreeMap::new();
    let mut refused = BTreeMap::new();
    for path in paths {
        let cannot =
            |e: &dyn std::fmt::Display| (3, format!("cannot read {}: {e}", path.display()));
        let Some(asked) = locate(path).map_err(|e| cannot(&e))? else {
            continue;
        };
        let (found, failed) = roots.entry(asked.root.clone()).or_insert_with(|| {
            let (mut found, mut failed) = (Vec::new(), Vec::new());
            scan::scan(std::slice::from_ref(&asked.root), &filter, |e| match e {
                ScanEvent::Found(d) => found.push(d),
                ScanEvent::PathError { path, error } => failed.push((path, error)),
            });
            (found, failed)
        });
        let under = |a: &Path, b: &Path| a.starts_with(b) || b.starts_with(a);
        let mut any = asked.refused.is_none();
        for (path, error) in failed.iter().filter(|(p, _)| under(p, &asked.at)) {
            any = true;
            refused.insert(path.clone(), error.clone());
        }
        for d in found.iter().filter(|d| {
            // Of a refused path, only the spec it is a file of: never the specs beside it.
            asked.real.starts_with(&d.spec_dir)
                || asked.refused.is_none() && d.spec_dir.starts_with(&asked.real)
        }) {
            any = true;
            specs.insert(d.spec_dir.clone(), d.clone());
        }
        if let (false, Some(why)) = (any, asked.refused) {
            let path = asked.at.clone();
            refused.insert(path.clone(), ScanError::Refused { path, why });
        }
    }
    let mut all: BTreeMap<PathBuf, Vec<Vec<String>>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for d in roots.into_values().flat_map(|(found, _)| found) {
        if seen.insert(d.spec_dir.clone()) {
            all.entry(d.repo_root).or_default().push(d.files);
        }
    }
    Ok(Found {
        specs,
        all,
        refused,
    })
}

/// Which preset holds for one repository, and why (said on stderr).
pub(crate) fn choose<'c>(
    preset_arg: Option<&str>,
    config: &'c Config,
    project: &str,
    folders: &[Vec<String>],
) -> (&'c Preset, &'static str) {
    if let Some(p) = preset_arg.and_then(|n| config.preset(n)) {
        return (p, "--preset");
    }
    if config.has_explicit_preset(project) {
        return (config.preset_for(project), "config.toml");
    }
    let refs: Vec<&[String]> = folders.iter().map(Vec::as_slice).collect();
    if let Some(p) = preset::suggest(preset::GENERIC, &refs).and_then(|n| config.preset(n)) {
        return (p, "detected");
    }
    (config.preset_for(project), "default")
}

/// The lint levels of one spec folder, saying each configuration warning once (shared by
/// `quire lint` and `quire status`, so both read the configuration the same way).
pub(crate) fn warn_levels(
    config: &Config,
    project: &str,
    preset: &Preset,
    folder: &str,
    warned: &mut BTreeSet<(String, String)>,
    err: &mut dyn Write,
) -> Levels {
    let (levels, warnings) = Levels::resolve(config, project, &preset.name, folder);
    for w in warnings {
        if warned.insert((w.scope.clone(), w.key.clone())) {
            let value = w
                .value
                .as_deref()
                .map(|v| format!(" ({v})"))
                .unwrap_or_default();
            // The old name of `sdd` (T33): the entry to update, never the old name itself.
            let legacy = match w.code.as_str() {
                "legacy_preset_name" => Some(format!(
                    "{}.{}: old preset name; use \"{}\"",
                    w.scope,
                    w.key,
                    preset::SDD
                )),
                "legacy_preset_table" => Some(format!(
                    "a preset table uses the old name; rename it to [{}.{}]",
                    w.scope, w.key
                )),
                "legacy_preset_table_ignored" => Some(format!(
                    "a preset table with the old name is ignored because [{0}.{1}] exists; \
                     move what you still need to [{0}.{1}] and delete it",
                    w.scope, w.key
                )),
                _ => None,
            };
            if let Some(text) = legacy {
                let _ = writeln!(err, "quire: config: {text}");
                continue;
            }
            let what = match w.code.as_str() {
                "unknown_rule" => "unknown rule",
                "unknown_state_key" => "unknown state key",
                "invalid_phrase" => "invalid phrase for",
                _ => "unknown level for",
            };
            let _ = writeln!(
                err,
                "quire: config: {}: {what} {}{value}, ignored",
                w.scope, w.key
            );
        }
    }
    levels
}

/// Runs `quire lint` and returns the exit code.
pub fn run(a: &LintArgs, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let cwd = env.cwd.canonicalize().unwrap_or_else(|_| env.cwd.clone());
    run_showing(a, env, &|p| display(p, &cwd), out, err)
}

/// [`run`] with `show` writing the paths: the MCP server prints them relative to its roots.
pub(crate) fn run_showing(
    a: &LintArgs,
    env: &Env,
    show: &dyn Fn(&Path) -> String,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match lint_all(a, env, show, out, err) {
        Ok(code) => code,
        Err((code, message)) => {
            let _ = writeln!(err, "quire: {message}");
            code
        }
    }
}

fn lint_all(
    a: &LintArgs,
    env: &Env,
    show: &dyn Fn(&Path) -> String,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Fail> {
    let config = load_config(a.config.as_deref(), a.preset.as_deref(), env)?;
    let paths: Vec<PathBuf> = if a.paths.is_empty() {
        vec![env.cwd.clone()]
    } else {
        a.paths.iter().map(|p| env.cwd.join(p)).collect()
    };
    let found = find(&paths, &config)?;

    // One preset per repository, said once.
    let mut presets: BTreeMap<PathBuf, (&Preset, String)> = BTreeMap::new();
    let mut warned: BTreeSet<(String, String)> = BTreeSet::new();
    let mut problems = Vec::new();
    let mut skipped: Vec<JsonSkipped> = found
        .refused
        .iter()
        .map(|(path, error)| {
            let (reason, error) = refused_reason(error);
            JsonSkipped {
                path: show(path),
                reason,
                error,
            }
        })
        .collect();
    for d in found.specs.values() {
        let entry = presets.entry(d.repo_root.clone()).or_insert_with(|| {
            let project = project_name(&repo_root(&d.repo_root));
            let folders = found.all.get(&d.repo_root).map_or(&[][..], Vec::as_slice);
            let (p, why) = choose(a.preset.as_deref(), &config, &project, folders);
            let _ = writeln!(
                err,
                "quire: {}: preset {} ({why})",
                show(&d.repo_root),
                p.name
            );
            (p, project)
        });
        let (preset, project) = (entry.0, entry.1.clone());
        let levels = warn_levels(&config, &project, preset, &d.folder, &mut warned, err);
        let input = SpecInput::read(&d.spec_dir, &repo_root(&d.repo_root));
        for s in &input.skipped {
            let (reason, error) = skip_reason(&s.reason);
            let entry = JsonSkipped {
                path: show(&s.path),
                reason,
                error,
            };
            if !skipped.iter().any(|k| k.path == entry.path) {
                skipped.push(entry);
            }
        }
        for p in lint::lint(&input, preset, &levels) {
            problems.push((show(&d.spec_dir.join(&p.file)), p));
        }
    }
    problems.sort_by(|(a_path, a), (b_path, b)| {
        (a_path, a.line, a.rule).cmp(&(b_path, b.line, b.rule))
    });
    skipped.sort_by(|a, b| a.path.cmp(&b.path));

    // What was left out is always said; a file the system refused, or a folder that leads out
    // of the worktree, makes the run fail with 3: a clean result would not be true (LNT-07).
    for s in &skipped {
        let _ = writeln!(
            err,
            "quire: {}",
            left_out(&s.path, s.reason, s.error.as_deref())
        );
    }
    let failed = skipped.iter().filter(|s| s.is_failure()).count();
    let only_files = skipped
        .iter()
        .all(|s| !s.is_failure() || matches!(s.reason, "unreadable" | "special-file"));

    let count = |s: Severity| problems.iter().filter(|(_, p)| p.severity == s).count();
    let (errors, warnings, info) = (
        count(Severity::Error),
        count(Severity::Warning),
        count(Severity::Info),
    );
    if a.json {
        let report = JsonReport {
            version: 1,
            specs: found.specs.len(),
            errors,
            warnings,
            info,
            problems: problems
                .iter()
                .map(|(path, p)| JsonProblem {
                    path: path.clone(),
                    line: p.line,
                    severity: p.severity.as_str(),
                    rule: p.rule.name(),
                    message: lint::message_en(p),
                    params: &p.params,
                })
                .collect(),
            skipped,
        };
        let text = serde_json::to_string_pretty(&report)
            .map_err(|e| (3, format!("cannot write the report: {e}")))?;
        let _ = writeln!(out, "{text}");
    } else {
        for (path, p) in &problems {
            let _ = writeln!(
                out,
                "{path}:{}: {} {} {}",
                p.line,
                p.severity.as_str(),
                p.rule.name(),
                lint::message_en(p)
            );
        }
        let _ = writeln!(
            err,
            "quire: {} spec(s): {errors} error(s), {warnings} warning(s), {info} information",
            found.specs.len()
        );
    }
    if failed > 0 {
        return Err((
            3,
            if only_files {
                format!("{failed} file(s) could not be read; the result is incomplete")
            } else {
                format!("{failed} item(s) were not read; the result is incomplete")
            },
        ));
    }
    let failing = errors + if a.fail_on_warning { warnings } else { 0 };
    Ok(i32::from(failing > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_print_relative_with_slashes() {
        let cwd = std::env::temp_dir();
        let inside = cwd.join("repo").join(".specs").join("spec.md");
        assert_eq!(display(&inside, &cwd), "repo/.specs/spec.md");
        assert_eq!(display(&cwd, &cwd), ".");
    }

    #[test]
    fn the_origin_url_is_read_from_the_git_config() {
        let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let git = tmp.path().join("checkout").join(".git");
        std::fs::create_dir_all(&git).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            git.join("config"),
            "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = x/other.git\n[remote \"origin\"]\n\turl = git@host:org/acme_lab.git\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(project_name(&tmp.path().join("checkout")), "acme_lab");
        // Without a remote, the folder of the main working tree.
        std::fs::write(git.join("config"), "[core]\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(project_name(&tmp.path().join("checkout")), "checkout");
        // A worktree's `.git` file leads to the common directory.
        let wt = tmp.path().join("wt");
        let admin = git.join("worktrees").join("wt");
        std::fs::create_dir_all(&admin).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(&wt).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(admin.join("commondir"), "../..\n").unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display()))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(project_name(&wt), "checkout");
    }
}
