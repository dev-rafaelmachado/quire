#![allow(clippy::unwrap_used)] // test-only crate

//! Status strip of a copy (A4, BAR-07, TEC-10): the counter of files read (CI) and the latency of
//! building the strip of the biggest spec, lint included (by hand). Synthetic data only.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, InstanceInfo};
use quire_core::lint::{self, Levels, SpecInput};
use quire_core::status::{self, GateStatus, StatusSource, StatusStats, TasksStatus};

const REPOS: usize = 10;
const SPECS: usize = 30;
const BIG_TASKS: usize = 200;
const BIG_GATES: usize = 1000;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn spec_dir(repo: &Path, folder: &str) -> PathBuf {
    repo.join(".specs/features").join(folder)
}

fn repo_name(r: usize) -> String {
    format!("acme-{r:02}")
}

fn folder(r: usize, s: usize) -> String {
    format!("demo-{r}{s:02}-spec")
}

fn spec(dir: &Path, n: usize) {
    write(
        &dir.join("spec.md"),
        &format!("# DEMO-{n:03} — Spec {n}\n\n**Status:** Em andamento\n"),
    );
    // A third without tasks.md, a fifth without gates.jsonl: the strip says so without reading.
    if !n.is_multiple_of(3) {
        write(
            &dir.join("tasks.md"),
            "### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n- [ ] T2: b\n",
        );
    }
    if !n.is_multiple_of(5) {
        write(
            &dir.join("gates.jsonl"),
            "{\"ts\":\"2026-03-01T10:00:00Z\",\"level\":\"fase\",\"status\":\"pass\",\"head\":\"a1b2c3d\"}\n",
        );
    }
}

/// The biggest spec: 200 tasks (only the last one pending, so R1 walks them all) and 1000 gate
/// records, as in the TEC-10 fixture of the triage.
fn big_spec(dir: &Path) {
    let mut tasks = String::new();
    for phase in 0..10 {
        tasks.push_str(&format!("### Fase {}: Parte {phase}\n", phase + 1));
        for t in 0..BIG_TASKS / 10 {
            let n = phase * 20 + t + 1;
            let mark = if n == BIG_TASKS { ' ' } else { 'x' };
            tasks.push_str(&format!("- [{mark}] T{n}: tarefa {n} ({n:07x})\n"));
        }
    }
    write(&dir.join("tasks.md"), &tasks);
    let gates: String = (0..BIG_GATES)
        .map(|i| {
            format!(
                "{{\"ts\":\"2026-03-01T{:02}:{:02}:00Z\",\"level\":\"fase\",\"cmd\":\"make check\",\"status\":\"{}\",\"head\":\"{:07x}\"}}\n",
                (i / 60) % 24,
                i % 60,
                if i.is_multiple_of(2) { "pass" } else { "fail" },
                i % BIG_TASKS + 1
            )
        })
        .collect();
    write(&dir.join("gates.jsonl"), &gates);
}

struct Workspace {
    _tmp: tempfile::TempDir,
    config: Config,
    index: Index,
}

/// 10 repositories × 30 specs = 300 specs, the biggest with 200 tasks and 1000 gate records.
fn workspace() -> Workspace {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let mut names = vec![];
    for r in 0..REPOS {
        let repo = ws.join(repo_name(r));
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        names.push(repo_name(r));
        for s in 0..SPECS {
            spec(&spec_dir(&repo, &folder(r, s)), r * 100 + s);
        }
    }
    big_spec(&spec_dir(
        &ws.join(repo_name(REPOS - 1)),
        &folder(REPOS - 1, SPECS - 1),
    ));
    let text: String = names
        .iter()
        .map(|p| format!("[projects.{p}]\npreset = \"exban\"\n"))
        .collect();
    let config = Config::parse(&text).unwrap();
    let mut index = Index::open_in_memory().unwrap();
    index
        .reconcile(
            std::slice::from_ref(&ws),
            &config,
            &mut GitResolver::new(),
            |_| {},
        )
        .unwrap();
    Workspace {
        _tmp: tmp,
        config,
        index,
    }
}

fn copies(w: &Workspace) -> Vec<InstanceInfo> {
    let mut out = vec![];
    for p in w.index.list().unwrap() {
        for s in &p.specs {
            for i in &s.instances {
                out.push(w.index.instance_info(i.id).unwrap().unwrap());
            }
        }
    }
    out
}

/// What the app does when a spec opens: `get_spec_status` (tasks and gates).
fn strip(w: &Workspace, info: &InstanceInfo) -> (status::SpecStatus, StatusStats) {
    let has = |name: &str| info.files.iter().any(|f| f.0 == name);
    status::read(&StatusSource {
        dir: &info.path,
        repo_root: &info.repo_root,
        preset: w.config.preset_for(&info.project_name),
        has_tasks: has("tasks.md"),
        has_gates: has("gates.jsonl"),
    })
}

/// The lint the problems panel runs for the open copy (`lint_spec`), whose count the strip shows.
fn lint_copy(w: &Workspace, info: &InstanceInfo) -> usize {
    let preset = w.config.preset_for(&info.project_name);
    let folder = info
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let (levels, _) = Levels::resolve(&w.config, &info.project_name, &preset.name, &folder);
    lint::lint(
        &SpecInput::read(&info.path, &info.repo_root),
        preset,
        &levels,
    )
    .len()
}

fn big(w: &Workspace) -> InstanceInfo {
    let name = folder(REPOS - 1, SPECS - 1);
    copies(w)
        .into_iter()
        .find(|i| i.path.ends_with(&name))
        .unwrap()
}

/// BAR-07 / TEC-10 counter (CI): the strip of any copy reads at most `tasks.md` and
/// `gates.jsonl`, and only the ones the index lists (budget: `files_read <= 3`).
#[test]
fn tec10_strip_reads_at_most_two_files() {
    let w = workspace();
    let all = copies(&w);
    assert_eq!(all.len(), REPOS * SPECS);
    let mut most = 0;
    for info in &all {
        let has = |name: &str| info.files.iter().any(|f| f.0 == name);
        let (s, stats) = strip(&w, info);
        let expected = usize::from(has("tasks.md")) + usize::from(has("gates.jsonl"));
        assert_eq!(stats.files_read, expected, "{}", info.path.display());
        assert!(stats.files_read <= 3);
        most = most.max(stats.files_read);
        if !has("tasks.md") {
            assert_eq!(s.tasks, TasksStatus::Missing);
        }
        if !has("gates.jsonl") {
            assert_eq!(s.gate, GateStatus::Missing);
        }
    }
    assert_eq!(most, 2);

    let (s, _) = strip(&w, &big(&w));
    let TasksStatus::Read { done, total, next } = s.tasks else {
        panic!("{:?}", s.tasks)
    };
    assert_eq!((done, total), (199, 200));
    assert_eq!(next.unwrap().id, format!("T{BIG_TASKS}"));
    let GateStatus::Read { runs, last } = s.gate else {
        panic!("{:?}", s.gate)
    };
    assert_eq!(runs, 1000);
    // The newest record by date is the last line (16:39 on the same day).
    assert_eq!(last.line, 1000);
}

fn stats(mut v: Vec<Duration>) -> (f64, f64) {
    v.sort_unstable();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let p95 = v[(v.len() * 95).div_ceil(100) - 1];
    (ms(v[v.len() / 2]), ms(p95))
}

/// TEC-10 latency of the strip, for the journal (budget proposed in design.md: p95 ≤ 50 ms):
/// `cargo test --release -p quire-core --test status -- --ignored --nocapture`.
/// Start: the copy's index record in hand; end: tasks, gate and lint count computed.
#[test]
#[ignore = "timing: run by hand in release mode"]
fn tec10_strip_timing() {
    const REPS: usize = 20;
    let w = workspace();
    let info = big(&w);
    let once = || {
        let t = Instant::now();
        let (_, st) = strip(&w, &info);
        let status_only = t.elapsed();
        let problems = lint_copy(&w, &info);
        let with_lint = t.elapsed();
        assert_eq!(st.files_read, 2);
        (status_only, with_lint, problems)
    };
    let _ = once(); // warmup, discarded
    let runs: Vec<(Duration, Duration, usize)> = (0..REPS).map(|_| once()).collect();
    let (sm, sp) = stats(runs.iter().map(|r| r.0).collect());
    let (lm, lp) = stats(runs.iter().map(|r| r.1).collect());
    eprintln!(
        "TEC-10 A4 (300 specs, biggest: {BIG_TASKS} tasks, {BIG_GATES} gates; {REPS} reps): \
         tasks+gate median {sm:.2} ms p95 {sp:.2} ms; with lint median {lm:.2} ms p95 {lp:.2} ms \
         ({} problems)",
        runs[0].2
    );
}
