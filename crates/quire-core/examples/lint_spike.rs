//! T8 spike (v0.3, disposable): cost of linting specs from disk (LNT-08).
//!
//! Writes ~300 synthetic specs in 10 repositories to a temporary folder (spec, design, tasks,
//! summary, validation, research and notes, plus a `STATE.md` and a few source files per
//! repository) and runs a prototype of the LNT-02 rules on them, reading every file from disk
//! and parsing with the real `quire_core::parse`, as the `quire lint` and the app would. Measures
//! the first spec (cold), one spec (warm, p50/p95), all specs in sequence and in parallel, and
//! the peak memory. No real data; nothing outside the temporary folder is written.
//!
//! ```text
//! cargo run --release -p quire-core --example lint_spike
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use quire_core::parse;
use regex::Regex;

const REPOS: usize = 10;
const SPECS_PER_REPO: usize = 30;
const CRITERIA: usize = 15;
const TASKS: usize = 12;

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
        const W: &[&str] = &[
            "ação",
            "tarefa",
            "critério",
            "índice",
            "revisão",
            "agente",
            "commit",
            "fase",
            "pasta",
            "arquivo",
            "busca",
            "cópia",
            "versão",
            "token",
            "risco",
        ];
        (0..n)
            .map(|_| W[self.below(W.len())])
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes the workspace; returns the spec folders.
fn workspace(root: &Path) -> Vec<PathBuf> {
    let mut rng = Rng(0x0011_7700_5eed);
    let mut folders = Vec::new();
    for r in 0..REPOS {
        let repo = root.join(format!("repo{r}"));
        fs::create_dir_all(repo.join(".git")).unwrap();
        let mut state = String::from("# Decisões\n\n");
        for a in 1..=20 {
            state.push_str(&format!("## AD-{a:03}: decisão\n\nTexto.\n\n"));
        }
        write(&repo.join(".specs/STATE.md"), &state);
        for f in 0..30 {
            write(
                &repo.join(format!("src/mod{f}.rs")),
                &"fn x() {}\n".repeat(200),
            );
        }
        for s in 0..SPECS_PER_REPO {
            let key = format!("R{r}X-{}", 100 + s);
            let prefix = ["TOK", "RTL", "INV", "SEG", "PAG"][rng.below(5)];
            let dir = repo.join(format!(".specs/features/{}-spec", key.to_lowercase()));
            let mut spec =
                format!("# {key} — título\n\n**Status:** Em andamento\n\n## Histórias\n\n");
            for c in 1..=CRITERIA {
                spec.push_str(&format!(
                    "{c}. QUANDO {} ENTÃO {}. <!-- {prefix}-{c:02} -->\n",
                    rng.words(8),
                    rng.words(10)
                ));
            }
            spec.push_str(&format!("\n## Notas\n\nVer [design](design.md#notas), AD-{:03}, `src/mod{}.rs:{}` e TD-{:02}.\n", 1 + rng.below(22), rng.below(32), 1 + rng.below(240), rng.below(40)));
            let mut tasks = String::from("# Tarefas\n\n");
            let mut done_per_phase = Vec::new();
            for p in 1..=3 {
                tasks.push_str(&format!(
                    "### Fase {p}: Fase {p}\n\n```\nT{} → T{}\n```\n\n",
                    (p - 1) * 4 + 1,
                    p * 4
                ));
                let mut done = 0;
                for t in (p - 1) * 4 + 1..=p * 4 {
                    let d = rng.below(2) == 0;
                    done += usize::from(d);
                    tasks.push_str(&format!(
                        "- [{}] T{t}: {} (a1b2c3d)\n",
                        if d { "x" } else { " " },
                        rng.words(4)
                    ));
                }
                done_per_phase.push(done);
                tasks.push('\n');
            }
            tasks.push_str("## Detalhamento\n");
            for t in 1..=TASKS {
                let missing = rng.below(25) == 0;
                tasks.push_str(&format!(
                    "\n### T{t}: {}\n\n**What**: {}\n**Depende de**: T{}\n{}**Pronto quando**:\n\n- {}\n",
                    rng.words(3),
                    rng.words(12),
                    if rng.below(40) == 0 { 99 } else { t.max(2) - 1 },
                    if missing { String::new() } else { format!("**Requirement**: {prefix}-{:02}, {prefix}-{:02}\n", 1 + rng.below(CRITERIA + 1), 1 + rng.below(CRITERIA)) },
                    rng.words(8)
                ));
            }
            let mut summary = format!(
                "# {key}\n\n## Fases\n\n<!-- progress:start -->\n| Fase | Repositório | Tarefas |\n|---|---|---|\n"
            );
            for (p, d) in done_per_phase.iter().enumerate() {
                let shown = if rng.below(10) == 0 { d + 1 } else { *d };
                summary.push_str(&format!(
                    "| {}: Fase {} | repo{r} | {shown}/4 |\n",
                    p + 1,
                    p + 1
                ));
            }
            summary.push_str("<!-- progress:end -->\n\n## Journal\n\n");
            for _ in 0..30 {
                summary.push_str(&format!(
                    "- 2026-11-17 · dev · {} {prefix}-{:02}\n",
                    rng.words(14),
                    1 + rng.below(CRITERIA)
                ));
            }
            let mut validation = String::from(
                "## Validação: x - PASS ✅\n\n| ID | Resultado | Evidência | Status |\n|---|---|---|---|\n",
            );
            for c in 1..=CRITERIA - 2 {
                validation.push_str(&format!(
                    "| {prefix}-{c:02} | {} | `src/mod{}.rs:{}` | PASS |\n",
                    rng.words(5),
                    rng.below(32),
                    1 + rng.below(220)
                ));
            }
            write(&dir.join("spec.md"), &spec);
            write(&dir.join("tasks.md"), &tasks);
            write(&dir.join("summary.md"), &summary);
            write(&dir.join("validation.md"), &validation);
            for (name, n) in [
                ("design.md", 9_000),
                ("research.md", 3_000),
                ("notes.md", 1_500),
            ] {
                let mut text = String::from("# Doc\n\n## Notas\n\n");
                while text.len() < n {
                    text.push_str(&format!(
                        "{} AD-{:03} [x](spec.md) `src/mod{}.rs:{}`.\n\n",
                        rng.words(20),
                        1 + rng.below(22),
                        rng.below(32),
                        1 + rng.below(240)
                    ));
                }
                write(&dir.join(name), &text);
            }
            folders.push(dir);
        }
    }
    folders
}

struct Problem {
    rule: &'static str,
    file: &'static str,
    line: usize,
}

struct Rules {
    id: Regex,
    decision: Regex,
    file_line: Regex,
    link: Regex,
}

fn repo_root(folder: &Path) -> &Path {
    folder
        .ancestors()
        .find(|a| a.join(".git").exists())
        .unwrap()
}

fn anchors(md: &str) -> HashSet<String> {
    md.lines()
        .filter(|l| l.starts_with('#'))
        .map(|l| {
            l.trim_start_matches('#')
                .trim()
                .to_lowercase()
                .replace(' ', "-")
        })
        .collect()
}

/// The prototype of the LNT-02 rules on one spec folder, reading everything from disk.
fn lint(
    r: &Rules,
    folder: &Path,
    state_cache: &mut HashMap<PathBuf, HashSet<String>>,
) -> Vec<Problem> {
    let mut out = Vec::new();
    let read = |n: &str| fs::read_to_string(folder.join(n)).ok();
    let spec = read("spec.md").unwrap_or_default();
    let defs = parse::ids(&spec, &r.id);
    let mut seen = HashSet::new();
    for d in &defs {
        if !seen.insert(d.id.clone()) {
            out.push(Problem {
                rule: "duplicate-id",
                file: "spec.md",
                line: d.line,
            });
        }
    }
    let tasks_md = read("tasks.md");
    let mut cited = HashSet::new();
    if let Some(t) = &tasks_md {
        let doc = parse::tasks(t, Some(&r.id));
        let ids: HashSet<&str> = doc
            .phases
            .iter()
            .flat_map(|p| p.tasks.iter().map(|t| t.id.as_str()))
            .collect();
        for d in &doc.details {
            let field = |n: &str| d.fields.iter().find(|f| f.name == n);
            match field("Requirement") {
                None => out.push(Problem {
                    rule: "task-without-requirement",
                    file: "tasks.md",
                    line: d.line,
                }),
                Some(f) => {
                    for id in parse::ids::ids_in_text(&f.text, &r.id) {
                        if !seen.contains(&id) {
                            out.push(Problem {
                                rule: "unknown-id",
                                file: "tasks.md",
                                line: d.line,
                            });
                        }
                        cited.insert(id);
                    }
                }
            }
            if field("Pronto quando").is_none() {
                out.push(Problem {
                    rule: "task-without-done-when",
                    file: "tasks.md",
                    line: d.line,
                });
            }
            if let Some(f) = field("Depende de") {
                for dep in f
                    .text
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| w.starts_with('T') && w.len() > 1)
                {
                    if !ids.contains(dep) {
                        out.push(Problem {
                            rule: "unknown-dependency",
                            file: "tasks.md",
                            line: d.line,
                        });
                    }
                }
            }
        }
        for d in &defs {
            if !cited.contains(&d.id) {
                out.push(Problem {
                    rule: "criterion-without-task",
                    file: "spec.md",
                    line: d.line,
                });
            }
        }
        if let Some(summary) = read("summary.md") {
            for (row, phase) in parse::summary_progress(&summary).iter().zip(&doc.phases) {
                let done = phase.tasks.iter().filter(|t| t.done).count() as u32;
                if row.done != done || row.total != phase.tasks.len() as u32 {
                    out.push(Problem {
                        rule: "progress-mismatch",
                        file: "summary.md",
                        line: row.line,
                    });
                }
            }
        }
    }
    if let Some(v) = read("validation.md") {
        let rows: HashSet<String> = v
            .lines()
            .filter(|l| l.starts_with('|'))
            .filter_map(|l| r.id.find(l).map(|m| m.as_str().to_owned()))
            .collect();
        for d in &defs {
            if !rows.contains(&d.id) {
                out.push(Problem {
                    rule: "criterion-without-evidence",
                    file: "spec.md",
                    line: d.line,
                });
            }
        }
    }
    let root = repo_root(folder);
    let state = state_cache.entry(root.to_path_buf()).or_insert_with(|| {
        let s = fs::read_to_string(root.join(".specs/STATE.md")).unwrap_or_default();
        s.lines()
            .filter(|l| l.starts_with('#'))
            .filter_map(|l| r.decision.find(l).map(|m| m.as_str().to_owned()))
            .collect()
    });
    let mut lines_of: HashMap<PathBuf, usize> = HashMap::new();
    for name in [
        "spec.md",
        "design.md",
        "tasks.md",
        "summary.md",
        "validation.md",
        "research.md",
        "notes.md",
    ] {
        let Some(text) = read(name) else { continue };
        let file: &'static str = name;
        for (i, line) in text.lines().enumerate() {
            for m in r.decision.find_iter(line) {
                if !state.contains(m.as_str()) {
                    out.push(Problem {
                        rule: "broken-reference",
                        file,
                        line: i + 1,
                    });
                }
            }
            for c in r.file_line.captures_iter(line) {
                let path = root.join(&c[1]);
                let want: usize = c[2].parse().unwrap();
                let have = *lines_of.entry(path.clone()).or_insert_with(|| {
                    fs::read_to_string(&path)
                        .map(|t| t.lines().count())
                        .unwrap_or(0)
                });
                if want > have {
                    out.push(Problem {
                        rule: "broken-reference",
                        file,
                        line: i + 1,
                    });
                }
            }
            for c in r.link.captures_iter(line) {
                let (target, anchor) = c[1]
                    .split_once('#')
                    .map_or((&c[1], None), |(a, b)| (a, Some(b)));
                match fs::read_to_string(folder.join(target)) {
                    Err(_) => out.push(Problem {
                        rule: "dead-link",
                        file,
                        line: i + 1,
                    }),
                    Ok(t) => {
                        if anchor.is_some_and(|a| !anchors(&t).contains(a)) {
                            out.push(Problem {
                                rule: "dead-link",
                                file,
                                line: i + 1,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

fn peak_kb() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse().ok())
        })
        .unwrap_or(0)
}

fn main() {
    let tmp = tempfile::tempdir().unwrap();
    let t = Instant::now();
    let folders = workspace(tmp.path());
    println!(
        "workspace: {} specs in {REPOS} repositories, written in {:.0} ms",
        folders.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    let mem0 = peak_kb();

    let t = Instant::now();
    let rules = Rules {
        id: Regex::new(r"[A-Z]{2,5}-\d{2}").unwrap(),
        decision: Regex::new(r"\bAD-\d{3}\b").unwrap(),
        file_line: Regex::new(r"`([\w./-]+\.[A-Za-z0-9]+):(\d+)`").unwrap(),
        link: Regex::new(r"\]\(([^)\s:]+)\)").unwrap(),
    };
    let mut cache = HashMap::new();
    let first = lint(&rules, &folders[0], &mut cache);
    println!(
        "first spec, cold (regexes compiled, STATE.md read): {:.2} ms, {} problems",
        t.elapsed().as_secs_f64() * 1000.0,
        first.len()
    );

    let mut v: Vec<f64> = Vec::new();
    for _ in 0..5 {
        for f in folders.iter().take(60) {
            let t = Instant::now();
            let _ = lint(&rules, f, &mut cache);
            v.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    println!(
        "one spec, warm: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        at(0.5),
        at(0.95),
        at(1.0)
    );

    let t = Instant::now();
    let mut cache = HashMap::new();
    let mut all: Vec<Problem> = Vec::new();
    for f in &folders {
        all.extend(lint(&rules, f, &mut cache));
    }
    println!(
        "all {} specs in sequence: {:.0} ms, {} problems",
        folders.len(),
        t.elapsed().as_secs_f64() * 1000.0,
        all.len()
    );
    let mut by_rule: HashMap<&str, usize> = HashMap::new();
    for p in &all {
        *by_rule.entry(p.rule).or_default() += 1;
    }
    let mut by_rule: Vec<_> = by_rule.into_iter().collect();
    by_rule.sort();
    println!("problems by rule: {by_rule:?}");

    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let t = Instant::now();
    let chunk = folders.len().div_ceil(threads);
    let total: usize = std::thread::scope(|s| {
        let handles: Vec<_> = folders
            .chunks(chunk)
            .map(|c| {
                let rules = &rules;
                s.spawn(move || {
                    let mut cache = HashMap::new();
                    c.iter()
                        .map(|f| lint(rules, f, &mut cache).len())
                        .sum::<usize>()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });
    println!(
        "all specs on {threads} threads: {:.0} ms, {total} problems",
        t.elapsed().as_secs_f64() * 1000.0
    );
    println!(
        "peak memory: {} MB before linting, {} MB after",
        mem0 / 1024,
        peak_kb() / 1024
    );
    for p in all.iter().take(3) {
        println!("sample: {}:{}: {}", p.file, p.line, p.rule);
    }
}
