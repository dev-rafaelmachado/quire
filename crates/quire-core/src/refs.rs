//! References between spec files (REF-01..REF-03, REF-11; TD-25, TD-26, TD-39).
//!
//! The grammar comes from the preset ([`ReferenceGrammar`]). [`extract`] reads one file and
//! returns its occurrences: definitions and uses of requirement ids, prose tokens, project
//! decisions (`AD-xxx`), `path:line` citations and relative links, with fenced and inline code
//! skipped (inline code still counts for `path:line`, which usually sits in backticks). Nothing
//! here resolves a reference to a destination across specs: occurrences are stored as found and
//! resolved at query time with the `resolve_*` and `classify_token` helpers, so they never go
//! stale when a file or a copy changes.
//!
//! **Structured** uses are strict: `**Requirement**`, the first column of `validation.md` and a
//! lesson `source`. In prose, an id-like token is recorded once as a [`RefKind::Token`] and
//! becomes a requirement use only if its spec defines it, an issue key only if a spec has it,
//! and plain text otherwise (TD-39): prose never produces a broken reference.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::parse::Fence;
use crate::preset::Preset;

/// What an occurrence refers to. The discriminants are stored in the index (TD-27).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RefKind {
    /// A requirement id: a definition in `spec.md` or a structured use.
    Requirement = 0,
    /// An id-like token in prose, classified at query time (TD-39).
    Token = 1,
    /// A project decision of `.specs/STATE.md`.
    Decision = 2,
    /// `path:line`, relative to the repository root of the instance (A5).
    FileLine = 3,
    /// A relative markdown link, `target` or `target#anchor`.
    Link = 4,
}

impl RefKind {
    pub fn from_i64(n: i64) -> Option<Self> {
        Some(match n {
            0 => Self::Requirement,
            1 => Self::Token,
            2 => Self::Decision,
            3 => Self::FileLine,
            4 => Self::Link,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    Definition = 0,
    Use = 1,
}

/// One reference found in a file. `line` is 1-based; `col` is the byte offset in the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub kind: RefKind,
    pub key: String,
    pub role: Role,
    pub line: usize,
    pub col: usize,
}

/// The reference grammar of a preset (REF-01).
#[derive(Debug, Clone, Copy)]
pub struct ReferenceGrammar<'a> {
    pub requirement: Option<&'a Regex>,
    pub token: Option<&'a Regex>,
    pub decision: Option<&'a Regex>,
    pub file_line: bool,
}

impl Preset {
    /// The grammar this preset reads. Prose tokens are on only when the preset knows
    /// requirement ids or issue keys; `generic` reads only `path:line` and links.
    pub fn references(&self) -> ReferenceGrammar<'_> {
        let ids = self.id_pattern.is_some() || self.issue_key_pattern.is_some();
        ReferenceGrammar {
            requirement: self.id_pattern.as_ref(),
            token: self.token_pattern.as_ref().filter(|_| ids),
            decision: self.decision_pattern.as_ref(),
            file_line: self.file_line,
        }
    }
}

/// Which special file is being read: definitions depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRole {
    /// `spec.md`: requirement definitions in `<!-- ID -->` comments.
    Spec,
    /// `tasks.md`: `**Requirement**` lines are structured uses.
    Tasks,
    /// `validation.md`: the first column of table rows is a structured use.
    Validation,
    /// `.specs/STATE.md`: decision definitions (REF-11).
    State,
    Other,
}

impl FileRole {
    /// The role of a spec file by name (the `sdd` names; other presets read them the same way).
    pub fn of(name: &str) -> Self {
        match name {
            "spec.md" => Self::Spec,
            "tasks.md" => Self::Tasks,
            "validation.md" => Self::Validation,
            "STATE.md" => Self::State,
            _ => Self::Other,
        }
    }
}

/// True when `re` matches the whole of `s`.
fn full_match(re: &Regex, s: &str) -> bool {
    re.find(s)
        .is_some_and(|m| m.start() == 0 && m.end() == s.len())
}

/// Replaces the bytes of `ranges` with spaces, so offsets keep pointing into the original line.
fn mask(line: &str, ranges: &[(usize, usize)]) -> String {
    let mut bytes = line.as_bytes().to_vec();
    for &(a, b) in ranges {
        for byte in &mut bytes[a..b] {
            *byte = b' ';
        }
    }
    // Masking whole UTF-8 sequences (ranges start and end on char boundaries) keeps it valid.
    String::from_utf8(bytes).unwrap_or_default()
}

/// Byte ranges of HTML comments (`<!-- -->`, with `open` carrying a comment across lines) and of
/// inline code spans in `line`.
/// Byte ranges `(start, end)` in a line.
pub(crate) type Spans = Vec<(usize, usize)>;

pub(crate) fn comments_and_code(line: &str, open: &mut bool) -> (Spans, Spans) {
    let mut comments = Vec::new();
    let mut code = Vec::new();
    let mut i = 0;
    if *open {
        match line.find("-->") {
            Some(end) => {
                comments.push((0, end + 3));
                i = end + 3;
                *open = false;
            }
            None => return (vec![(0, line.len())], code),
        }
    }
    let bytes = line.as_bytes();
    while i < line.len() {
        if line[i..].starts_with("<!--") {
            match line[i + 4..].find("-->") {
                Some(e) => {
                    comments.push((i, i + 4 + e + 3));
                    i += 4 + e + 3;
                }
                None => {
                    comments.push((i, line.len()));
                    *open = true;
                    break;
                }
            }
        } else if bytes[i] == b'`' {
            let run = line[i..].bytes().take_while(|b| *b == b'`').count();
            let fence = &line[i..i + run];
            match line[i + run..].find(fence) {
                Some(e) => {
                    code.push((i, i + run + e + run));
                    i += run + e + run;
                }
                None => i += run,
            }
        } else {
            i += line[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    (comments, code)
}

/// Strips leading emphasis markers and spaces (`**`, `__`, `*`, `_`).
fn lead(s: &str) -> &str {
    s.trim_start_matches(|c: char| c == '*' || c == '_' || c.is_whitespace())
}

/// Where a decision definition may start in a line of `STATE.md` (REF-11): after the `#` of a
/// heading, after a list marker, or in the first cell of a table row. Returns the byte offset
/// of the text that must start with the decision, or `None` for other lines.
fn definition_start(line: &str) -> Option<usize> {
    let t = line.trim_start();
    let after = |rest: &str| line.len() - lead(rest).len();
    if t.starts_with('#') {
        let rest = t.trim_start_matches('#');
        return rest.starts_with(' ').then(|| after(rest));
    }
    if let Some(rest) = t.strip_prefix('|') {
        return Some(after(rest));
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(marker) {
            return Some(after(rest));
        }
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        let rest = &t[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(after(rest));
        }
    }
    None
}

/// Compiled once per process: building these regexes per file made the lint of a whole
/// workspace slow in debug builds.
fn link_regex() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"\]\(\s*(?:<([^>\n]+)>|([^)\s]+))(?:\s+"[^"]*")?\s*\)"#).ok())
        .as_ref()
}

/// `path:line` and the URLs to skip while looking for it.
struct PathGrammar {
    path: Regex,
    url: Regex,
}

fn file_line_regex() -> Option<&'static PathGrammar> {
    static RE: OnceLock<Option<PathGrammar>> = OnceLock::new();
    RE.get_or_init(|| {
        Some(PathGrammar {
            // The extension starts with a letter: `4.5:1` (a contrast ratio) is not a path.
            path: Regex::new(r"([\w.\-/\\]+\.[A-Za-z][A-Za-z0-9]*):(\d+)").ok()?,
            url: Regex::new(r"[A-Za-z][A-Za-z0-9+.\-]*://\S+").ok()?,
        })
    })
    .as_ref()
}

/// `path:line` citations in `text` (byte offset, normalized key). URLs are skipped.
fn file_lines(g: &PathGrammar, text: &str) -> Vec<(usize, String)> {
    let urls: Vec<(usize, usize)> = g
        .url
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect();
    let text = &mask(text, &urls);
    let re = &g.path;
    re.captures_iter(text)
        .filter_map(|c| {
            let all = c.get(0)?;
            let path = c.get(1)?.as_str();
            let before = &text[..all.start()];
            if path.contains("//") || before.ends_with(':') || before.ends_with('/') {
                return None;
            }
            Some((
                all.start(),
                format!("{}:{}", path.replace('\\', "/"), &c[2]),
            ))
        })
        .collect()
}

/// Every reference in one markdown file (REF-02).
pub fn extract(text: &str, role: FileRole, grammar: &ReferenceGrammar<'_>) -> Vec<Occurrence> {
    let mut out = Vec::new();
    let links = link_regex();
    let paths = if grammar.file_line {
        file_line_regex()
    } else {
        None
    };
    let mut fence = Fence::default();
    let mut in_comment = false;
    for (i, line) in text.lines().enumerate() {
        let ln = i + 1;
        if !in_comment && fence.step(line) {
            continue;
        }
        let (comments, code) = comments_and_code(line, &mut in_comment);
        // Requirement definitions: `<!-- ID -->` comments in spec.md (A2).
        if let (FileRole::Spec, Some(req), Some(token)) = (
            role,
            grammar.requirement,
            grammar.token.or(grammar.requirement),
        ) {
            for &(a, b) in &comments {
                for m in token.find_iter(&line[a..b]) {
                    if full_match(req, m.as_str()) {
                        out.push(Occurrence {
                            kind: RefKind::Requirement,
                            key: m.as_str().to_owned(),
                            role: Role::Definition,
                            line: ln,
                            col: a + m.start(),
                        });
                    }
                }
            }
        }
        let mut hidden = comments.clone();
        hidden.extend(code.iter().copied());
        let prose = mask(line, &hidden);
        // `path:line` in prose and in inline code.
        if let Some(re) = paths {
            let code_text = mask(line, &comments);
            for (col, key) in file_lines(re, &code_text) {
                out.push(Occurrence {
                    kind: RefKind::FileLine,
                    key,
                    role: Role::Use,
                    line: ln,
                    col,
                });
            }
        }
        if let Some(re) = links {
            for c in re.captures_iter(&prose) {
                let Some(m) = c.get(1).or_else(|| c.get(2)) else {
                    continue;
                };
                let target = m.as_str();
                if target.contains("://") || target.starts_with("mailto:") {
                    continue;
                }
                out.push(Occurrence {
                    kind: RefKind::Link,
                    key: target.to_owned(),
                    role: Role::Use,
                    line: ln,
                    col: m.start(),
                });
            }
        }
        // Structured parts of the line: the `**Requirement**` field, the first table column of
        // validation.md.
        let trimmed = line.trim_start();
        let structured_end = match role {
            FileRole::Tasks if trimmed.starts_with("**Requirement") => line.len(),
            FileRole::Validation if trimmed.starts_with('|') => {
                let start = line.len() - trimmed.len() + 1;
                line[start..].find('|').map_or(line.len(), |e| start + e)
            }
            _ => 0,
        };
        let def_at = (role == FileRole::State)
            .then(|| definition_start(line))
            .flatten();
        let Some(token) = grammar.token.or(grammar.requirement).or(grammar.decision) else {
            continue;
        };
        for m in token.find_iter(&prose) {
            let key = m.as_str();
            if grammar.decision.is_some_and(|d| full_match(d, key)) {
                let role = if def_at == Some(m.start()) {
                    Role::Definition
                } else {
                    Role::Use
                };
                out.push(Occurrence {
                    kind: RefKind::Decision,
                    key: key.to_owned(),
                    role,
                    line: ln,
                    col: m.start(),
                });
            } else if m.start() < structured_end
                && grammar.requirement.is_some_and(|r| full_match(r, key))
            {
                out.push(Occurrence {
                    kind: RefKind::Requirement,
                    key: key.to_owned(),
                    role: Role::Use,
                    line: ln,
                    col: m.start(),
                });
            } else if grammar.token.is_some() {
                out.push(Occurrence {
                    kind: RefKind::Token,
                    key: key.to_owned(),
                    role: Role::Use,
                    line: ln,
                    col: m.start(),
                });
            }
        }
    }
    out
}

/// References in `lessons.jsonl`: a `source` that is a requirement id (structured use) or a
/// `path:line` (REF-02). Line numbers are the JSONL lines.
pub fn extract_lessons(jsonl: &str, grammar: &ReferenceGrammar<'_>) -> Vec<Occurrence> {
    let paths = if grammar.file_line {
        file_line_regex()
    } else {
        None
    };
    let mut out = Vec::new();
    for (i, line) in jsonl.lines().enumerate() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(source) = value.get("source").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let source = source.trim();
        if grammar.requirement.is_some_and(|r| full_match(r, source)) {
            out.push(Occurrence {
                kind: RefKind::Requirement,
                key: source.to_owned(),
                role: Role::Use,
                line: i + 1,
                col: 0,
            });
        } else if let Some(re) = paths {
            // Only a source that is a citation by itself, not one mentioned in a sentence.
            if let Some((_, key)) = file_lines(re, source)
                .into_iter()
                .find(|(col, _)| *col == 0)
            {
                out.push(Occurrence {
                    kind: RefKind::FileLine,
                    key,
                    role: Role::Use,
                    line: i + 1,
                    col: 0,
                });
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------- resolution

/// Why a reference does not resolve (REF-08). [`Broken::code`] is translated by the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Broken {
    /// A requirement id or decision without a definition.
    MissingDefinition,
    /// The file of a `path:line` or a link does not exist.
    MissingFile,
    /// The target exists inside the repository and is a folder or a special file, where a file is
    /// needed (MSG-03).
    NotAFile,
    /// The line is past the end of the file (which has `lines` lines).
    LineOutOfRange { lines: usize },
    /// Absolute, or `..` leaving the repository root (A5).
    OutsideRepo,
    /// A decision, in a repository without `.specs/STATE.md`.
    NoStateFile,
    /// A link to a heading that the target file does not have.
    MissingAnchor,
}

impl Broken {
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingDefinition => "missing_definition",
            Self::MissingFile => "missing_file",
            Self::NotAFile => "not_a_file",
            Self::LineOutOfRange { .. } => "line_out_of_range",
            Self::OutsideRepo => "outside_repo",
            Self::NoStateFile => "no_state_file",
            Self::MissingAnchor => "missing_anchor",
        }
    }
}

/// Lines where each key is defined, in order; the first one wins (REF-11, A2).
pub fn definitions(occurrences: &[Occurrence], kind: RefKind) -> BTreeMap<String, Vec<usize>> {
    let mut out: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for o in occurrences
        .iter()
        .filter(|o| o.kind == kind && o.role == Role::Definition)
    {
        out.entry(o.key.clone()).or_default().push(o.line);
    }
    out
}

/// A requirement id inside its own spec (REF-03): the definition lines, first one first.
pub fn resolve_requirement<'a>(
    defs: &'a BTreeMap<String, Vec<usize>>,
    key: &str,
) -> Result<&'a [usize], Broken> {
    defs.get(key)
        .map(Vec::as_slice)
        .ok_or(Broken::MissingDefinition)
}

/// A decision in the repository of the instance: `state` is `None` without a `STATE.md`.
pub fn resolve_decision<'a>(
    state: Option<&'a BTreeMap<String, Vec<usize>>>,
    key: &str,
) -> Result<&'a [usize], Broken> {
    state
        .ok_or(Broken::NoStateFile)?
        .get(key)
        .map(Vec::as_slice)
        .ok_or(Broken::MissingDefinition)
}

/// What an id-like prose token is, given its spec and the known issue keys (TD-39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TokenClass {
    Requirement,
    IssueKey,
    /// Plain text: no link, no broken style, no lint.
    Text,
}

pub fn classify_token(
    token: &str,
    defined_in_spec: impl Fn(&str) -> bool,
    is_issue_key: impl Fn(&str) -> bool,
) -> TokenClass {
    if defined_in_spec(token) {
        TokenClass::Requirement
    } else if is_issue_key(token) {
        TokenClass::IssueKey
    } else {
        TokenClass::Text
    }
}

/// Issue key destinations with the citing project first, keeping the rest in order (REF-03).
/// The caller shows every destination and never picks one.
pub fn same_project_first<T>(mut targets: Vec<T>, project: impl Fn(&T) -> bool) -> Vec<T> {
    targets.sort_by_key(|t| !project(t));
    targets
}

/// `rel`, normalized under `root`, refusing absolute paths and `..` that leaves the root.
fn under_root(root: &Path, rel: &str) -> Result<PathBuf, Broken> {
    let rel = rel.replace('\\', "/");
    let looks_absolute = rel.starts_with('/') || rel.as_bytes().get(1) == Some(&b':');
    if looks_absolute || Path::new(&rel).is_absolute() {
        return Err(Broken::OutsideRepo);
    }
    let mut parts: Vec<String> = Vec::new();
    for c in Path::new(&rel).components() {
        match c {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.pop().is_none() {
                    return Err(Broken::OutsideRepo);
                }
            }
            Component::RootDir | Component::Prefix(_) => return Err(Broken::OutsideRepo),
        }
    }
    let mut out = root.to_path_buf();
    out.extend(parts);
    Ok(out)
}

/// Rejects a path that leaves `root` through a symbolic link or a junction (C4a, SCP-05).
fn inside(root: &Path, path: &Path) -> Result<(), Broken> {
    match crate::scope::check(root, path) {
        crate::scope::Scope::Inside(_) => Ok(()),
        crate::scope::Scope::Outside => Err(Broken::OutsideRepo),
        crate::scope::Scope::Broken | crate::scope::Scope::Missing => Err(Broken::MissingFile),
    }
}

/// Refuses a target that is not a regular file. What exists is checked against the repository
/// first, so nothing outside it is described, not even as "it is a folder".
fn regular(root: &Path, file: &Path) -> Result<(), Broken> {
    if !file.exists() {
        return Err(Broken::MissingFile);
    }
    inside(root, file)?;
    if file.is_file() {
        Ok(())
    } else {
        Err(Broken::NotAFile)
    }
}

/// An existing file under the repository root, never outside it (REF-09): what may be opened in
/// the default application.
pub fn resolve_repo_file(repo_root: &Path, rel: &str) -> Result<PathBuf, Broken> {
    let file = under_root(repo_root, rel)?;
    regular(repo_root, &file)?;
    Ok(file)
}

/// A `path:line` key resolved from the repository root (A5, REF-09): the file and the line.
pub fn resolve_file_line(repo_root: &Path, key: &str) -> Result<(PathBuf, usize), Broken> {
    let (path, line) = key.rsplit_once(':').ok_or(Broken::MissingFile)?;
    let line: usize = line
        .parse()
        .map_err(|_| Broken::LineOutOfRange { lines: 0 })?;
    let file = under_root(repo_root, path)?;
    regular(repo_root, &file)?;
    let lines = crate::scope::read(repo_root, &file)
        .map(|b| String::from_utf8_lossy(&b).lines().count())
        .map_err(|e| match e {
            crate::scope::ScopeError::Outside => Broken::OutsideRepo,
            crate::scope::ScopeError::NotAFile => Broken::NotAFile,
            _ => Broken::MissingFile,
        })?;
    if line == 0 || line > lines {
        return Err(Broken::LineOutOfRange { lines });
    }
    Ok((file, line))
}

/// A `path:line` from the repository root (A5) or, when no such file exists there, from the
/// spec folder: lessons cite `spec.md:233` (docs/spec-format.md). Never outside the root.
pub fn resolve_file_line_in(
    repo_root: &Path,
    spec_dir: &Path,
    key: &str,
) -> Result<(PathBuf, usize), Broken> {
    match resolve_file_line(repo_root, key) {
        Err(found @ (Broken::MissingFile | Broken::NotAFile)) => {
            let rel = spec_dir
                .strip_prefix(repo_root)
                .map_err(|_| found.clone())?;
            let local = format!("{}/{key}", rel.to_string_lossy().replace('\\', "/"));
            match resolve_file_line(repo_root, &local) {
                Err(Broken::MissingFile | Broken::OutsideRepo) => Err(found),
                other => other,
            }
        }
        other => other,
    }
}

/// A relative link from `from_file`, kept inside `repo_root`: the target file and anchor.
pub fn resolve_link(
    repo_root: &Path,
    from_file: &Path,
    target: &str,
) -> Result<(PathBuf, Option<String>), Broken> {
    let (path, anchor) = match target.split_once('#') {
        Some((p, a)) => (p, Some(a.to_owned())),
        None => (target, None),
    };
    let path = path.replace("%20", " ");
    let file = if path.is_empty() {
        from_file.to_path_buf()
    } else {
        let dir = from_file.parent().ok_or(Broken::MissingFile)?;
        let rel = dir
            .strip_prefix(repo_root)
            .map_err(|_| Broken::OutsideRepo)?;
        let joined = format!("{}/{}", rel.to_string_lossy().replace('\\', "/"), path);
        under_root(repo_root, joined.trim_start_matches('/'))?
    };
    if !file.exists() {
        return Err(Broken::MissingFile);
    }
    inside(repo_root, &file)?;
    if let Some(a) = anchor.as_deref().filter(|a| !a.is_empty()) {
        let is_md = file
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if is_md {
            regular(repo_root, &file)?;
            let text = crate::scope::read_to_string(repo_root, &file).ok_or(Broken::MissingFile)?;
            if !heading_anchors(&text).iter().any(|h| *h == slug(a)) {
                return Err(Broken::MissingAnchor);
            }
        }
    }
    Ok((file, anchor))
}

/// Folds the Latin letters with diacritics used by pt-BR and en (and most of Latin-1 and
/// Latin Extended-A) to ASCII; other characters pass through.
fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' | 'ş' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ğ' | 'ĝ' | 'ġ' | 'ģ' => 'g',
        'ł' | 'ĺ' | 'ľ' | 'ļ' => 'l',
        'ř' | 'ŕ' => 'r',
        'ť' | 'ţ' => 't',
        'ď' | 'đ' => 'd',
        _ => c,
    }
}

/// The heading slug of the Ler mode (`slug` in `lib/markdown/pipeline.ts`), without its `h-`
/// prefix: lowercase ASCII words joined by `-`, or `secao` when nothing is left. GitHub-style
/// anchors (`#seção-1`) give the same slug, so links written for GitHub keep resolving.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in text.chars().flat_map(char::to_lowercase).map(fold) {
        if c.is_ascii_alphanumeric() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else {
            dash = true;
        }
    }
    if out.is_empty() {
        "secao".to_owned()
    } else {
        out
    }
}

/// Slugs of the ATX headings of `md`, outside code, with `-1`, `-2` for repeats.
pub fn heading_anchors(md: &str) -> Vec<String> {
    let mut fence = Fence::default();
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for line in md.lines() {
        if fence.step(line) {
            continue;
        }
        let t = line.trim_start();
        let hashes = t.bytes().take_while(|b| *b == b'#').count();
        if !(1..=6).contains(&hashes) || !t[hashes..].starts_with(' ') {
            continue;
        }
        let base = slug(t[hashes..].trim().trim_end_matches('#'));
        let n = used.entry(base.clone()).or_insert(0);
        out.push(if *n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        });
        *n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sdd() -> Preset {
        Preset::sdd()
    }

    fn keys(o: &[Occurrence], kind: RefKind, role: Role) -> Vec<(String, usize)> {
        o.iter()
            .filter(|x| x.kind == kind && x.role == role)
            .map(|x| (x.key.clone(), x.line))
            .collect()
    }

    #[test]
    fn requirement_ids_by_place() {
        let p = sdd();
        let g = p.references();
        let spec = "# X\n\n1. QUANDO a ENTÃO b. <!-- TOK-01 -->\nO TOK-01 e o TD-12 em texto.\n";
        let o = extract(spec, FileRole::Spec, &g);
        assert_eq!(
            keys(&o, RefKind::Requirement, Role::Definition),
            [("TOK-01".into(), 3)]
        );
        // Prose: tokens, never requirement uses (TD-39).
        assert_eq!(
            keys(&o, RefKind::Token, Role::Use),
            [("TOK-01".into(), 4), ("TD-12".into(), 4)]
        );
        assert!(keys(&o, RefKind::Requirement, Role::Use).is_empty());

        let tasks = "### T1: x\n\n**Requirement**: TOK-01, TOK-02\n**What**: cita TOK-03\n";
        let o = extract(tasks, FileRole::Tasks, &g);
        assert_eq!(
            keys(&o, RefKind::Requirement, Role::Use),
            [("TOK-01".into(), 3), ("TOK-02".into(), 3)]
        );
        assert_eq!(keys(&o, RefKind::Token, Role::Use), [("TOK-03".into(), 4)]);

        let validation = "| ID | Resultado | Evidência | Status |\n|---|---|---|---|\n| TOK-01 | ok, ver TOK-02 | `src/a.rs:3` | PASS |\n";
        let o = extract(validation, FileRole::Validation, &g);
        assert_eq!(
            keys(&o, RefKind::Requirement, Role::Use),
            [("TOK-01".into(), 3)]
        );
        assert_eq!(keys(&o, RefKind::Token, Role::Use), [("TOK-02".into(), 3)]);
        assert_eq!(
            keys(&o, RefKind::FileLine, Role::Use),
            [("src/a.rs:3".into(), 3)]
        );
    }

    #[test]
    fn nothing_inside_code_except_paths() {
        let g_owner = sdd();
        let g = g_owner.references();
        let md = "```\nTOK-01 AD-001 [x](a.md) src/b.rs:9\n```\nInline `TOK-02 AD-002` and `src/c.rs:4`.\n~~~\nTOK-03\n~~~\n";
        let o = extract(md, FileRole::Other, &g);
        assert_eq!(o.len(), 1, "{o:?}");
        assert_eq!(
            (o[0].kind, o[0].key.as_str(), o[0].line),
            (RefKind::FileLine, "src/c.rs:4", 4)
        );
    }

    #[test]
    fn paths_are_normalized_and_urls_skipped() {
        let p = sdd();
        let g = p.references();
        let o = extract(
            "Ver src/main.ts:12, src\\main.ts:12 e https://example.com:443/x.md:1.\n",
            FileRole::Other,
            &g,
        );
        assert_eq!(
            keys(&o, RefKind::FileLine, Role::Use),
            [("src/main.ts:12".into(), 1), ("src/main.ts:12".into(), 1)]
        );
        // Numbers are not paths: a contrast ratio, a version, a time.
        let o = extract(
            "Contraste 4.5:1, versão 1.2:3 e 10:30.\n",
            FileRole::Other,
            &g,
        );
        assert!(keys(&o, RefKind::FileLine, Role::Use).is_empty(), "{o:?}");
    }

    #[test]
    fn bare_spec_files_resolve_from_the_spec_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("a.rs"), "1\n").unwrap();
        let spec = root.join(".specs").join("features").join("x-1-a");
        std::fs::create_dir_all(&spec).unwrap();
        std::fs::write(spec.join("spec.md"), "1\n2\n").unwrap();
        let (file, line) = resolve_file_line_in(root, &spec, "spec.md:2").unwrap();
        assert_eq!(line, 2);
        assert_eq!(
            file.parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap(),
            "x-1-a"
        );
        assert_eq!(
            resolve_file_line_in(root, &spec, "spec.md:9"),
            Err(Broken::LineOutOfRange { lines: 2 })
        );
        assert_eq!(
            resolve_file_line_in(root, &spec, "src/a.rs:1").map(|r| r.1),
            Ok(1)
        );
        assert_eq!(
            resolve_file_line_in(root, &spec, "missing.md:1"),
            Err(Broken::MissingFile)
        );
        assert_eq!(
            resolve_file_line_in(root, &spec, "../../../../x.rs:1"),
            Err(Broken::OutsideRepo)
        );
    }

    #[test]
    fn links_are_relative_only() {
        let p = sdd();
        let g = p.references();
        let o = extract(
            "[a](design.md#arquitetura) [b](https://x.example/a.md) [c](<notas com espaço.md>) [d](mailto:a@b) ![img](fig.png \"t\")\n",
            FileRole::Other,
            &g,
        );
        assert_eq!(
            keys(&o, RefKind::Link, Role::Use),
            [
                ("design.md#arquitetura".into(), 1),
                ("notas com espaço.md".into(), 1),
                ("fig.png".into(), 1)
            ]
        );
    }

    #[test]
    fn decisions_in_the_state_file() {
        let p = sdd();
        let g = p.references();
        let state = "# Estado\n\n## AD-001: título\n\n- **AD-002:** lista\n- usa a AD-002\n1. AD-005: lista numerada\n\n| ID | Decisão |\n| --- | --- |\n| AD-003 | tabela |\n| Revisão | ajusta a AD-002 |\n\n## Notas sobre AD-001\n\nConforme AD-004.\n";
        let o = extract(state, FileRole::State, &g);
        assert_eq!(
            keys(&o, RefKind::Decision, Role::Definition),
            [
                ("AD-001".into(), 3),
                ("AD-002".into(), 5),
                ("AD-005".into(), 7),
                ("AD-003".into(), 11)
            ]
        );
        assert_eq!(
            keys(&o, RefKind::Decision, Role::Use),
            [
                ("AD-002".into(), 6),
                ("AD-002".into(), 12),
                ("AD-001".into(), 14),
                ("AD-004".into(), 16)
            ]
        );
        // Outside STATE.md a decision is always a use.
        let o = extract("## AD-001: título\n", FileRole::Other, &g);
        assert_eq!(
            keys(&o, RefKind::Decision, Role::Use),
            [("AD-001".into(), 1)]
        );
    }

    #[test]
    fn generic_reads_only_paths_and_links() {
        let p = Preset::generic();
        let g = p.references();
        let md = "<!-- TOK-01 --> TOK-01 AD-001 ACME-142 src/a.rs:1 [x](b.md)\n";
        let kinds: Vec<RefKind> = extract(md, FileRole::Spec, &g)
            .iter()
            .map(|o| o.kind)
            .collect();
        assert_eq!(kinds, [RefKind::FileLine, RefKind::Link]);
    }

    #[test]
    fn lesson_sources() {
        let p = sdd();
        let g = p.references();
        let jsonl = "{\"source\":\"TOK-02\"}\n{\"source\":\"spec.md:233\"}\nnot json\n{\"source\":\"ver o agente\"}\n";
        let o = extract_lessons(jsonl, &g);
        assert_eq!(
            keys(&o, RefKind::Requirement, Role::Use),
            [("TOK-02".into(), 1)]
        );
        assert_eq!(
            keys(&o, RefKind::FileLine, Role::Use),
            [("spec.md:233".into(), 2)]
        );
        assert_eq!(o.len(), 2);
    }

    #[test]
    fn tokens_are_classified_at_query_time() {
        let defined = |k: &str| k == "TOK-01";
        let keys = |k: &str| k == "ACME-142" || k == "BILL-31";
        assert_eq!(
            classify_token("TOK-01", defined, keys),
            TokenClass::Requirement
        );
        assert_eq!(
            classify_token("BILL-31", defined, keys),
            TokenClass::IssueKey
        );
        assert_eq!(classify_token("TD-12", defined, keys), TokenClass::Text);
        let ordered =
            same_project_first(vec![("billing", 1), ("gateway", 2), ("billing", 3)], |t| {
                t.0 == "gateway"
            });
        assert_eq!(ordered, [("gateway", 2), ("billing", 1), ("billing", 3)]);
    }

    #[test]
    fn slugs_follow_the_ler_mode_and_github() {
        assert_eq!(slug("Arquitetura"), "arquitetura");
        assert_eq!(slug("Seção 1: Visão geral"), "secao-1-visao-geral");
        assert_eq!(slug("seção-1-visão-geral"), "secao-1-visao-geral");
        assert_eq!(slug("!!!"), "secao");
        assert_eq!(
            heading_anchors("# A\n## A\n```\n# B\n```\n### Ç\n"),
            ["a", "a-1", "c"]
        );
    }

    /// MSG-03: what exists and is not a file is not called missing.
    #[test]
    fn msg_03_a_folder_is_not_a_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let spec = root.join(".specs").join("features").join("acme");
        std::fs::create_dir_all(spec.join("notes.md")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(spec.join("spec.md"), "# Acme\n").unwrap();
        let from = spec.join("spec.md");
        assert_eq!(resolve_repo_file(root, "src"), Err(Broken::NotAFile));
        assert_eq!(resolve_file_line(root, "src:1"), Err(Broken::NotAFile));
        assert_eq!(
            resolve_file_line_in(root, &spec, "src:1"),
            Err(Broken::NotAFile)
        );
        assert_eq!(
            resolve_link(root, &from, "notes.md#x"),
            Err(Broken::NotAFile)
        );
        // A link to the folder itself is good, and what does not exist is still missing.
        assert!(resolve_link(root, &from, "../../../src").is_ok());
        assert_eq!(resolve_repo_file(root, "nada"), Err(Broken::MissingFile));
    }

    /// MSG-03: a target that leads out of the repository says only that, also when it is a
    /// folder or a named pipe there.
    #[cfg(unix)]
    #[test]
    fn msg_03_what_leads_outside_is_not_described() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(dir.path().join("fora")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("fora"), root.join("atalho")).unwrap();
        assert_eq!(resolve_repo_file(&root, "atalho"), Err(Broken::OutsideRepo));
        assert_eq!(
            resolve_file_line(&root, "atalho:1"),
            Err(Broken::OutsideRepo)
        );
    }

    #[test]
    fn paths_resolve_inside_the_repository_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("a.rs"), "1\n2\n3\n").unwrap();
        let (file, line) = resolve_file_line(root, "src/a.rs:3").unwrap();
        assert_eq!(
            (file.file_name().unwrap().to_str().unwrap(), line),
            ("a.rs", 3)
        );
        assert_eq!(
            resolve_file_line(root, "src/a.rs:4"),
            Err(Broken::LineOutOfRange { lines: 3 })
        );
        assert_eq!(
            resolve_file_line(root, "src/a.rs:0"),
            Err(Broken::LineOutOfRange { lines: 3 })
        );
        assert_eq!(
            resolve_file_line(root, "src/b.rs:1"),
            Err(Broken::MissingFile)
        );
        assert_eq!(
            resolve_file_line(root, "../../etc/passwd:1"),
            Err(Broken::OutsideRepo)
        );
        assert_eq!(
            resolve_file_line(root, "src/../../x.rs:1"),
            Err(Broken::OutsideRepo)
        );
        let absolute = root.join("src").join("a.rs");
        assert_eq!(
            resolve_file_line(root, &format!("{}:1", absolute.display())),
            Err(Broken::OutsideRepo)
        );
        assert_eq!(
            resolve_file_line(root, "C:\\x\\a.rs:1"),
            Err(Broken::OutsideRepo)
        );
    }

    #[test]
    fn links_resolve_files_and_anchors() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let spec = root.join(".specs").join("features").join("x-1-a");
        std::fs::create_dir_all(&spec).unwrap();
        std::fs::write(spec.join("design.md"), "# Design\n\n## Arquitetura geral\n").unwrap();
        let from = spec.join("spec.md");
        std::fs::write(&from, "# Spec\n").unwrap();
        assert!(resolve_link(root, &from, "design.md#arquitetura-geral").is_ok());
        assert_eq!(
            resolve_link(root, &from, "design.md#nao-existe"),
            Err(Broken::MissingAnchor)
        );
        assert_eq!(
            resolve_link(root, &from, "falta.md"),
            Err(Broken::MissingFile)
        );
        assert!(resolve_link(root, &from, "#spec").is_ok());
        assert_eq!(
            resolve_link(root, &from, "../../../../fora.md"),
            Err(Broken::OutsideRepo)
        );
    }

    #[test]
    fn decisions_and_requirements_resolve_by_scope() {
        let p = sdd();
        let g = p.references();
        let state = extract("## AD-001: a\n\n## AD-001: repetida\n", FileRole::State, &g);
        let defs = definitions(&state, RefKind::Decision);
        assert_eq!(resolve_decision(Some(&defs), "AD-001"), Ok(&[1, 3][..]));
        assert_eq!(
            resolve_decision(Some(&defs), "AD-009"),
            Err(Broken::MissingDefinition)
        );
        assert_eq!(resolve_decision(None, "AD-001"), Err(Broken::NoStateFile));
        let spec = extract("<!-- TOK-01 -->\n", FileRole::Spec, &g);
        let defs = definitions(&spec, RefKind::Requirement);
        assert_eq!(resolve_requirement(&defs, "TOK-01"), Ok(&[1][..]));
        assert_eq!(
            resolve_requirement(&defs, "TOK-02"),
            Err(Broken::MissingDefinition)
        );
    }
}
