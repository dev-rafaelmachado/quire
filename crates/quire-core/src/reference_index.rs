//! References in the index cache (REF-02..REF-05, REF-08, REF-10; TD-27, TD-39).
//!
//! Occurrences are stored per deduplicated document, next to the full-text rows of the same
//! document (`fts_docs`/`file_docs`, spike T5), and never with a resolved destination: what a
//! reference points to depends on the instance and on the disk now, so it is resolved when asked.
//! `STATE.md` files are documents of their repository root (`state_docs`), outside any spec.

use std::collections::btree_map::{BTreeMap, Entry};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::IndexError;
use crate::index::{copies_of, copy_to_open};
use crate::model;
use crate::refs::{self, Broken, FileRole, Occurrence, RefKind, Role, TokenClass};

pub(crate) const SCHEMA: &str = "
-- References found in each document (TD-27): definitions and uses, never resolved here.
CREATE TABLE refs (
  doc_id INTEGER NOT NULL REFERENCES fts_docs(id) ON DELETE CASCADE,
  kind INTEGER NOT NULL,
  key TEXT NOT NULL,
  role INTEGER NOT NULL,
  line INTEGER NOT NULL,
  col INTEGER NOT NULL
);
CREATE INDEX refs_by_key ON refs(kind, key);
CREATE INDEX refs_by_doc ON refs(doc_id);
-- `.specs/STATE.md` of each repository root (worktrees have their own copy).
CREATE TABLE state_docs (
  repo_root TEXT PRIMARY KEY,
  doc_id INTEGER NOT NULL REFERENCES fts_docs(id)
);
";

fn sql(e: rusqlite::Error) -> IndexError {
    IndexError::from_sqlite(&e)
}

fn n32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

pub(crate) fn insert(
    conn: &Connection,
    doc: i64,
    occurrences: &[Occurrence],
) -> Result<usize, IndexError> {
    let mut ins = conn
        .prepare_cached(
            "INSERT INTO refs (doc_id, kind, key, role, line, col) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .map_err(sql)?;
    for o in occurrences {
        ins.execute(params![
            doc,
            o.kind as i64,
            o.key,
            o.role as i64,
            o.line as i64,
            o.col as i64
        ])
        .map_err(sql)?;
    }
    Ok(occurrences.len())
}

// ----------------------------------------------------------------------------- public types

/// What a reference leads to (REF-04, REF-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum TargetKind {
    /// A requirement of this spec: `lines` in its `spec.md`.
    Requirement,
    /// Specs with this issue key: `specs`, the citing project first; never one picked silently.
    Specs,
    /// A decision: `lines` in the `STATE.md` of the instance's repository.
    Decision,
    /// A file: `path` from the repository root, with `line` or `anchor`; `specFile` when it is a
    /// file of the same spec folder (opens in its tab).
    File,
    /// A prose token that is not a reference (TD-39): plain text.
    Text,
    /// Does not resolve; `broken` says why.
    Broken,
}

/// A spec an issue key leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecLink {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub spec_id: i64,
    /// The copy to open: the spec's default one (DUP-04, DEF-04).
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub instance_id: i64,
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub project_id: i64,
    pub project: String,
    pub folder: String,
    pub issue_key: Option<String>,
    /// In another project than the citing spec (REF-05).
    pub other_project: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RefTarget {
    pub kind: TargetKind,
    pub lines: Vec<u32>,
    pub specs: Vec<SpecLink>,
    pub path: Option<String>,
    pub spec_file: Option<String>,
    pub anchor: Option<String>,
    /// [`Broken::code`] when `kind` is `broken`.
    pub broken: Option<String>,
    /// Lines of the target file, for `line_out_of_range`.
    pub file_lines: Option<u32>,
}

impl RefTarget {
    fn of(kind: TargetKind) -> Self {
        Self {
            kind,
            lines: vec![],
            specs: vec![],
            path: None,
            spec_file: None,
            anchor: None,
            broken: None,
            file_lines: None,
        }
    }
    fn broken(b: &Broken) -> Self {
        let mut t = Self::of(TargetKind::Broken);
        t.broken = Some(b.code().to_owned());
        if let Broken::LineOutOfRange { lines } = b {
            t.file_lines = Some(n32(*lines));
        }
        t
    }
}

/// A reference of a file with its destination (REF-04, REF-08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResolvedRef {
    pub key: String,
    pub definition: bool,
    pub line: u32,
    pub col: u32,
    pub target: RefTarget,
}

/// What "Referenciado em" is asked for (REF-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum UsedKind {
    /// A requirement id of the instance's spec.
    Requirement,
    /// A decision of the instance's repository.
    Decision,
    /// The issue key of a spec: the other specs that cite it.
    IssueKey,
}

/// One place where something is defined or cited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RefUse {
    /// `None` for `STATE.md`, which belongs to no spec.
    #[cfg_attr(feature = "specta", specta(type = Option<u32>))]
    pub spec_id: Option<i64>,
    #[cfg_attr(feature = "specta", specta(type = Option<u32>))]
    pub instance_id: Option<i64>,
    pub folder: Option<String>,
    pub issue_key: Option<String>,
    pub project: String,
    pub other_project: bool,
    /// File name in the spec folder, or `.specs/STATE.md`.
    pub file: String,
    pub line: u32,
    pub definition: bool,
    /// The cited line, trimmed (at most 200 characters).
    pub text: String,
}

// ---------------------------------------------------------------------------------- queries

struct Instance {
    id: i64,
    spec_id: i64,
    project_id: i64,
    path: String,
    repo_root: String,
}

fn instance(conn: &Connection, id: i64) -> Result<Option<Instance>, IndexError> {
    conn.query_row(
        "SELECT i.id, i.spec_id, s.project_id, i.path, i.repo_root FROM instances i JOIN specs s ON s.id = i.spec_id WHERE i.id = ?1",
        [id],
        |r| Ok(Instance { id: r.get(0)?, spec_id: r.get(1)?, project_id: r.get(2)?, path: r.get(3)?, repo_root: r.get(4)? }),
    )
    .optional()
    .map_err(sql)
}

fn row_occurrence(kind: i64, key: String, role: i64, line: i64, col: i64) -> Option<Occurrence> {
    Some(Occurrence {
        kind: RefKind::from_i64(kind)?,
        key,
        role: if role == 0 {
            Role::Definition
        } else {
            Role::Use
        },
        line: usize::try_from(line).ok()?,
        col: usize::try_from(col).ok()?,
    })
}

/// Occurrences of one document, in file order.
fn doc_occurrences(conn: &Connection, doc: i64) -> Result<Vec<Occurrence>, IndexError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT kind, key, role, line, col FROM refs WHERE doc_id = ?1 ORDER BY line, col",
        )
        .map_err(sql)?;
    let rows = stmt
        .query_map([doc], |r| {
            Ok(row_occurrence(
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })
        .map_err(sql)?;
    Ok(rows.filter_map(|r| r.ok().flatten()).collect())
}

fn file_doc(conn: &Connection, instance: i64, name: &str) -> Result<Option<i64>, IndexError> {
    conn.query_row(
        "SELECT doc_id FROM file_docs WHERE instance_id = ?1 AND name = ?2",
        params![instance, name],
        |r| r.get(0),
    )
    .optional()
    .map_err(sql)
}

/// Requirement definitions of an instance (its `spec.md`).
fn requirement_defs(
    conn: &Connection,
    instance: i64,
) -> Result<BTreeMap<String, Vec<usize>>, IndexError> {
    let occ = match file_doc(conn, instance, "spec.md")? {
        Some(doc) => doc_occurrences(conn, doc)?,
        None => vec![],
    };
    Ok(refs::definitions(&occ, RefKind::Requirement))
}

/// Decision definitions of a repository root, or `None` without a `STATE.md`.
fn decision_defs(
    conn: &Connection,
    repo_root: &str,
) -> Result<Option<BTreeMap<String, Vec<usize>>>, IndexError> {
    let doc: Option<i64> = conn
        .query_row(
            "SELECT doc_id FROM state_docs WHERE repo_root = ?1",
            [repo_root],
            |r| r.get(0),
        )
        .optional()
        .map_err(sql)?;
    match doc {
        Some(doc) => Ok(Some(refs::definitions(
            &doc_occurrences(conn, doc)?,
            RefKind::Decision,
        ))),
        None => Ok(None),
    }
}

/// Specs whose issue key is `key`, the citing project first (REF-03).
fn specs_with_key(
    conn: &Connection,
    key: &str,
    from_project: i64,
) -> Result<Vec<SpecLink>, IndexError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT s.id, s.folder, s.issue_key, p.id, COALESCE(p.alias, p.name)
             FROM specs s JOIN projects p ON p.id = s.project_id
             WHERE s.issue_key = ?1 ORDER BY p.id, s.folder",
        )
        .map_err(sql)?;
    let rows = stmt
        .query_map([key.to_uppercase()], |r| {
            Ok(SpecLink {
                spec_id: r.get(0)?,
                folder: r.get(1)?,
                issue_key: r.get(2)?,
                project_id: r.get(3)?,
                project: r.get(4)?,
                instance_id: 0,
                other_project: false,
            })
        })
        .map_err(sql)?;
    let mut links: Vec<SpecLink> = rows.collect::<Result<_, _>>().map_err(sql)?;
    for l in &mut links {
        l.instance_id = copy_to_open(&copies_of(conn, l.spec_id)?, |_| true).unwrap_or(0);
        l.other_project = l.project_id != from_project;
    }
    Ok(refs::same_project_first(links, |l| !l.other_project))
}

/// A path under the repository root, as `/`-separated text; `spec_file` when it is a file of
/// the instance folder.
fn file_target(repo_root: &Path, instance_dir: &Path, file: &Path) -> RefTarget {
    let mut t = RefTarget::of(TargetKind::File);
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let (root, dir, file) = (canon(repo_root), canon(instance_dir), canon(file));
    t.path = file
        .strip_prefix(&root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"));
    if file.parent() == Some(dir.as_path()) {
        t.spec_file = file.file_name().map(|n| n.to_string_lossy().into_owned());
    }
    t
}

/// Where a `path:line` written anywhere in a spec leads (REF-09): a file of the spec folder
/// (`specFile`, opens in its tab) or a repository path, or why it does not resolve.
pub fn locate_file_line(repo_root: &Path, instance_dir: &Path, key: &str) -> RefTarget {
    match refs::resolve_file_line_in(repo_root, instance_dir, &key.replace('\\', "/")) {
        Ok((file, line)) => {
            let mut t = file_target(repo_root, instance_dir, &file);
            t.lines = vec![n32(line)];
            t
        }
        Err(b) => RefTarget::broken(&b),
    }
}

/// Every reference of file `name` of an instance, resolved now (REF-03, REF-04, REF-08).
pub(crate) fn references_in(
    conn: &Connection,
    instance_id: i64,
    name: &str,
) -> Result<Vec<ResolvedRef>, IndexError> {
    let Some(inst) = instance(conn, instance_id)? else {
        return Ok(vec![]);
    };
    let occurrences = if name == "STATE.md" {
        match conn
            .query_row(
                "SELECT doc_id FROM state_docs WHERE repo_root = ?1",
                [&inst.repo_root],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(sql)?
        {
            Some(doc) => doc_occurrences(conn, doc)?,
            None => vec![],
        }
    } else {
        match file_doc(conn, inst.id, name)? {
            Some(doc) => doc_occurrences(conn, doc)?,
            None => return Ok(vec![]),
        }
    };
    let reqs = requirement_defs(conn, inst.id)?;
    let decisions = decision_defs(conn, &inst.repo_root)?;
    let root = Path::new(&inst.repo_root);
    let dir = Path::new(&inst.path);
    let from_file = if name == "STATE.md" {
        root.join(".specs").join("STATE.md")
    } else {
        dir.join(name)
    };
    let mut keys_cache: BTreeMap<String, Vec<SpecLink>> = BTreeMap::new();
    let mut out = Vec::with_capacity(occurrences.len());
    for o in occurrences {
        let target = match o.kind {
            RefKind::Requirement => match refs::resolve_requirement(&reqs, &o.key) {
                Ok(lines) => {
                    let mut t = RefTarget::of(TargetKind::Requirement);
                    t.lines = lines.iter().map(|l| n32(*l)).collect();
                    t
                }
                Err(b) => RefTarget::broken(&b),
            },
            RefKind::Token => {
                let specs = match keys_cache.get(&o.key) {
                    Some(s) => s.clone(),
                    None => {
                        let s = specs_with_key(conn, &o.key, inst.project_id)?;
                        keys_cache.insert(o.key.clone(), s.clone());
                        s
                    }
                };
                match refs::classify_token(&o.key, |k| reqs.contains_key(k), |_| !specs.is_empty())
                {
                    TokenClass::Requirement => {
                        let mut t = RefTarget::of(TargetKind::Requirement);
                        t.lines = reqs
                            .get(&o.key)
                            .map(|l| l.iter().map(|x| n32(*x)).collect())
                            .unwrap_or_default();
                        t
                    }
                    TokenClass::IssueKey => {
                        let mut t = RefTarget::of(TargetKind::Specs);
                        t.specs = specs;
                        t
                    }
                    TokenClass::Text => RefTarget::of(TargetKind::Text),
                }
            }
            RefKind::Decision => match refs::resolve_decision(decisions.as_ref(), &o.key) {
                Ok(lines) => {
                    let mut t = RefTarget::of(TargetKind::Decision);
                    t.lines = lines.iter().map(|l| n32(*l)).collect();
                    t.path = Some(".specs/STATE.md".to_owned());
                    t
                }
                Err(b) => RefTarget::broken(&b),
            },
            RefKind::FileLine => match refs::resolve_file_line_in(root, dir, &o.key) {
                Ok((file, line)) => {
                    let mut t = file_target(root, dir, &file);
                    t.lines = vec![n32(line)];
                    t
                }
                Err(b) => RefTarget::broken(&b),
            },
            RefKind::Link => match refs::resolve_link(root, &from_file, &o.key) {
                Ok((file, anchor)) => {
                    let mut t = file_target(root, dir, &file);
                    t.anchor = anchor;
                    t
                }
                Err(b) => RefTarget::broken(&b),
            },
        };
        out.push(ResolvedRef {
            key: o.key,
            definition: o.role == Role::Definition,
            line: n32(o.line),
            col: n32(o.col),
            target,
        });
    }
    Ok(out)
}

/// Order of files in "Referenciado em" (REF-05).
fn file_rank(name: &str) -> u8 {
    match name {
        "spec.md" => 0,
        "tasks.md" => 1,
        "validation.md" => 2,
        "lessons.jsonl" => 3,
        _ => 4,
    }
}

/// Line `line` of `path`, read only when it leads inside the worktree `worktree` (C4a, SCP-02,
/// SCP-05): a file pointed out of it after indexing gives an empty line.
fn line_text(worktree: &Path, path: &Path, line: usize) -> String {
    let text = crate::scope::read(worktree, path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let l = text
        .lines()
        .nth(line.saturating_sub(1))
        .unwrap_or("")
        .trim();
    l.chars().take(200).collect()
}

struct UseRow {
    spec_id: i64,
    instance_id: i64,
    folder: String,
    issue_key: Option<String>,
    project_id: i64,
    project: String,
    path: String,
    repo_root: String,
    name: String,
    line: i64,
    role: i64,
}

/// Uses of `(kinds, key)` in the instances selected by `scope` (an SQL condition on `i`/`s`).
fn uses(
    conn: &Connection,
    kinds: &[i64],
    key: &str,
    scope: &str,
    scope_value: i64,
) -> Result<Vec<UseRow>, IndexError> {
    let kinds = kinds
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let q = format!(
        "SELECT s.id, i.id, s.folder, s.issue_key, p.id, COALESCE(p.alias, p.name), i.path, i.repo_root, f.name, r.line, r.role
         FROM refs r JOIN file_docs f ON f.doc_id = r.doc_id JOIN instances i ON i.id = f.instance_id
         JOIN specs s ON s.id = i.spec_id JOIN projects p ON p.id = s.project_id
         WHERE r.kind IN ({kinds}) AND r.key = ?1 AND {scope} = ?2
         ORDER BY s.id, f.name, r.line, i.id"
    );
    let mut stmt = conn.prepare_cached(&q).map_err(sql)?;
    let rows = stmt
        .query_map(params![key, scope_value], |r| {
            Ok(UseRow {
                spec_id: r.get(0)?,
                instance_id: r.get(1)?,
                folder: r.get(2)?,
                issue_key: r.get(3)?,
                project_id: r.get(4)?,
                project: r.get(5)?,
                path: r.get(6)?,
                repo_root: r.get(7)?,
                name: r.get(8)?,
                line: r.get(9)?,
                role: r.get(10)?,
            })
        })
        .map_err(sql)?;
    rows.collect::<Result<_, _>>().map_err(sql)
}

/// Turns rows into uses, one per (spec, file, line): identical copies are shown once, and the
/// use opens the default copy among those that have it (DEF-04).
fn to_uses(
    conn: &Connection,
    mut rows: Vec<UseRow>,
    from_project: i64,
    skip: impl Fn(&UseRow) -> bool,
) -> Result<Vec<RefUse>, IndexError> {
    rows.retain(|r| !skip(r));
    let mut copies: BTreeMap<i64, Vec<(i64, model::Instance)>> = BTreeMap::new();
    let mut out: Vec<RefUse> = Vec::new();
    // `uses` orders the rows by spec, file and line, so the copies of one use are together.
    for same_use in
        rows.chunk_by(|a, b| (a.spec_id, &a.name, a.line) == (b.spec_id, &b.name, b.line))
    {
        let Some(first) = same_use.first() else {
            continue;
        };
        let of_spec = match copies.entry(first.spec_id) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(copies_of(conn, first.spec_id)?),
        };
        let open = copy_to_open(of_spec, |id| same_use.iter().any(|r| r.instance_id == id));
        let r = same_use
            .iter()
            .find(|r| Some(r.instance_id) == open)
            .unwrap_or(first);
        let line = usize::try_from(r.line).unwrap_or(0);
        out.push(RefUse {
            spec_id: Some(r.spec_id),
            instance_id: Some(r.instance_id),
            folder: Some(r.folder.clone()),
            issue_key: r.issue_key.clone(),
            other_project: r.project_id != from_project,
            project: r.project.clone(),
            text: line_text(
                Path::new(&r.repo_root),
                &Path::new(&r.path).join(&r.name),
                line,
            ),
            file: r.name.clone(),
            line: n32(line),
            definition: r.role == 0,
        });
    }
    Ok(out)
}

/// "Referenciado em" (REF-05): where `key` is defined and cited, grouped by spec and ordered
/// spec → tasks → validation → lessons → other files, line by line.
pub(crate) fn referenced_by(
    conn: &Connection,
    instance_id: i64,
    kind: UsedKind,
    key: &str,
) -> Result<Vec<RefUse>, IndexError> {
    let Some(inst) = instance(conn, instance_id)? else {
        return Ok(vec![]);
    };
    let project: String = conn
        .query_row(
            "SELECT COALESCE(alias, name) FROM projects WHERE id = ?1",
            [inst.project_id],
            |r| r.get(0),
        )
        .map_err(sql)?;
    let mut out = match kind {
        UsedKind::Requirement => {
            // Definitions and structured uses, plus prose tokens of the same spec (TD-39).
            let rows = uses(
                conn,
                &[RefKind::Requirement as i64, RefKind::Token as i64],
                key,
                "i.id",
                inst.id,
            )?;
            to_uses(conn, rows, inst.project_id, |_| false)?
        }
        UsedKind::Decision => {
            let rows = uses(
                conn,
                &[RefKind::Decision as i64],
                key,
                "s.project_id",
                inst.project_id,
            )?;
            let mut v = to_uses(conn, rows, inst.project_id, |_| false)?;
            // The STATE.md of the instance's repository: definitions and uses.
            let doc: Option<i64> = conn
                .query_row(
                    "SELECT doc_id FROM state_docs WHERE repo_root = ?1",
                    [&inst.repo_root],
                    |r| r.get(0),
                )
                .optional()
                .map_err(sql)?;
            if let Some(doc) = doc {
                let state = Path::new(&inst.repo_root).join(".specs").join("STATE.md");
                for o in doc_occurrences(conn, doc)?
                    .into_iter()
                    .filter(|o| o.kind == RefKind::Decision && o.key == key)
                {
                    v.push(RefUse {
                        spec_id: None,
                        instance_id: None,
                        folder: None,
                        issue_key: None,
                        project: project.clone(),
                        other_project: false,
                        file: ".specs/STATE.md".to_owned(),
                        line: n32(o.line),
                        definition: o.role == Role::Definition,
                        text: line_text(Path::new(&inst.repo_root), &state, o.line),
                    });
                }
            }
            v
        }
        UsedKind::IssueKey => {
            // Prose tokens in every other spec; a spec that defines the same text as a
            // requirement id keeps it as its own requirement (TD-39).
            let rows = uses(conn, &[RefKind::Token as i64], &key.to_uppercase(), "1", 1)?;
            let mut defines: BTreeMap<i64, bool> = BTreeMap::new();
            for r in &rows {
                if let Entry::Vacant(e) = defines.entry(r.instance_id) {
                    e.insert(requirement_defs(conn, r.instance_id)?.contains_key(key));
                }
            }
            to_uses(conn, rows, inst.project_id, |r| {
                r.spec_id == inst.spec_id || defines.get(&r.instance_id).copied().unwrap_or(false)
            })?
        }
    };
    out.sort_by(|a, b| {
        (
            a.spec_id != Some(inst.spec_id) && a.spec_id.is_some(),
            a.other_project,
            a.spec_id,
            file_rank(&a.file),
            &a.file,
            a.line,
        )
            .cmp(&(
                b.spec_id != Some(inst.spec_id) && b.spec_id.is_some(),
                b.other_project,
                b.spec_id,
                file_rank(&b.file),
                &b.file,
                b.line,
            ))
    });
    Ok(out)
}

/// The file roles of a spec folder that carry references.
pub(crate) fn source_of(name: &str) -> Option<Source> {
    if crate::search::indexable(name) {
        Some(Source::Markdown(FileRole::of(name)))
    } else if name == "lessons.jsonl" {
        Some(Source::Lessons)
    } else {
        None
    }
}

/// How a document is read for references.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Source {
    Markdown(FileRole),
    Lessons,
}

impl Source {
    pub(crate) fn tag(self) -> String {
        format!("{self:?}")
    }

    pub(crate) fn extract(
        self,
        text: &str,
        grammar: &refs::ReferenceGrammar<'_>,
    ) -> Vec<Occurrence> {
        match self {
            Self::Markdown(role) => refs::extract(text, role, grammar),
            Self::Lessons => refs::extract_lessons(text, grammar),
        }
    }
}

/// A stable text of the grammar, part of the document key: the same text read with another
/// grammar or role is another document.
pub(crate) fn grammar_signature(g: &refs::ReferenceGrammar<'_>) -> String {
    let re = |r: Option<&regex::Regex>| r.map_or(String::new(), |r| r.as_str().to_owned());
    format!(
        "{}\u{1}{}\u{1}{}\u{1}{}",
        re(g.requirement),
        re(g.token),
        re(g.decision),
        g.file_line
    )
}
