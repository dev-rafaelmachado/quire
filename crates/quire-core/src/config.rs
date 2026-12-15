//! User configuration (`config.toml` in the system config directory, A2).
//!
//! ```toml
//! scan_paths = ["~/projects"]
//! poll_interval_ms = 3000
//!
//! [projects."acme_gateway"]
//! preset = "sdd"
//! alias = "gateway"
//! issue_url_base = "https://tracker.example/browse/"
//!
//! [presets.sdd]                # override a built-in preset, or define a new one
//! extends = "sdd"              # base preset (defaults to the same name if built in, else generic)
//! primary_files = ["spec.md", "tasks.md"]
//! ```
//!
//! Unknown keys are rejected so typos surface. Every error carries the line and column. The old
//! name of the `sdd` preset is still read as `sdd` (T33, see [`preset::canonical_name`]).

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Deserialize;
use toml::Spanned;

use crate::error::{ConfigError, InvalidReason};
use crate::preset::{self, Preset, PrimaryFiles, TasksGrammar};
use crate::state::StateSettings;

pub const DEFAULT_POLL_INTERVAL_MS: u64 = 3000;

/// How a path is watched (TD-05). `Auto` decides by filesystem and path kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WatchMode {
    #[default]
    Auto,
    Native,
    Poll,
}

impl WatchMode {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "native" => Some(Self::Native),
            "poll" => Some(Self::Poll),
            _ => None,
        }
    }
}

/// What the app shows when it opens without a target from the command line (A2c, RES-02).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OnOpen {
    /// The home screen ("Continuar" and the queue).
    #[default]
    Home,
    /// The last spec opened, when it is still there; the home screen otherwise.
    LastSpec,
    /// Nothing open.
    Empty,
}

impl OnOpen {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::LastSpec => "last-spec",
            Self::Empty => "empty",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "home" => Some(Self::Home),
            "last-spec" => Some(Self::LastSpec),
            "empty" => Some(Self::Empty),
            _ => None,
        }
    }
}

/// Recent specs shown on the home screen by default (RES-01) and the range allowed.
pub const DEFAULT_RECENTS: u32 = 8;
pub const RECENTS_RANGE: std::ops::RangeInclusive<u32> = 1..=20;

/// UI theme saved in `config.toml` (T23). Dark is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectConfig {
    pub preset: Option<String>,
    pub alias: Option<String>,
    pub issue_url_base: Option<String>,
    /// Checking tasks from the app is on for this project (CHK-01). Off by default.
    pub tasks_checkbox: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub scan_paths: Vec<PathBuf>,
    pub poll_interval_ms: u64,
    /// Keyed by project name (the `origin` name or folder name, DUP-01).
    pub projects: BTreeMap<String, ProjectConfig>,
    /// Default watch mode (`[watch] mode`).
    pub watch_mode: WatchMode,
    /// Per-path overrides (`[watch.paths]`); the longest matching prefix wins.
    pub watch_paths: BTreeMap<PathBuf, WatchMode>,
    pub theme: Option<Theme>,
    /// UI language as written (`pt-BR`, `en`); absent = the system's (DEB-10). Kept as text:
    /// the UI decides what it supports, so an unknown value never invalidates the file.
    pub language: Option<String>,
    /// Lint levels as written (LNT-03); read by `lint::Levels`.
    pub lint: LintSettings,
    /// `state` tables as written (STA-15); read by `state::StateVocabulary::resolve`.
    pub state: StateSettings,
    /// `remember_seen`: keep what the reader saw between sessions (USR-06). On by default;
    /// off, nothing is written to `seen.sqlite`.
    pub remember_seen: bool,
    /// `on_open`: what opens with the app (RES-02). Home by default.
    pub on_open: OnOpen,
    /// `recents`: how many recent specs the home screen shows (RES-01). 8 by default.
    pub recents: u32,
    /// Where the file still writes the old name of the `sdd` preset (T33), for the config lint.
    pub legacy_preset_names: Vec<LegacyPresetName>,
    presets: BTreeMap<String, Preset>,
}

/// A place where `config.toml` names the `sdd` preset by its old name (T33). It is read as
/// `sdd`; the config lint says so once, where it matters. Nothing here holds the old name, so no
/// message built from it can show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyPresetName {
    /// TOML path of the entry's table, `projects.<name>` or `presets.<name>`; `presets` for a
    /// `[presets.<old name>]` table.
    pub scope: String,
    /// `preset` or `extends`; `sdd` for a table (the name to give it).
    pub key: String,
    pub kind: LegacyKind,
    /// The project whose `preset` it is, if any.
    pub project: Option<String>,
    /// The preset whose definition it is in, if any (`sdd` for its own table).
    pub preset: Option<String>,
}

/// What names `sdd` by its old name (T33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegacyKind {
    /// A project's `preset` or a preset's `extends`.
    Reference,
    /// The `[presets.<old name>]` table, with its `lint` and `state` tables, read as `sdd`.
    Table,
    /// The same table when `[presets.sdd]` also exists: that one wins and this one is ignored.
    IgnoredTable,
}

/// The `lint` tables of `config.toml`, kept as written: unknown rules and levels are warnings
/// of the lint, never errors of the file (LNT-03).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LintSettings {
    /// `[presets.<name>.lint]`, by preset name.
    pub presets: BTreeMap<String, BTreeMap<String, toml::Value>>,
    /// `[projects.<name>.lint]`, by project name, with its `specs."<folder>"` tables.
    pub projects: BTreeMap<String, BTreeMap<String, toml::Value>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scan_paths: vec![],
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            projects: BTreeMap::new(),
            watch_mode: WatchMode::Auto,
            watch_paths: BTreeMap::new(),
            theme: None,
            language: None,
            lint: LintSettings::default(),
            state: StateSettings::default(),
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
            legacy_preset_names: vec![],
            presets: builtin_presets(),
        }
    }
}

fn builtin_presets() -> BTreeMap<String, Preset> {
    [Preset::generic(), Preset::sdd()]
        .into_iter()
        .map(|p| (p.name.clone(), p))
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    scan_paths: Vec<String>,
    poll_interval_ms: Option<u64>,
    #[serde(default)]
    projects: BTreeMap<String, RawProject>,
    #[serde(default)]
    presets: BTreeMap<String, RawPreset>,
    watch: Option<RawWatch>,
    theme: Option<Spanned<String>>,
    language: Option<String>,
    remember_seen: Option<bool>,
    on_open: Option<Spanned<String>>,
    recents: Option<Spanned<i64>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWatch {
    mode: Option<Spanned<String>>,
    #[serde(default)]
    paths: BTreeMap<String, Spanned<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProject {
    #[serde(default)]
    tasks_checkbox: bool,
    preset: Option<Spanned<String>>,
    alias: Option<String>,
    issue_url_base: Option<String>,
    lint: Option<BTreeMap<String, toml::Value>>,
    state: Option<toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPreset {
    extends: Option<Spanned<String>>,
    primary_files: Option<Vec<String>>,
    primary_extensions: Option<Vec<String>>,
    header_files: Option<Vec<String>>,
    tasks: Option<Spanned<String>>,
    id_pattern: Option<Spanned<String>>,
    issue_key_pattern: Option<Spanned<String>>,
    decision_pattern: Option<Spanned<String>>,
    file_line: Option<bool>,
    lint: Option<BTreeMap<String, toml::Value>>,
    state: Option<toml::Value>,
    templates: Option<BTreeMap<String, String>>,
}

/// 1-based line and column of a byte offset.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

fn invalid(text: &str, span: Range<usize>, message: String) -> ConfigError {
    invalid_for(InvalidReason::Value, text, span, message)
}

fn invalid_for(
    reason: InvalidReason,
    text: &str,
    span: Range<usize>,
    message: String,
) -> ConfigError {
    let (line, column) = position(text, span.start);
    ConfigError::Invalid {
        line,
        column,
        reason,
        message,
    }
}

/// An error of the `toml` crate. It reports broken TOML and valid TOML that does not fit the
/// configuration (an unknown key, a value of another type) the same way; the user fixes them
/// differently, so they are told apart here.
fn parse_error(text: &str, e: &toml::de::Error) -> ConfigError {
    let (line, column) = e.span().map_or((0, 0), |s| position(text, s.start));
    let message = e.message().to_owned();
    if toml::from_str::<toml::Table>(text).is_err() {
        return ConfigError::Parse {
            line,
            column,
            message,
        };
    }
    let reason = if message.starts_with("unknown field") {
        InvalidReason::UnknownKey
    } else {
        InvalidReason::Value
    };
    ConfigError::Invalid {
        line,
        column,
        reason,
        message,
    }
}

fn compile(
    text: &str,
    field: &Option<Spanned<String>>,
    name: &str,
) -> Result<Option<Option<Regex>>, ConfigError> {
    let Some(src) = field else { return Ok(None) };
    if src.get_ref().is_empty() {
        return Ok(Some(None)); // "" disables the pattern
    }
    Regex::new(src.get_ref())
        .map(|r| Some(Some(r)))
        .map_err(|e| invalid(text, src.span(), format!("invalid {name}: {e}")))
}

/// Builds the presets of `config.toml`, each after its base (T33): the order of the names in the
/// file does not matter, and the `sdd` table is already the one chosen between its two names.
struct PresetResolver<'a> {
    text: &'a str,
    /// The table of each preset, by canonical name.
    tables: &'a BTreeMap<String, &'a RawPreset>,
    builtins: &'a BTreeMap<String, Preset>,
    built: &'a mut BTreeMap<String, Preset>,
    /// The presets being built, base last, to report a cycle.
    chain: Vec<String>,
    legacy: &'a mut Vec<LegacyPresetName>,
}

impl PresetResolver<'_> {
    fn build(&mut self, name: &str) -> Result<(), ConfigError> {
        if self.built.contains_key(name) {
            return Ok(());
        }
        let text = self.text;
        let rp = self.tables[name];
        self.chain.push(name.to_owned());
        // No `extends`: the built-in preset of the same name, else `generic`, as configured.
        let base = match &rp.extends {
            Some(b) => {
                if preset::is_legacy_name(b.get_ref()) {
                    self.legacy.push(LegacyPresetName {
                        scope: format!("presets.{name}"),
                        key: "extends".into(),
                        kind: LegacyKind::Reference,
                        project: None,
                        preset: Some(name.to_owned()),
                    });
                }
                preset::canonical_name(b.get_ref())
            }
            None if self.builtins.contains_key(name) => name,
            None => preset::GENERIC,
        };
        // A table base is built first, except that a preset that extends its own built-in name
        // builds on the built-in one; a custom preset that extends its own name is a cycle.
        let table_base =
            self.tables.contains_key(base) && (base != name || !self.builtins.contains_key(base));
        let mut p = if table_base {
            if self.chain.iter().any(|c| c == base) {
                return Err(self.cycle(base));
            }
            self.build(base)?;
            self.built[base].clone()
        } else {
            match (self.builtins.get(base), &rp.extends) {
                (Some(p), _) => p.clone(),
                (None, Some(b)) => {
                    return Err(invalid_for(
                        InvalidReason::UnknownPreset,
                        text,
                        b.span(),
                        format!("unknown base preset \"{}\"", b.get_ref()),
                    ));
                }
                (None, None) => Preset::generic(),
            }
        };
        p.name = name.to_owned();
        if let Some(files) = &rp.primary_files {
            p.primary_files = PrimaryFiles::Names(files.clone());
        }
        if let Some(exts) = &rp.primary_extensions {
            p.primary_files = PrimaryFiles::Extensions(
                exts.iter()
                    .map(|e| e.trim_start_matches('.').to_owned())
                    .collect(),
            );
        }
        if let Some(h) = &rp.header_files {
            p.header_files = h.clone();
        }
        if let Some(t) = &rp.tasks {
            p.tasks = match t.get_ref().as_str() {
                "phases" => TasksGrammar::Phases,
                "none" => TasksGrammar::None,
                other => {
                    return Err(invalid(
                        text,
                        t.span(),
                        format!("tasks must be \"phases\" or \"none\", got \"{other}\""),
                    ));
                }
            };
        }
        if let Some(r) = compile(text, &rp.id_pattern, "id_pattern")? {
            p.id_pattern = r;
        }
        if let Some(r) = compile(text, &rp.issue_key_pattern, "issue_key_pattern")? {
            p.issue_key_pattern = r;
        }
        if let Some(r) = compile(text, &rp.decision_pattern, "decision_pattern")? {
            p.decision_pattern = r;
        }
        if let Some(b) = rp.file_line {
            p.file_line = b;
        }
        if let Some(t) = &rp.templates {
            for (file, text) in t {
                p.templates.insert(file.clone(), text.clone());
            }
        }
        self.chain.pop();
        self.built.insert(name.to_owned(), p);
        Ok(())
    }

    /// The error for a chain of `extends` that comes back to `base`, which is being built: at the
    /// first explicit `extends` of the cycle (one always is, as only `generic` is implicit).
    fn cycle(&self, base: &str) -> ConfigError {
        let members: Vec<&String> = self.chain.iter().skip_while(|c| *c != base).collect();
        let names: Vec<String> = members
            .iter()
            .map(|c| c.as_str())
            .chain(std::iter::once(base))
            .map(|c| format!("\"{c}\""))
            .collect();
        let span = members
            .iter()
            .find_map(|c| self.tables[c.as_str()].extends.as_ref())
            .map_or(0..0, Spanned::span);
        invalid_for(
            InvalidReason::PresetCycle,
            self.text,
            span,
            format!("preset inheritance cycle: {}", names.join(" -> ")),
        )
    }
}

impl Config {
    /// Parses `config.toml` text. Paths starting with `~/` are expanded.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let raw: RawConfig = toml::from_str(text).map_err(|e| parse_error(text, &e))?;
        let mut lint = LintSettings::default();
        let mut state = StateSettings::default();
        let mut legacy_preset_names = Vec::new();
        // First the table of each preset: the one under the old name of `sdd` is the `sdd`
        // table, unless the file also has `[presets.sdd]`, which wins (T33).
        let sdd_written = raw.presets.contains_key(preset::SDD);
        let mut tables: BTreeMap<String, &RawPreset> = BTreeMap::new();
        for (written, rp) in &raw.presets {
            if preset::is_legacy_name(written) {
                legacy_preset_names.push(LegacyPresetName {
                    scope: "presets".into(),
                    key: preset::SDD.into(),
                    kind: if sdd_written {
                        LegacyKind::IgnoredTable
                    } else {
                        LegacyKind::Table
                    },
                    project: None,
                    preset: Some(preset::SDD.into()),
                });
                if sdd_written {
                    continue;
                }
            }
            tables.insert(preset::canonical_name(written).to_owned(), rp);
        }
        for (name, rp) in &tables {
            if let Some(t) = &rp.lint {
                lint.presets.insert(name.clone(), t.clone());
            }
            if let Some(t) = &rp.state {
                state.presets.insert(name.clone(), t.clone());
            }
        }
        // Then each preset after its base, whatever the order of the names in the file.
        let builtins = builtin_presets();
        let mut built = BTreeMap::new();
        let mut resolver = PresetResolver {
            text,
            tables: &tables,
            builtins: &builtins,
            built: &mut built,
            chain: Vec::new(),
            legacy: &mut legacy_preset_names,
        };
        for name in tables.keys() {
            resolver.build(name)?;
        }
        let mut presets = builtins;
        presets.extend(built);
        let mut projects = BTreeMap::new();
        for (name, rp) in raw.projects {
            if let Some(t) = rp.lint {
                lint.projects.insert(name.clone(), t);
            }
            if let Some(t) = rp.state {
                state.projects.insert(name.clone(), t);
            }
            if let Some(p) = rp
                .preset
                .as_ref()
                .filter(|p| !presets.contains_key(preset::canonical_name(p.get_ref())))
            {
                return Err(invalid_for(
                    InvalidReason::UnknownPreset,
                    text,
                    p.span(),
                    format!("unknown preset \"{}\" for project \"{name}\"", p.get_ref()),
                ));
            }
            if rp
                .preset
                .as_ref()
                .is_some_and(|p| preset::is_legacy_name(p.get_ref()))
            {
                legacy_preset_names.push(LegacyPresetName {
                    scope: format!("projects.{name}"),
                    key: "preset".into(),
                    kind: LegacyKind::Reference,
                    project: Some(name.clone()),
                    preset: None,
                });
            }
            projects.insert(
                name,
                ProjectConfig {
                    preset: rp
                        .preset
                        .map(|p| preset::canonical_name(p.get_ref()).to_owned()),
                    alias: rp.alias,
                    issue_url_base: rp.issue_url_base,
                    tasks_checkbox: rp.tasks_checkbox,
                },
            );
        }
        let mode_of = |m: &Spanned<String>| {
            WatchMode::parse(m.get_ref()).ok_or_else(|| {
                invalid(
                    text,
                    m.span(),
                    format!(
                        "watch mode must be \"auto\", \"native\" or \"poll\", got \"{}\"",
                        m.get_ref()
                    ),
                )
            })
        };
        let (watch_mode, watch_paths) = match &raw.watch {
            Some(w) => {
                let mode = w
                    .mode
                    .as_ref()
                    .map(mode_of)
                    .transpose()?
                    .unwrap_or_default();
                let mut paths = BTreeMap::new();
                for (path, m) in &w.paths {
                    paths.insert(expand_home(path), mode_of(m)?);
                }
                (mode, paths)
            }
            None => (WatchMode::Auto, BTreeMap::new()),
        };
        let theme = match &raw.theme {
            None => None,
            Some(t) => Some(match t.get_ref().as_str() {
                "dark" => Theme::Dark,
                "light" => Theme::Light,
                other => {
                    return Err(invalid(
                        text,
                        t.span(),
                        format!("theme must be \"dark\" or \"light\", got \"{other}\""),
                    ));
                }
            }),
        };
        let on_open = match &raw.on_open {
            None => OnOpen::default(),
            Some(o) => OnOpen::parse(o.get_ref()).ok_or_else(|| {
                invalid(
                    text,
                    o.span(),
                    format!(
                        "on_open must be \"home\", \"last-spec\" or \"empty\", got \"{}\"",
                        o.get_ref()
                    ),
                )
            })?,
        };
        let recents = match &raw.recents {
            None => DEFAULT_RECENTS,
            Some(n) => u32::try_from(*n.get_ref())
                .ok()
                .filter(|n| RECENTS_RANGE.contains(n))
                .ok_or_else(|| {
                    invalid(
                        text,
                        n.span(),
                        format!("recents must be between 1 and 20, got {}", n.get_ref()),
                    )
                })?,
        };
        Ok(Self {
            theme,
            lint,
            on_open,
            recents,
            state,
            language: raw.language.filter(|l| !l.trim().is_empty()),
            remember_seen: raw.remember_seen.unwrap_or(true),
            watch_mode,
            watch_paths,
            scan_paths: raw.scan_paths.iter().map(|p| expand_home(p)).collect(),
            poll_interval_ms: raw.poll_interval_ms.unwrap_or(DEFAULT_POLL_INTERVAL_MS),
            projects,
            legacy_preset_names,
            presets,
        })
    }

    /// Loads the file; a missing file means the default configuration. Relative scan paths
    /// are resolved against the directory of the file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match fs::read_to_string(path) {
            Ok(text) => {
                let mut config = Self::parse(&text)?;
                if let Some(base) = path.parent() {
                    for p in &mut config.scan_paths {
                        if p.is_relative() {
                            *p = base.join(&*p);
                        }
                    }
                    config.watch_paths = std::mem::take(&mut config.watch_paths)
                        .into_iter()
                        .map(|(p, m)| (if p.is_relative() { base.join(p) } else { p }, m))
                        .collect();
                }
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ConfigError::from_io(path, &e)),
        }
    }

    /// `<config dir>/quire/config.toml` (A2).
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("quire").join("config.toml"))
    }

    /// Preset of a project: configured one, else `generic` (PST-01).
    pub fn preset_for(&self, project_name: &str) -> &Preset {
        self.projects
            .get(project_name)
            .and_then(|p| p.preset.as_ref())
            .and_then(|name| self.presets.get(name))
            .or_else(|| self.presets.get(preset::GENERIC))
            .unwrap_or_else(|| unreachable_generic())
    }

    pub fn has_explicit_preset(&self, project_name: &str) -> bool {
        self.projects
            .get(project_name)
            .is_some_and(|p| p.preset.is_some())
    }

    /// Configured watch mode for a path: longest `[watch.paths]` prefix, else `[watch] mode`.
    pub fn watch_mode_for(&self, path: &Path) -> WatchMode {
        self.watch_paths
            .iter()
            .filter(|(p, _)| path.starts_with(p))
            .max_by_key(|(p, _)| p.components().count())
            .map_or(self.watch_mode, |(_, m)| *m)
    }

    pub fn alias_for(&self, project_name: &str) -> Option<&str> {
        self.projects
            .get(project_name)
            .and_then(|p| p.alias.as_deref())
    }

    /// The preset called `name`; the old name of `sdd` finds `sdd` (T33).
    pub fn preset(&self, name: &str) -> Option<&Preset> {
        self.presets.get(preset::canonical_name(name))
    }

    pub fn preset_names(&self) -> impl Iterator<Item = &str> {
        self.presets.keys().map(String::as_str)
    }

    /// Scan filter: a folder is a spec candidate when any known preset sees a primary file in
    /// it. Each project then keeps only folders that match its own preset (DSC-02).
    pub fn scan_filter(&self) -> impl Fn(&[String]) -> bool + Sync + '_ {
        move |files: &[String]| {
            self.presets
                .values()
                .any(|p| files.iter().any(|f| p.is_primary(f)))
        }
    }
}

/// The part of `config.toml` the preferences screen edits (T23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// As the user typed them (`~` allowed).
    pub scan_paths: Vec<String>,
    pub poll_interval_ms: u64,
    pub theme: Option<Theme>,
    /// `None` removes the key: the UI follows the system language.
    pub language: Option<String>,
    /// Projects to write; a project with no setting is removed from the file.
    pub projects: Vec<(String, ProjectConfig)>,
    /// Written only when off: the default needs no key.
    pub remember_seen: bool,
    /// Written only when not the home screen.
    pub on_open: OnOpen,
    /// Written only when not the default (8).
    pub recents: u32,
}

/// Sets `key` to `value`, keeping the comments around an existing entry (they belong to the
/// key's and the value's decor in toml_edit).
fn put(table: &mut toml_edit::Table, key: &str, value: impl Into<toml_edit::Value>) {
    let mut value: toml_edit::Value = value.into();
    match table.get_mut(key) {
        Some(toml_edit::Item::Value(old)) => {
            let decor = old.decor().clone();
            *value.decor_mut() = decor;
            *old = value;
        }
        _ => {
            table.insert(key, toml_edit::Item::Value(value));
        }
    }
}

/// Removes `key`; comment lines written above it (its key's prefix decor) move to the next
/// key, so removing a setting never deletes a comment the user wrote (DEB-10). Keys are
/// printed before the sub-tables, so the next key is the next plain value; with none left the
/// comment goes above the first sub-table, else to the end of the table.
fn remove_keeping_comments(table: &mut toml_edit::Table, key: &str) {
    let prefix = table
        .key(key)
        .and_then(|k| k.leaf_decor().prefix())
        .and_then(|p| p.as_str())
        .filter(|p| p.contains('#'))
        .map(str::to_owned);
    let next = table
        .iter()
        .skip_while(|(k, _)| *k != key)
        .skip(1)
        .find(|(_, item)| item.is_value())
        .map(|(k, _)| k.to_owned());
    table.remove(key);
    let Some(prefix) = prefix else { return };
    let join = |rest: Option<&toml_edit::RawString>| {
        format!("{prefix}{}", rest.and_then(|p| p.as_str()).unwrap_or(""))
    };
    if let Some(mut next_key) = next.and_then(|n| table.key_mut(&n)) {
        let text = join(next_key.leaf_decor().prefix());
        next_key.leaf_decor_mut().set_prefix(text);
        return;
    }
    let first_table = table
        .iter()
        .filter_map(|(k, item)| item.as_table().map(|t| (k.to_owned(), t.position())))
        .filter(|(_, at)| at.is_some())
        .min_by_key(|(_, at)| *at)
        .map(|(k, _)| k);
    if let Some(sub) = first_table.and_then(|k| table.get_mut(&k)?.as_table_mut()) {
        let text = join(sub.decor().prefix());
        sub.decor_mut().set_prefix(text);
        return;
    }
    let trailing = table
        .decor()
        .suffix()
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_owned();
    table
        .decor_mut()
        .set_suffix(format!("{trailing}\n{}", prefix.trim_end()));
}

fn set_or_remove(table: &mut toml_edit::Table, key: &str, value: Option<&str>) {
    match value {
        Some(v) => put(table, key, v),
        None => remove_keeping_comments(table, key),
    }
}

/// Writes `settings` into the `config.toml` at `path`, keeping comments and every other
/// section as they were. The result is validated before anything is written, and the file
/// is replaced atomically. Only called on an explicit save by the user.
pub fn save_settings(path: &Path, settings: &Settings) -> Result<Config, ConfigError> {
    let io = |e: std::io::Error| ConfigError::from_io(path, &e);
    let current = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(e)),
    };
    let mut doc: toml_edit::DocumentMut = current.parse().map_err(|e: toml_edit::TomlError| {
        let (line, column) = e.span().map_or((0, 0), |s| position(&current, s.start));
        ConfigError::Parse {
            line,
            column,
            message: e.message().to_owned(),
        }
    })?;
    let root = doc.as_table_mut();
    let mut paths = toml_edit::Array::new();
    for p in &settings.scan_paths {
        paths.push(p.as_str());
    }
    put(root, "scan_paths", paths);
    put(
        root,
        "poll_interval_ms",
        i64::try_from(settings.poll_interval_ms).unwrap_or(i64::MAX),
    );
    set_or_remove(root, "theme", settings.theme.map(Theme::as_str));
    set_or_remove(root, "language", settings.language.as_deref());
    if settings.remember_seen {
        remove_keeping_comments(root, "remember_seen");
    } else {
        put(root, "remember_seen", false);
    }
    match settings.on_open {
        OnOpen::Home => remove_keeping_comments(root, "on_open"),
        other => put(root, "on_open", other.as_str()),
    }
    if settings.recents == DEFAULT_RECENTS {
        remove_keeping_comments(root, "recents");
    } else {
        put(root, "recents", i64::from(settings.recents));
    }
    if !root.contains_key("projects") {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        root.insert("projects", toml_edit::Item::Table(t));
    }
    if let Some(projects) = root
        .get_mut("projects")
        .and_then(toml_edit::Item::as_table_mut)
    {
        for (name, pc) in &settings.projects {
            let empty = pc.preset.is_none()
                && pc.alias.is_none()
                && pc.issue_url_base.is_none()
                && !pc.tasks_checkbox;
            if empty {
                projects.remove(name);
                continue;
            }
            if !projects.contains_key(name) {
                projects.insert(name, toml_edit::Item::Table(toml_edit::Table::new()));
            }
            if let Some(t) = projects
                .get_mut(name)
                .and_then(toml_edit::Item::as_table_mut)
            {
                set_or_remove(t, "preset", pc.preset.as_deref());
                set_or_remove(t, "alias", pc.alias.as_deref());
                set_or_remove(t, "issue_url_base", pc.issue_url_base.as_deref());
                if pc.tasks_checkbox {
                    put(t, "tasks_checkbox", true);
                } else {
                    remove_keeping_comments(t, "tasks_checkbox");
                }
            }
        }
    }
    let text = doc.to_string();
    Config::parse(&text)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, &text).map_err(io)?;
    fs::rename(&tmp, path).map_err(io)?;
    Config::load(path)
}

/// `generic` is always registered; this only exists to avoid an `unwrap` on that invariant.
fn unreachable_generic() -> &'static Preset {
    static GENERIC: std::sync::OnceLock<Preset> = std::sync::OnceLock::new();
    GENERIC.get_or_init(Preset::generic)
}

fn expand_home(p: &str) -> PathBuf {
    match (
        p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")),
        std::env::home_dir(),
    ) {
        (Some(rest), Some(home)) => home.join(rest),
        _ if p == "~" => std::env::home_dir().unwrap_or_else(|| PathBuf::from(p)),
        _ => PathBuf::from(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_is_the_default() {
        let c = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert_eq!(c.poll_interval_ms, 3000);
        assert_eq!(c.preset_for("anything").name, "generic");
    }

    #[test]
    fn project_preset_and_alias() {
        let c = Config::parse(
            r#"
scan_paths = ["~/projects", "/abs"]
poll_interval_ms = 1500

[projects."acme_gateway"]
preset = "sdd"
alias = "gateway"
issue_url_base = "https://tracker.example/browse/"
"#,
        )
        .unwrap();
        assert_eq!(c.preset_for("acme_gateway").name, "sdd");
        assert_eq!(c.preset_for("acme_billing").name, "generic");
        assert_eq!(c.alias_for("acme_gateway"), Some("gateway"));
        assert_eq!(c.poll_interval_ms, 1500);
        assert_eq!(c.scan_paths[1], PathBuf::from("/abs"));
        if let Some(home) = std::env::home_dir() {
            assert_eq!(c.scan_paths[0], home.join("projects"));
        }
    }

    #[test]
    fn switching_the_preset_changes_primary_files() {
        let generic = Config::parse("").unwrap();
        let sdd = Config::parse("[projects.p]\npreset = \"sdd\"\n").unwrap();
        assert!(generic.preset_for("p").is_primary("notes.md"));
        assert!(!sdd.preset_for("p").is_primary("notes.md"));
        assert!(sdd.preset_for("p").is_primary("spec.md"));
    }

    #[test]
    fn presets_can_be_overridden_and_defined() {
        let c = Config::parse(
            r#"
[presets.sdd]
primary_files = ["spec.md", "tasks.md"]

[presets.team]
extends = "sdd"
issue_key_pattern = '^(proj-\d+)-'
id_pattern = ""

[presets.docs]
primary_extensions = [".md", "txt"]
tasks = "none"

[projects.a]
preset = "team"
"#,
        )
        .unwrap();
        assert!(!c.preset("sdd").unwrap().is_primary("design.md"));
        let team = c.preset_for("a");
        assert_eq!(team.name, "team");
        assert!(team.is_primary("spec.md") && !team.is_primary("design.md"));
        assert_eq!(team.issue_key("proj-7-x").as_deref(), Some("PROJ-7"));
        assert!(team.id_pattern.is_none());
        assert!(c.preset("docs").unwrap().is_primary("a.txt"));
        assert!(c.scan_filter()(&["a.txt".to_owned()]));
    }

    /// The old name of `sdd` as a project's preset, a preset table and a base (T33).
    const LEGACY: &str = r#"
[projects.p]
preset = "exban"

[presets.exban]
primary_files = ["spec.md", "tasks.md"]

[presets.exban.lint]
duplicate-id = "off"

[presets.exban.state.note]
ci = ["aguardando CI"]

[presets.team]
extends = "exban"
"#;

    #[test]
    fn the_old_name_of_sdd_is_read_as_sdd_and_never_listed() {
        let c = Config::parse(LEGACY).unwrap();
        assert_eq!(c.preset_for("p").name, "sdd");
        assert_eq!(c.projects["p"].preset.as_deref(), Some("sdd"));
        assert!(c.has_explicit_preset("p"));
        // `[presets.exban]` overrides `sdd`, and `team` extends that override.
        assert!(!c.preset("sdd").unwrap().is_primary("design.md"));
        assert!(!c.preset("team").unwrap().is_primary("design.md"));
        assert_eq!(c.preset("exban").unwrap().name, "sdd");
        assert!(c.lint.presets.contains_key("sdd") && c.state.presets.contains_key("sdd"));
        assert!(!c.lint.presets.contains_key("exban") && !c.state.presets.contains_key("exban"));
        assert_eq!(
            c.preset_names().collect::<Vec<_>>(),
            ["generic", "sdd", "team"]
        );
        let legacy: Vec<(&str, &str)> = c
            .legacy_preset_names
            .iter()
            .map(|l| (l.scope.as_str(), l.key.as_str()))
            .collect();
        // Each place is named without the old name: the table by the name to give it.
        assert_eq!(
            legacy,
            [
                ("presets", "sdd"),
                ("presets.team", "extends"),
                ("projects.p", "preset")
            ]
        );
        assert_eq!(c.legacy_preset_names[0].kind, LegacyKind::Table);
        assert!(Config::parse("").unwrap().legacy_preset_names.is_empty());
        let unknown = Config::parse("[presets.team]\nextends = \"exbanx\"\n").unwrap_err();
        assert!(unknown.to_string().contains("exbanx"), "{unknown}");
    }

    #[test]
    fn the_old_name_of_sdd_is_said_by_the_config_lint_where_it_matters() {
        use crate::lint::Levels;
        let c = Config::parse(LEGACY).unwrap();
        let legacy = |w: &[crate::lint::LintWarning]| -> Vec<String> {
            w.iter()
                .filter(|w| w.code.starts_with("legacy_preset"))
                .inspect(|w| assert_eq!(w.value, None))
                .map(|w| format!("{}.{}={}", w.scope, w.key, w.code))
                .collect()
        };
        let (levels, warnings) = Levels::resolve(&c, "p", "sdd", "spec-01");
        assert_eq!(
            levels.of(crate::lint::Rule::DuplicateId),
            crate::lint::Severity::Off
        );
        assert_eq!(
            legacy(&warnings),
            [
                "presets.sdd=legacy_preset_table",
                "projects.p.preset=legacy_preset_name"
            ]
        );
        let (_, warnings) = Levels::resolve(&c, "q", "team", "spec-01");
        assert_eq!(
            legacy(&warnings),
            ["presets.team.extends=legacy_preset_name"]
        );
        let (_, warnings) = Levels::resolve(&c, "q", "generic", "spec-01");
        assert!(legacy(&warnings).is_empty());
        let all = Levels::warnings(&c);
        assert_eq!(legacy(&all).len(), 3);
        // No field of any warning repeats the old name, so no screen can show it (T33).
        let old = LEGACY_NAME;
        assert!(
            all.iter().all(|w| ![&w.scope, &w.key, &w.code]
                .into_iter()
                .chain(w.value.as_ref())
                .any(|f| f.contains(old))),
            "{all:?}"
        );
    }

    #[test]
    fn with_both_names_the_sdd_table_wins() {
        let c = Config::parse(
            "[presets.exban]\nprimary_files = [\"tasks.md\"]\n[presets.exban.lint]\nduplicate-id = \"off\"\n\
             [presets.sdd]\nprimary_files = [\"spec.md\"]\n",
        )
        .unwrap();
        let sdd = c.preset("sdd").unwrap();
        assert!(sdd.is_primary("spec.md") && !sdd.is_primary("tasks.md"));
        assert!(c.lint.presets.is_empty());
        assert_eq!(c.preset_names().collect::<Vec<_>>(), ["generic", "sdd"]);
        let kinds: Vec<LegacyKind> = c.legacy_preset_names.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, [LegacyKind::IgnoredTable]);
    }

    /// The old name of `sdd`, spelled once for the tests below.
    const LEGACY_NAME: &str = "exban";

    /// A base table `[presets.<table>]` with its `lint` and `state` tables, and a preset
    /// `derived` that extends it as `base`; with `decoy`, a different table under the other name
    /// of `sdd` too, which `[presets.sdd]` must win over.
    fn inheritance(table: &str, base: &str, derived: &str, decoy: bool) -> String {
        let mut text = String::new();
        if decoy {
            let other = if table == preset::SDD {
                LEGACY_NAME
            } else {
                preset::SDD
            };
            text.push_str(&format!(
                "[presets.{other}]\ntasks = \"phases\"\nprimary_files = [\"other.md\"]\n\
                 [presets.{other}.lint]\nduplicate-id = \"error\"\nunknown-id = \"off\"\n\
                 [presets.{other}.state.note]\nci = [\"outra frase\"]\n"
            ));
        }
        text.push_str(&format!(
            "[presets.{table}]\ntasks = \"none\"\nprimary_files = [\"spec.md\", \"tasks.md\"]\n\
             [presets.{table}.lint]\nduplicate-id = \"off\"\n\
             [presets.{table}.state.note]\nci = [\"aguardando CI\"]\n\
             [presets.{derived}]\nextends = \"{base}\"\nheader_files = [\"spec.md\"]\n\
             [presets.{derived}.lint]\nunknown-id = \"warning\"\n\
             [presets.{derived}.state.note]\nci = [\"esperando build\"]\n\
             [projects.d]\npreset = \"{derived}\"\n[projects.s]\npreset = \"{base}\"\n"
        ));
        text
    }

    /// What a configuration gives `derived` and `sdd`: the presets, the lint levels and the
    /// state vocabulary of a project of each.
    fn outcome(c: &Config, derived: &str) -> Vec<String> {
        use crate::lint::Levels;
        use crate::state::StateVocabulary;
        [(derived, "d"), (preset::SDD, "s")]
            .into_iter()
            .flat_map(|(name, project)| {
                let p = c.preset(name).unwrap();
                let levels = Levels::resolve(c, project, name, "spec-01").0;
                let vocab = StateVocabulary::resolve(c, project, p).0;
                [
                    format!("{p:?}"),
                    format!("{levels:?}"),
                    format!("{vocab:?}"),
                ]
            })
            .collect()
    }

    #[test]
    fn inheritance_does_not_depend_on_the_order_of_the_names() {
        // `aaa` and `mid` sort before `sdd`, `team` between both names, `zzz` after both.
        for derived in ["aaa", "mid", "team", "zzz"] {
            let expected = Config::parse(&inheritance("sdd", "sdd", derived, false)).unwrap();
            let d = expected.preset(derived).unwrap();
            assert_eq!(d.tasks, TasksGrammar::None, "{derived}");
            assert!(d.is_primary("tasks.md") && !d.is_primary("design.md"));
            assert_eq!(d.header_files, ["spec.md"]);
            let expected = outcome(&expected, derived);
            for (table, base, decoy) in [
                (LEGACY_NAME, LEGACY_NAME, false),
                (LEGACY_NAME, "sdd", false),
                ("sdd", LEGACY_NAME, false),
                ("sdd", "sdd", true),
                ("sdd", LEGACY_NAME, true),
            ] {
                let text = inheritance(table, base, derived, decoy);
                let c = Config::parse(&text).unwrap();
                assert_eq!(outcome(&c, derived), expected, "{text}");
            }
        }
    }

    #[test]
    fn a_chain_of_bases_is_built_in_order_and_a_cycle_is_an_error() {
        // `aaa` extends `mid`, which extends the `sdd` table, both named before it.
        let chain = |base: &str| {
            format!(
                "[presets.aaa]\nextends = \"mid\"\n[presets.mid]\nextends = \"{base}\"\n\
                 [presets.{base}]\ntasks = \"none\"\n"
            )
        };
        for base in ["sdd", LEGACY_NAME] {
            let c = Config::parse(&chain(base)).unwrap();
            for name in ["aaa", "mid", "sdd"] {
                assert_eq!(c.preset(name).unwrap().tasks, TasksGrammar::None, "{name}");
            }
            assert!(c.preset("aaa").unwrap().is_primary("spec.md"));
        }
        // A base defined later in the file is found, and a preset without `extends` builds on
        // the `generic` table, wherever it is.
        let c = Config::parse(
            "[presets.aaa]\nextends = \"zzz\"\n[presets.zzz]\nprimary_extensions = [\"txt\"]\n\
             [presets.docs]\n[presets.generic]\nheader_files = [\"README.md\"]\n",
        )
        .unwrap();
        assert!(c.preset("aaa").unwrap().is_primary("a.txt"));
        assert_eq!(c.preset("docs").unwrap().header_files, ["README.md"]);
        // A preset that extends its own built-in name builds on the built-in one.
        let c = Config::parse("[presets.sdd]\nextends = \"sdd\"\ntasks = \"none\"\n").unwrap();
        assert!(c.preset("sdd").unwrap().is_primary("design.md"));
        for (text, cycle) in [
            (
                "[presets.a]\nextends = \"b\"\n[presets.b]\nextends = \"a\"\n",
                "\"a\" -> \"b\" -> \"a\"",
            ),
            (
                &*format!(
                    "[presets.{LEGACY_NAME}]\nextends = \"team\"\n[presets.team]\nextends = \"sdd\"\n"
                ),
                "\"sdd\" -> \"team\" -> \"sdd\"",
            ),
            (
                "[presets.generic]\nextends = \"x\"\n[presets.x]\ntasks = \"none\"\n",
                "\"generic\" -> \"x\" -> \"generic\"",
            ),
        ] {
            let err = Config::parse(text).unwrap_err();
            assert!(
                matches!(err, ConfigError::Invalid { line, .. } if line > 0),
                "{err:?}"
            );
            assert!(err.to_string().contains(cycle), "{err}");
            assert!(!err.to_string().contains(LEGACY_NAME), "{err}");
        }
        // The two-name cycle points at the first explicit `extends` of the cycle.
        let err = Config::parse("[presets.a]\nextends = \"b\"\n[presets.b]\nextends = \"a\"\n")
            .unwrap_err();
        assert!(
            matches!(
                err,
                ConfigError::Invalid {
                    line: 2,
                    column: 11,
                    ..
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn a_custom_preset_that_extends_its_own_name_is_a_cycle() {
        let err = Config::parse("# mine\n[presets.mine]\nextends = \"mine\"\n").unwrap_err();
        let ConfigError::Invalid {
            line,
            column,
            message,
            ..
        } = &err
        else {
            panic!("{err:?}");
        };
        assert_eq!((*line, *column), (3, 11), "{err:?}");
        assert_eq!(message, "preset inheritance cycle: \"mine\" -> \"mine\"");
        // Also when another preset reaches it, and it is not reported as an unknown base.
        let err = Config::parse(
            "[presets.aaa]\nextends = \"mine\"\n[presets.mine]\nextends = \"mine\"\n",
        )
        .unwrap_err();
        assert!(
            matches!(&err, ConfigError::Invalid { line: 4, column: 11, message, .. }
                if message == "preset inheritance cycle: \"mine\" -> \"mine\""),
            "{err:?}"
        );
        // A table that overrides a built-in preset and extends its own name, under either name
        // of `sdd`, builds on the built-in original.
        for (table, base) in [
            ("sdd", "sdd"),
            ("sdd", LEGACY_NAME),
            (LEGACY_NAME, LEGACY_NAME),
            (LEGACY_NAME, "sdd"),
            ("generic", "generic"),
        ] {
            let text = format!("[presets.{table}]\nextends = \"{base}\"\nheader_files = []\n");
            let c = Config::parse(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
            let name = preset::canonical_name(table);
            let builtin = &builtin_presets()[name];
            let p = c.preset(name).unwrap();
            assert_eq!(p.primary_files, builtin.primary_files, "{text}");
            assert_eq!(p.tasks, builtin.tasks, "{text}");
            assert!(p.header_files.is_empty(), "{text}");
        }
    }

    #[test]
    fn saving_a_config_that_uses_the_old_name_writes_sdd() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            LEGACY.replace("preset = \"exban\"", "preset = \"exban\" # team"),
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        let settings = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: None,
            projects: vec![("p".into(), c.projects["p"].clone())],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        let saved = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("preset = \"sdd\" # team"), "{text}");
        // The preset tables are not the Preferences' to rewrite: they keep working as written.
        assert!(text.contains("[presets.exban.lint]"), "{text}");
        assert_eq!(saved.preset_for("p").name, "sdd");
        assert!(!saved.preset("sdd").unwrap().is_primary("design.md"));
        assert_eq!(saved.legacy_preset_names.len(), 2);
    }

    #[test]
    fn syntax_errors_carry_the_line() {
        let err = Config::parse("scan_paths = [\"a\"]\npoll_interval_ms = = 3\n").unwrap_err();
        assert!(matches!(err, ConfigError::Parse { line: 2, .. }), "{err:?}");
    }

    #[test]
    fn unknown_keys_and_wrong_types_are_rejected_with_line() {
        let err = Config::parse("scan_paths = []\nscan_path = []\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 2, .. }),
            "{err:?}"
        );
        let err = Config::parse("poll_interval_ms = \"fast\"\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 1, .. }),
            "{err:?}"
        );
    }

    #[test]
    fn semantic_errors_carry_the_line() {
        let err = Config::parse("\n[projects.a]\npreset = \"nope\"\n").unwrap_err();
        assert!(
            matches!(
                err,
                ConfigError::Invalid {
                    line: 3,
                    column: 10,
                    ..
                }
            ),
            "{err:?}"
        );
        let err = Config::parse("[presets.x]\nid_pattern = \"(\"\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 2, .. }),
            "{err:?}"
        );
        let err = Config::parse("[presets.x]\ntasks = \"tree\"\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 2, .. }),
            "{err:?}"
        );
        assert!(err.to_string().contains("line 2"), "{err}");
    }

    #[test]
    fn every_kind_of_bad_config_has_its_own_code() {
        // MSG-01: the UI says in plain words what is wrong, from the code.
        for (text, code) in [
            ("scan_paths = [\n", "config_parse"),
            (
                "poll_interval_ms = 1\npoll_interval_ms = 2\n",
                "config_parse",
            ),
            ("scan_path = []\n", "config_unknown_key"),
            ("[presets.x]\ncolour = \"red\"\n", "config_unknown_key"),
            ("poll_interval_ms = \"fast\"\n", "config_invalid"),
            ("theme = \"blue\"\n", "config_invalid"),
            ("[presets.a]\nextends = \"a\"\n", "config_preset_cycle"),
            ("[presets.a]\nextends = \"gone\"\n", "config_unknown_preset"),
            ("[projects.p]\npreset = \"gone\"\n", "config_unknown_preset"),
        ] {
            let err = Config::parse(text).unwrap_err();
            assert_eq!(err.code(), code, "{text}: {err:?}");
        }
    }

    #[test]
    fn a_config_that_is_not_readable_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        // Not a text file: a read failure, with no line to show.
        let path = tmp.path().join("config.toml");
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(Config::load(&path).unwrap_err().code(), "config_io");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::write(&path, "scan_paths = []\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
            // Root reads it anyway (a container), so there is nothing to check there.
            if fs::read(&path).is_err() {
                assert_eq!(Config::load(&path).unwrap_err().code(), "config_denied");
            }
        }
    }

    #[test]
    fn watch_modes_and_overrides() {
        let c = Config::parse(
            "[watch]\nmode = \"native\"\n[watch.paths]\n\"/mnt/c\" = \"poll\"\n\"/mnt/c/fast\" = \"auto\"\n",
        )
        .unwrap();
        assert_eq!(c.watch_mode_for(Path::new("/home/x")), WatchMode::Native);
        assert_eq!(c.watch_mode_for(Path::new("/mnt/c/repo")), WatchMode::Poll);
        assert_eq!(
            c.watch_mode_for(Path::new("/mnt/c/fast/repo")),
            WatchMode::Auto
        );
        assert_eq!(
            Config::parse("").unwrap().watch_mode_for(Path::new("/x")),
            WatchMode::Auto
        );
        let err = Config::parse("[watch]\nmode = \"sometimes\"\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 2, .. }),
            "{err:?}"
        );
    }

    #[test]
    fn saving_settings_keeps_comments_and_other_sections() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("quire").join("config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "# my config\nscan_paths = [\"/old\"]\n\n[projects.a]\npreset = \"sdd\" # team\n\n[projects.gone]\nalias = \"x\"\n\n[watch]\nmode = \"poll\"\n",
        )
        .unwrap();
        // An absolute path for the running OS: `/srv/specs` has no drive, so on Windows `load`
        // resolves it against the drive of the config file (same as in `missing_file_loads_defaults`).
        let other = tempfile::tempdir().unwrap();
        let abs = other.path().join("specs");
        let abs_text = abs.display().to_string();
        let settings = Settings {
            scan_paths: vec!["~/code".into(), abs_text.clone(), "/srv/specs".into()],
            poll_interval_ms: 2000,
            theme: Some(Theme::Light),
            language: Some("en".into()),
            projects: vec![
                (
                    "a".into(),
                    ProjectConfig {
                        preset: Some("generic".into()),
                        alias: Some("A".into()),
                        issue_url_base: None,
                        tasks_checkbox: false,
                    },
                ),
                ("gone".into(), ProjectConfig::default()),
                (
                    "new".into(),
                    ProjectConfig {
                        preset: None,
                        alias: None,
                        issue_url_base: Some("https://t.example/".into()),
                        tasks_checkbox: false,
                    },
                ),
            ],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# my config"), "{text}");
        assert!(text.contains("preset = \"generic\" # team"), "{text}");
        assert!(text.contains("mode = \"poll\""), "{text}");
        assert!(!text.contains("[projects.gone]"), "{text}");
        assert_eq!(c.poll_interval_ms, 2000);
        assert_eq!(c.theme, Some(Theme::Light));
        assert_eq!(c.language.as_deref(), Some("en"));
        assert!(text.contains("language = \"en\""), "{text}");
        assert_eq!(c.preset_for("a").name, "generic");
        assert_eq!(c.alias_for("a"), Some("A"));
        assert_eq!(
            c.projects["new"].issue_url_base.as_deref(),
            Some("https://t.example/")
        );
        assert_eq!(c.watch_mode, WatchMode::Poll);
        // Saving writes the paths exactly as chosen, on every OS; only `load` resolves them.
        let raw = Config::parse(&text).unwrap();
        assert_eq!(raw.scan_paths[1], PathBuf::from(&abs_text));
        assert_eq!(raw.scan_paths[2], PathBuf::from("/srv/specs"));
        assert_eq!(c.scan_paths[1], abs);
    }

    #[test]
    fn language_is_kept_as_written_and_removed_with_the_comments_intact() {
        // DEB-10: an unknown value does not invalidate the file; choosing "system" removes it.
        let c = Config::parse("language = \"fr\"\n").unwrap();
        assert_eq!(c.language.as_deref(), Some("fr"));
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "# top\nlanguage = \"pt-BR\" # mine\nscan_paths = [] # paths\n",
        )
        .unwrap();
        let mut settings = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: Some("en".into()),
            projects: vec![],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("language = \"en\" # mine"), "{text}");
        assert_eq!(c.language.as_deref(), Some("en"));
        settings.language = None;
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("language"), "{text}");
        assert!(text.starts_with("# top\n"), "{text}");
        assert!(text.contains("# paths"), "{text}");
        assert_eq!(c.language, None);
        // Last key of the table: the comment stays at the end of the file.
        fs::write(
            &path,
            "scan_paths = []\n# about the language\nlanguage = \"en\"\n",
        )
        .unwrap();
        save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("language ="), "{text}");
        assert!(text.contains("# about the language"), "{text}");
        assert!(Config::parse(&text).is_ok(), "{text}");
    }

    #[test]
    fn tasks_checkbox_is_saved_and_a_project_with_only_it_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "[projects.a]\ntasks_checkbox = true # opt-in\n").unwrap();
        let c = Config::load(&path).unwrap();
        assert!(c.projects["a"].tasks_checkbox);
        let mut settings = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: None,
            projects: vec![("a".into(), c.projects["a"].clone())],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("tasks_checkbox = true # opt-in"), "{text}");
        settings.projects[0].1.tasks_checkbox = false;
        let c = save_settings(&path, &settings).unwrap();
        assert!(!c.projects.contains_key("a"));
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("tasks_checkbox =")
        );
    }

    #[test]
    fn remember_seen_is_on_by_default_and_written_only_when_off() {
        assert!(Config::default().remember_seen);
        assert!(Config::parse("").unwrap().remember_seen);
        assert!(
            !Config::parse("remember_seen = false\n")
                .unwrap()
                .remember_seen
        );
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "# about seen\nremember_seen = false\n[projects.a]\nalias = \"A\"\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        let mut settings = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: None,
            projects: vec![("a".into(), c.projects["a"].clone())],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(c.remember_seen);
        assert!(!text.contains("remember_seen"), "{text}");
        assert!(text.contains("# about seen"), "{text}");
        settings.remember_seen = false;
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!c.remember_seen);
        assert!(text.contains("remember_seen = false"), "{text}");
        assert!(Config::parse("remember_seen = \"no\"\n").is_err());
    }

    #[test]
    fn res_02_on_open_and_recents_default_and_are_written_only_when_changed() {
        let c = Config::parse("").unwrap();
        assert_eq!((c.on_open, c.recents), (OnOpen::Home, 8));
        let c = Config::parse("on_open = \"last-spec\"\nrecents = 12\n").unwrap();
        assert_eq!((c.on_open, c.recents), (OnOpen::LastSpec, 12));
        assert_eq!(
            Config::parse("on_open = \"empty\"\n").unwrap().on_open,
            OnOpen::Empty
        );
        for bad in [
            "on_open = \"queue\"\n",
            "recents = 0\n",
            "recents = 21\n",
            "recents = -1\n",
        ] {
            assert!(
                matches!(
                    Config::parse(bad),
                    Err(ConfigError::Invalid { line: 1, .. })
                ),
                "{bad}"
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "# open\non_open = \"empty\"\nrecents = 4\n").unwrap();
        let mut settings = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: None,
            projects: vec![],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!((c.on_open, c.recents), (OnOpen::Home, 8));
        assert!(
            !text.contains("on_open") && !text.contains("recents"),
            "{text}"
        );
        settings.on_open = OnOpen::LastSpec;
        settings.recents = 10;
        let c = save_settings(&path, &settings).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!((c.on_open, c.recents), (OnOpen::LastSpec, 10));
        assert!(text.contains("on_open = \"last-spec\""), "{text}");
        assert!(text.contains("recents = 10"), "{text}");
    }

    #[test]
    fn invalid_settings_are_rejected_before_writing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "scan_paths = []\n").unwrap();
        let bad = Settings {
            scan_paths: vec![],
            poll_interval_ms: 3000,
            theme: None,
            language: None,
            projects: vec![(
                "a".into(),
                ProjectConfig {
                    preset: Some("nope".into()),
                    alias: None,
                    issue_url_base: None,
                    tasks_checkbox: false,
                },
            )],
            remember_seen: true,
            on_open: OnOpen::Home,
            recents: DEFAULT_RECENTS,
        };
        assert!(save_settings(&path, &bad).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "scan_paths = []\n");
        let err = Config::parse("theme = \"blue\"\n").unwrap_err();
        assert!(
            matches!(err, ConfigError::Invalid { line: 1, .. }),
            "{err:?}"
        );
    }

    #[test]
    fn missing_file_loads_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            Config::load(&tmp.path().join("none.toml")).unwrap(),
            Config::default()
        );
        // An absolute path for the running OS (`/abs` has no drive, so it is not absolute on
        // Windows). TOML literal strings keep Windows backslashes as they are.
        let other = tempfile::tempdir().unwrap();
        let abs = other.path().join("abs");
        assert!(abs.is_absolute());
        let rel = tmp.path().join("rel.toml");
        fs::write(
            &rel,
            format!(
                "scan_paths = ['workspace/projects', '{}', '/rooted']\n",
                abs.display()
            ),
        )
        .unwrap();
        let c = Config::load(&rel).unwrap();
        // `/rooted` is absolute on Unix; on Windows it is relative to a drive and takes the
        // drive of the config file.
        // Joining a rooted path on purpose: that is what `load` does on Windows.
        #[allow(clippy::join_absolute_paths)]
        let rooted = if cfg!(windows) {
            tmp.path().join("/rooted")
        } else {
            PathBuf::from("/rooted")
        };
        assert_eq!(
            c.scan_paths,
            [tmp.path().join("workspace/projects"), abs, rooted]
        );
        let bad = tmp.path().join("bad.toml");
        fs::write(&bad, "x = 1\n").unwrap();
        assert!(Config::load(&bad).is_err());
    }
}
