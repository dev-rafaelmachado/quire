//! T5 spike (v0.3, disposable): reference index for ~300 synthetic specs (REF-10).
//!
//! Builds the v2 search schema (TD-15) plus the reference tables of the design (TD-27) in a
//! temporary database and measures extraction, full indexing with and without references,
//! size, reindexing one file and the three "Referenciado em" queries. Content is invented; no
//! real data. A second mode reads real spec folders (only to count what the grammar matches):
//!
//! ```text
//! cargo run --release -p quire-core --example refs_spike
//! cargo run --release -p quire-core --example refs_spike -- scan <folder with .specs>
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use regex::Regex;
use rusqlite::{Connection, params};

const PROJECTS: usize = 10;
const SPECS_PER_PROJECT: usize = 30;
const ADS_PER_PROJECT: usize = 30;
const CRITERIA: usize = 15;
const TASKS: usize = 12;
const PREFIXES: &[&str] = &[
    "TOK", "RTL", "INV", "REF", "LNT", "HIS", "EXP", "NEW", "DEB", "OSS", "SAV", "CNF", "SRC",
    "CMD", "CHK", "PRG", "INS", "EDT", "DSC", "DUP", "IDX", "LOG", "PST", "TSK", "VIW", "WAT",
    "CLI", "PKG", "AUT", "PAG", "LIM", "TAX", "CLT", "SRV", "ROT", "SEG", "ARV", "SEQ", "EST",
    "RSK",
];
const WORDS: &[&str] = &[
    "ação",
    "tarefa",
    "critério",
    "validação",
    "índice",
    "sessão",
    "revisão",
    "worktree",
    "agente",
    "commit",
    "cache",
    "fase",
    "requisito",
    "preset",
    "configuração",
    "lição",
    "gate",
    "pasta",
    "arquivo",
    "busca",
    "conflito",
    "escrita",
    "leitura",
    "cópia",
    "instância",
    "versão",
    "token",
    "estorno",
    "limite",
    "cliente",
    "serviço",
    "decisão",
    "risco",
];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn words(&mut self, n: usize) -> String {
        (0..n)
            .map(|_| WORDS[self.below(WORDS.len())])
            .collect::<Vec<_>>()
            .join(" ")
    }
}

struct Spec {
    project: usize,
    key: String,
    prefix: &'static str,
}

fn key_of(project: usize, n: usize) -> String {
    format!("P{}X-{}", (b'A' + project as u8) as char, 100 + n)
}

/// A mention of something referenceable, spread through prose.
fn mention(rng: &mut Rng, s: &Spec, all: &[Spec]) -> String {
    match rng.below(6) {
        0 => format!("{}-{:02}", s.prefix, 1 + rng.below(CRITERIA)),
        1 => all[rng.below(all.len())].key.clone(),
        2 => format!("AD-{:03}", 1 + rng.below(ADS_PER_PROJECT + 3)),
        3 => format!(
            "`src/mod{}/file{}.rs:{}`",
            rng.below(9),
            rng.below(40),
            1 + rng.below(400)
        ),
        // Shapes that look like requirement ids but are not (design decisions, phases).
        4 => format!("TD-{:02}", 1 + rng.below(40)),
        _ => format!("[design](design.md#secao-{})", rng.below(9)),
    }
}

fn prose(rng: &mut Rng, s: &Spec, all: &[Spec], paragraphs: usize, mentions: usize) -> String {
    let mut out = String::new();
    for p in 0..paragraphs {
        out.push_str(&format!("## Seção {p}\n\n"));
        for _ in 0..mentions {
            out.push_str(&rng.words(10));
            out.push(' ');
            out.push_str(&mention(rng, s, all));
            out.push_str(". ");
        }
        out.push_str("\n\n```rust\nlet x = \"TOK-01 dentro de código\";\n```\n\n");
    }
    out
}

fn files(rng: &mut Rng, s: &Spec, all: &[Spec]) -> Vec<(&'static str, String)> {
    let mut spec = format!("# {} — título\n\n**Status:** Em andamento\n\n", s.key);
    for c in 1..=CRITERIA {
        spec.push_str(&format!(
            "{c}. QUANDO {} ENTÃO o sistema DEVE {}. <!-- {}-{c:02} -->\n",
            rng.words(8),
            rng.words(10),
            s.prefix
        ));
    }
    spec.push_str(&prose(rng, s, all, 4, 4));
    let mut tasks = String::from("# Tarefas\n\n### Fase 1: Única\n\n```\nT1 → T2\n```\n\n");
    for t in 1..=TASKS {
        tasks.push_str(&format!("- [x] T{t}: {} (a1b2c3{t:x})\n", rng.words(4)));
    }
    for t in 1..=TASKS {
        tasks.push_str(&format!(
            "\n### T{t}: {}\n\n**What**: {} {}\n**Depende de**: T{}\n**Requirement**: {}-{:02}, {}-{:02}\n**Pronto quando**:\n\n- {}\n",
            rng.words(3),
            rng.words(12),
            mention(rng, s, all),
            t.max(2) - 1,
            s.prefix,
            1 + rng.below(CRITERIA),
            s.prefix,
            1 + rng.below(CRITERIA),
            rng.words(8)
        ));
    }
    let mut validation = String::from(
        "## Validação: x - PASS ✅\n\n| ID | Resultado | Evidência | Status |\n|---|---|---|---|\n",
    );
    for c in 1..=CRITERIA {
        validation.push_str(&format!(
            "| {}-{c:02} | {} | `src/a{c}.rs:{}` | PASS |\n",
            s.prefix,
            rng.words(5),
            1 + rng.below(300)
        ));
    }
    vec![
        ("spec.md", spec),
        ("design.md", prose(rng, s, all, 8, 6)),
        ("tasks.md", tasks),
        ("summary.md", prose(rng, s, all, 4, 4)),
        ("validation.md", validation),
        ("research.md", prose(rng, s, all, 3, 5)),
        ("notes.md", prose(rng, s, all, 2, 3)),
    ]
}

fn state_md(project: usize) -> String {
    let mut out = String::from("# Decisões\n\n");
    for a in 1..=ADS_PER_PROJECT {
        match a % 3 {
            0 => out.push_str(&format!("## AD-{a:03}: decisão {project}\n\nTexto.\n\n")),
            1 => out.push_str(&format!("- AD-{a:03}: decisão em lista\n")),
            _ => out.push_str(&format!("| AD-{a:03} | decisão em tabela | ok |\n")),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Requirement = 0,
    IssueKey = 1,
    Decision = 2,
    FileLine = 3,
    Link = 4,
}

struct Occ {
    kind: Kind,
    key: String,
    def: bool,
    line: usize,
    col: usize,
}

struct Grammar {
    requirement: Regex,
    issue_key: Regex,
    decision: Regex,
    file_line: Regex,
    link: Regex,
    def_comment: Regex,
}

impl Grammar {
    fn exban() -> Self {
        Self {
            requirement: Regex::new(r"\b[A-Z]{2,5}-\d{2}\b").unwrap(),
            issue_key: Regex::new(r"\b[A-Z][A-Z0-9]*-\d+\b").unwrap(),
            decision: Regex::new(r"\bAD-\d{3}\b").unwrap(),
            file_line: Regex::new(r"[\w./\\-]+\.[A-Za-z0-9]+:\d+").unwrap(),
            link: Regex::new(r"\]\(([^)\s]+)\)").unwrap(),
            def_comment: Regex::new(r"<!--\s*([A-Z]{2,5}-\d{2})\s*-->").unwrap(),
        }
    }
}

/// Removes inline code spans but keeps their text for `file:line` (which usually sits in
/// backticks); returns (prose without code, code spans).
fn split_inline(line: &str) -> (String, Vec<String>) {
    let mut prose = String::new();
    let mut code = Vec::new();
    let mut rest = line;
    while let Some(a) = rest.find('`') {
        prose.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('`') {
            Some(b) => {
                code.push(after[..b].to_owned());
                prose.push(' ');
                rest = &after[b + 1..];
            }
            None => {
                prose.push_str(&rest[a..]);
                rest = "";
            }
        }
    }
    prose.push_str(rest);
    (prose, code)
}

fn extract(g: &Grammar, name: &str, text: &str, is_state: bool) -> Vec<Occ> {
    let mut out = Vec::new();
    let mut fence = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let ln = i + 1;
        let mut defined_here = HashSet::new();
        if name == "spec.md" {
            for c in g.def_comment.captures_iter(line) {
                let m = c.get(1).unwrap();
                defined_here.insert(m.as_str().to_owned());
                out.push(Occ {
                    kind: Kind::Requirement,
                    key: m.as_str().to_owned(),
                    def: true,
                    line: ln,
                    col: m.start(),
                });
            }
        }
        let (prose, code) = split_inline(line);
        let merged = std::env::var("MERGED").is_ok();
        let structured = line.starts_with("**Requirement**")
            || (name == "validation.md" && line.starts_with('|'));
        if merged {
            // One row per id-shaped token; requirement in structured fields, "token" in prose
            // (classified at query time: requirement if the spec defines it, issue key if a spec
            // folder has it, plain text otherwise).
            for m in g.issue_key.find_iter(&prose) {
                if m.as_str().starts_with("AD-") || defined_here.contains(m.as_str()) {
                    continue;
                }
                let kind = if structured && g.requirement.is_match(m.as_str()) {
                    Kind::Requirement
                } else {
                    Kind::IssueKey
                };
                out.push(Occ {
                    kind,
                    key: m.as_str().to_owned(),
                    def: false,
                    line: ln,
                    col: m.start(),
                });
            }
        } else {
            for m in g.requirement.find_iter(&prose) {
                if !defined_here.contains(m.as_str()) && !m.as_str().starts_with("AD-") {
                    out.push(Occ {
                        kind: Kind::Requirement,
                        key: m.as_str().to_owned(),
                        def: false,
                        line: ln,
                        col: m.start(),
                    });
                }
            }
            for m in g.issue_key.find_iter(&prose) {
                if !m.as_str().starts_with("AD-") {
                    out.push(Occ {
                        kind: Kind::IssueKey,
                        key: m.as_str().to_owned(),
                        def: false,
                        line: ln,
                        col: m.start(),
                    });
                }
            }
        }
        let trimmed = line.trim_start();
        let def_line = is_state
            && (trimmed.starts_with('#') || trimmed.starts_with("- ") || trimmed.starts_with('|'));
        let mut first = true;
        for m in g.decision.find_iter(&prose) {
            let lead = prose[..m.start()]
                .trim_start_matches(['#', '-', '*', '|', ' '])
                .is_empty();
            out.push(Occ {
                kind: Kind::Decision,
                key: m.as_str().to_owned(),
                def: def_line && first && lead,
                line: ln,
                col: m.start(),
            });
            first = false;
        }
        for c in code.iter().chain(std::iter::once(&prose)) {
            for m in g.file_line.find_iter(c) {
                out.push(Occ {
                    kind: Kind::FileLine,
                    key: m.as_str().replace('\\', "/"),
                    def: false,
                    line: ln,
                    col: 0,
                });
            }
        }
        for c in g.link.captures_iter(&prose) {
            let target = c.get(1).unwrap().as_str();
            if !target.starts_with("http") {
                out.push(Occ {
                    kind: Kind::Link,
                    key: target.to_owned(),
                    def: false,
                    line: ln,
                    col: 0,
                });
            }
        }
    }
    out
}

fn schema(db: &Connection, refs: bool) {
    db.execute_batch(
        "CREATE TABLE projects (id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE instances (id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL, key TEXT);
         CREATE TABLE fts_docs (id INTEGER PRIMARY KEY, content_hash TEXT UNIQUE NOT NULL);
         CREATE TABLE file_docs (instance_id INTEGER NOT NULL, name TEXT NOT NULL,
                                 doc_id INTEGER NOT NULL REFERENCES fts_docs(id),
                                 PRIMARY KEY (instance_id, name));
         CREATE INDEX file_docs_doc ON file_docs(doc_id);
         CREATE VIRTUAL TABLE fts USING fts5(heading, body, doc_id UNINDEXED, line UNINDEXED,
                                             tokenize = 'unicode61 remove_diacritics 2');",
    )
    .unwrap();
    if refs {
        db.execute_batch(
            "CREATE TABLE refs (doc_id INTEGER NOT NULL, kind INTEGER NOT NULL, key TEXT NOT NULL,
                                role INTEGER NOT NULL, line INTEGER NOT NULL, col INTEGER);
             CREATE INDEX refs_by_key ON refs(kind, key);
             CREATE INDEX refs_by_doc ON refs(doc_id);",
        )
        .unwrap();
    }
}

fn sections(text: &str) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = vec![(String::new(), String::new(), 1)];
    let mut fence = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        if !fence && line.starts_with('#') {
            out.push((
                line.trim_start_matches('#').trim().to_owned(),
                String::new(),
                i + 1,
            ));
        } else if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out
}

/// Indexes one file: FTS rows and, when `g` is given, reference rows, both keyed by the
/// deduplicated document. Returns (fts rows, ref rows) inserted.
fn index_file(
    db: &Connection,
    g: Option<&Grammar>,
    instance: i64,
    name: &str,
    text: &str,
    is_state: bool,
) -> (usize, usize) {
    let hash = format!("{:032x}", xxhash_rust::xxh3::xxh3_128(text.as_bytes()));
    let existing: Option<i64> = db
        .query_row(
            "SELECT id FROM fts_docs WHERE content_hash = ?1",
            [&hash],
            |r| r.get(0),
        )
        .ok();
    let doc = match existing {
        Some(id) => {
            db.execute(
                "INSERT OR REPLACE INTO file_docs VALUES (?1, ?2, ?3)",
                params![instance, name, id],
            )
            .unwrap();
            return (0, 0);
        }
        None => {
            db.execute("INSERT INTO fts_docs (content_hash) VALUES (?1)", [&hash])
                .unwrap();
            db.last_insert_rowid()
        }
    };
    let mut n_fts = 0;
    if name.ends_with(".md") {
        let mut st = db
            .prepare_cached("INSERT INTO fts (heading, body, doc_id, line) VALUES (?1, ?2, ?3, ?4)")
            .unwrap();
        for (h, b, l) in sections(text) {
            st.execute(params![h, b, doc, l as i64]).unwrap();
            n_fts += 1;
        }
    }
    let mut n_refs = 0;
    if let Some(g) = g {
        let mut st = db
            .prepare_cached("INSERT INTO refs VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .unwrap();
        for o in extract(g, name, text, is_state) {
            let col = if std::env::var("NOCOL").is_ok() {
                None
            } else {
                Some(o.col as i64)
            };
            st.execute(params![
                doc,
                o.kind as i64,
                o.key,
                i64::from(!o.def),
                o.line as i64,
                col
            ])
            .unwrap();
            n_refs += 1;
        }
    }
    db.execute(
        "INSERT OR REPLACE INTO file_docs VALUES (?1, ?2, ?3)",
        params![instance, name, doc],
    )
    .unwrap();
    (n_fts, n_refs)
}

fn pct(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    (at(0.5), at(0.95))
}

fn time<F: FnMut() -> usize>(reps: usize, mut f: F) -> (f64, f64, usize) {
    let mut v = Vec::new();
    let mut n = 0;
    for _ in 0..reps {
        let t = Instant::now();
        n = f();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (p50, p95) = pct(v);
    (p50, p95, n)
}

fn build(
    g: Option<&Grammar>,
    corpus: &[(i64, usize, &'static str, String, bool)],
) -> (Connection, f64, usize, usize) {
    let db = Connection::open_in_memory().unwrap();
    schema(&db, g.is_some());
    for p in 0..PROJECTS {
        db.execute(
            "INSERT INTO projects VALUES (?1, ?2)",
            params![p as i64, format!("p{p}")],
        )
        .unwrap();
    }
    let t = Instant::now();
    let tx = db.unchecked_transaction().unwrap();
    let (mut f, mut r) = (0, 0);
    for (inst, project, name, text, state) in corpus {
        tx.execute(
            "INSERT OR IGNORE INTO instances VALUES (?1, ?2, NULL)",
            params![inst, *project as i64],
        )
        .unwrap();
        let (a, b) = index_file(&tx, g, *inst, name, text, *state);
        f += a;
        r += b;
    }
    tx.commit().unwrap();
    (db, t.elapsed().as_secs_f64() * 1000.0, f, r)
}

fn size(db: &Connection) -> i64 {
    db.execute_batch("VACUUM").unwrap();
    db.query_row(
        "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn synthetic() {
    let mut rng = Rng(0x005e_ed0f_5ec5);
    let mut specs = Vec::new();
    for p in 0..PROJECTS {
        for n in 0..SPECS_PER_PROJECT {
            specs.push(Spec {
                project: p,
                key: key_of(p, n),
                prefix: PREFIXES[rng.below(PREFIXES.len())],
            });
        }
    }
    let mut corpus: Vec<(i64, usize, &'static str, String, bool)> = Vec::new();
    let mut text_bytes = 0usize;
    for (i, s) in specs.iter().enumerate() {
        for (name, text) in files(&mut rng, s, &specs) {
            text_bytes += text.len();
            corpus.push((i as i64 + 1, s.project, name, text, false));
        }
    }
    // STATE.md of each project, as a file of a pseudo-instance (id 10_000 + project).
    for p in 0..PROJECTS {
        let t = state_md(p);
        text_bytes += t.len();
        corpus.push((10_000 + p as i64, p, "STATE.md", t, true));
    }
    let files_n = corpus.len();
    let g = Grammar::exban();

    // Extraction alone.
    let t = Instant::now();
    let mut occ = 0usize;
    let mut kinds: HashMap<Kind, usize> = HashMap::new();
    for (_, _, name, text, state) in &corpus {
        for o in extract(&g, name, text, *state) {
            occ += 1;
            *kinds.entry(o.kind).or_default() += 1;
        }
    }
    let extract_ms = t.elapsed().as_secs_f64() * 1000.0;

    let (base, base_ms, fts_rows, _) = build(None, &corpus);
    let base_size = size(&base);
    let (db, full_ms, _, ref_rows) = build(Some(&g), &corpus);
    let full_size = size(&db);
    let refs_size: i64 = db
        .query_row(
            "SELECT SUM(pgsize) FROM dbstat WHERE name IN ('refs', 'refs_by_key', 'refs_by_doc')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1);

    println!(
        "corpus: {} projects, {} specs, {files_n} files, {:.1} MB of text",
        PROJECTS,
        specs.len(),
        text_bytes as f64 / 1e6
    );
    println!(
        "extraction only: {extract_ms:.0} ms for {occ} occurrences ({:.0} per file); by kind: {:?}",
        occ as f64 / files_n as f64,
        {
            let mut v: Vec<_> = kinds.iter().map(|(k, n)| (format!("{k:?}"), *n)).collect();
            v.sort();
            v
        }
    );
    println!(
        "full index without refs: {base_ms:.0} ms, {fts_rows} FTS rows, {:.1} MB",
        base_size as f64 / 1e6
    );
    println!(
        "full index with refs:    {full_ms:.0} ms, {ref_rows} ref rows, {:.1} MB (+{:.1} MB, dbstat refs+indexes {:.1} MB = {:.2}x the text)",
        full_size as f64 / 1e6,
        (full_size - base_size) as f64 / 1e6,
        refs_size as f64 / 1e6,
        refs_size as f64 / text_bytes as f64
    );

    // Reindex one file (design.md of spec 7): delete its refs and FTS rows, insert new ones.
    let (p50, p95, _) = time(30, || {
        let tx = db.unchecked_transaction().unwrap();
        let (_, _, name, text, _) = &corpus[7 * 7 + 1];
        let edited = format!("{text}\nMais uma linha com AD-001 e PAX-101.\n");
        let old: i64 = tx
            .query_row(
                "SELECT doc_id FROM file_docs WHERE instance_id = 8 AND name = ?1",
                [name],
                |r| r.get(0),
            )
            .unwrap();
        tx.execute(
            "DELETE FROM file_docs WHERE instance_id = 8 AND name = ?1",
            [name],
        )
        .unwrap();
        tx.execute(
            "DELETE FROM refs WHERE doc_id = ?1 AND ?1 NOT IN (SELECT doc_id FROM file_docs)",
            [old],
        )
        .unwrap();
        tx.execute(
            "DELETE FROM fts WHERE doc_id = ?1 AND ?1 NOT IN (SELECT doc_id FROM file_docs)",
            [old],
        )
        .unwrap();
        tx.execute(
            "DELETE FROM fts_docs WHERE id = ?1 AND id NOT IN (SELECT doc_id FROM file_docs)",
            [old],
        )
        .unwrap();
        let (_, r) = index_file(&tx, Some(&g), 8, name, &edited, false);
        tx.rollback().unwrap();
        r
    });
    println!("reindex one file (refs + FTS, rolled back): p50 {p50:.2} ms, p95 {p95:.2} ms");

    // Query 1: uses of a requirement id inside one instance (REF-03 scope: same spec).
    let s = &specs[42];
    let key1 = format!("{}-03", s.prefix);
    let (p50, p95, n) = time(30, || {
        let mut st = db
            .prepare_cached(
                "SELECT f.name, r.line, r.role FROM refs r JOIN file_docs f ON f.doc_id = r.doc_id
             WHERE r.kind = 0 AND r.key = ?1 AND f.instance_id = ?2 ORDER BY f.name, r.line",
            )
            .unwrap();
        st.query_map(params![key1, 43i64], |r| r.get::<_, String>(0))
            .unwrap()
            .count()
    });
    let everywhere: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM refs WHERE kind = 0 AND key = ?1",
            [&key1],
            |r| r.get(0),
        )
        .unwrap();
    println!(
        "query id {key1} in its spec: p50 {p50:.2} ms, p95 {p95:.2} ms, {n} rows (the same id in the whole workspace: {everywhere} rows)"
    );

    // Query 2: an issue key across the workspace, with project of each citing instance.
    let key2 = specs[3].key.clone();
    let (p50, p95, n) = time(30, || {
        let mut st = db
            .prepare_cached(
                "SELECT i.project_id, f.instance_id, f.name, r.line FROM refs r
             JOIN file_docs f ON f.doc_id = r.doc_id JOIN instances i ON i.id = f.instance_id
             WHERE r.kind = 1 AND r.key = ?1 ORDER BY i.project_id, f.instance_id, f.name, r.line",
            )
            .unwrap();
        st.query_map([&key2], |r| r.get::<_, i64>(0))
            .unwrap()
            .count()
    });
    println!("query issue key {key2} in the workspace: p50 {p50:.2} ms, p95 {p95:.2} ms, {n} rows");

    // Query 3: a decision in its project (STATE.md definition + uses in the project's specs).
    let (p50, p95, n) = time(30, || {
        let mut st = db.prepare_cached(
            "SELECT f.instance_id, f.name, r.line, r.role FROM refs r
             JOIN file_docs f ON f.doc_id = r.doc_id JOIN instances i ON i.id = f.instance_id
             WHERE r.kind = 2 AND r.key = 'AD-007' AND i.project_id = 4 ORDER BY r.role, f.instance_id, r.line").unwrap();
        st.query_map([], |r| r.get::<_, i64>(0)).unwrap().count()
    });
    println!("query AD-007 in project 4: p50 {p50:.2} ms, p95 {p95:.2} ms, {n} rows");

    // Requirement-shaped tokens in prose that the spec does not define (noise if counted as uses).
    let mut defined: HashMap<i64, HashSet<String>> = HashMap::new();
    let mut st = db.prepare("SELECT f.instance_id, r.key FROM refs r JOIN file_docs f ON f.doc_id = r.doc_id WHERE r.kind = 0 AND r.role = 0").unwrap();
    for row in st
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .unwrap()
    {
        let (i, k) = row.unwrap();
        defined.entry(i).or_default().insert(k);
    }
    let mut st = db.prepare("SELECT f.instance_id, f.name, r.key FROM refs r JOIN file_docs f ON f.doc_id = r.doc_id WHERE r.kind = 0 AND r.role = 1").unwrap();
    let (mut total, mut undefined) = (0, 0);
    for row in st
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap()
    {
        let (i, _, k) = row.unwrap();
        total += 1;
        if !defined.get(&i).is_some_and(|d| d.contains(&k)) {
            undefined += 1;
        }
    }
    println!(
        "requirement-shaped uses: {total}, of which {undefined} not defined in their own spec"
    );
}

/// Counts what the grammar matches in real spec folders, without writing anything.
fn scan(root: &Path) {
    let g = Grammar::exban();
    let mut folders = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if p.is_dir() && !matches!(n.as_str(), "node_modules" | "target" | ".git" | "dist") {
                if p.join("spec.md").is_file()
                    && p.parent().is_some_and(|x| x.ends_with("features"))
                {
                    folders.push(p.clone());
                }
                stack.push(p);
            }
        }
    }
    folders.sort();
    for f in folders {
        let spec = std::fs::read_to_string(f.join("spec.md")).unwrap_or_default();
        let defs: HashSet<String> = extract(&g, "spec.md", &spec, false)
            .into_iter()
            .filter(|o| o.def)
            .map(|o| o.key)
            .collect();
        let mut undefined: HashMap<String, usize> = HashMap::new();
        let mut structured_undefined = 0;
        let (mut uses, mut keys) = (0, 0);
        for name in [
            "spec.md",
            "design.md",
            "tasks.md",
            "summary.md",
            "validation.md",
        ] {
            let Ok(text) = std::fs::read_to_string(f.join(name)) else {
                continue;
            };
            for o in extract(&g, name, &text, false) {
                match o.kind {
                    Kind::Requirement if !o.def => {
                        uses += 1;
                        if !defs.contains(&o.key) {
                            *undefined.entry(o.key.clone()).or_default() += 1;
                            let line = text.lines().nth(o.line - 1).unwrap_or("");
                            if line.starts_with("**Requirement**")
                                || (name == "validation.md" && line.starts_with('|'))
                            {
                                structured_undefined += 1;
                            }
                        }
                    }
                    Kind::IssueKey => keys += 1,
                    _ => {}
                }
            }
        }
        let mut top: Vec<_> = undefined.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let n: usize = top.iter().map(|x| x.1).sum();
        println!(
            "{}: {} ids defined, {uses} id-shaped uses in prose and fields, {n} not defined in this spec ({structured_undefined} in **Requirement** or validation), {keys} issue-key-shaped; most frequent undefined: {:?}",
            f.file_name().unwrap().to_string_lossy(),
            defs.len(),
            &top[..top.len().min(8)]
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("scan") => scan(Path::new(args.get(2).expect("folder"))),
        _ => synthetic(),
    }
}
