#![allow(clippy::unwrap_used)] // test-only crate

//! Triage engine on disk (A2a): loading through the index and `scope`, unreadable files
//! (TRG-08), R4 on the same copy (TRG-07) and the TEC-10 counters (TRG-09). Synthetic data only.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::Index;
use quire_core::triage::{
    CopySource, Origin, Queue, Resolution, SignalKind, Triage, UnknownCause, sources_from_index,
};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn append(path: &Path, text: &str) {
    let mut t = fs::read_to_string(path).unwrap();
    t.push_str(text);
    fs::write(path, t).unwrap();
}

fn reconcile(index: &mut Index, ws: &Path, config: &Config) {
    index
        .reconcile(&[ws.to_path_buf()], config, &mut GitResolver::new(), |_| {})
        .unwrap();
}

fn sources(index: &Index, config: &Config) -> Vec<CopySource> {
    sources_from_index(index, config).unwrap()
}

fn spec_dir(repo: &Path, folder: &str) -> PathBuf {
    repo.join(".specs/features").join(folder)
}

const SUMMARY_CLEAR: &str = "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** nenhum\n";

/// A spec with nothing to say: every input readable and clean.
fn quiet_spec(dir: &Path, n: usize) {
    write(
        &dir.join("spec.md"),
        &format!("# DEMO-{n:03} — Spec {n}\n\n**Status:** Em andamento\n"),
    );
    write(&dir.join("tasks.md"), "### Fase 1: Base\n- [ ] T1: a\n");
    write(&dir.join("summary.md"), SUMMARY_CLEAR);
    write(&dir.join("gates.jsonl"), "");
}

fn gate(ts: &str, status: &str, head: &str) -> String {
    format!(
        "{{\"ts\":\"{ts}\",\"level\":\"fase\",\"cmd\":\"make check\",\"status\":\"{status}\",\"head\":\"{head}\"}}\n"
    )
}

fn config(projects: &[&str], preset: &str) -> Config {
    let text: String = projects
        .iter()
        .map(|p| format!("[projects.{p}]\npreset = \"{preset}\"\n"))
        .collect();
    Config::parse(&text).unwrap()
}

fn kinds_of(q: &Queue, folder: &str) -> Vec<SignalKind> {
    q.groups
        .iter()
        .filter(|g| g.spec == folder)
        .flat_map(|g| g.copies.iter().flat_map(|c| &c.signals))
        .map(|s| s.kind)
        .collect()
}

/// TRG-01 on disk: one spec per signal, read through the index and `scope`.
#[test]
fn one_spec_per_signal_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("acme-ledger");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    for (i, folder) in [
        "quiet",
        "gate-failed",
        "lint-error",
        "blocked",
        "awaiting-review",
        "done-without-gate",
        "waiting-ci",
    ]
    .iter()
    .enumerate()
    {
        quiet_spec(&spec_dir(&repo, folder), i);
    }
    let d = |f: &str| spec_dir(&repo, f);
    write(
        &d("gate-failed").join("gates.jsonl"),
        &format!(
            "{}{{\"ts\":\"2026-03-01T11",
            gate("2026-03-01T10:00:00Z", "fail", "a1b2c3d")
        ),
    );
    write(
        &d("lint-error").join("tasks.md"),
        "### Fase 1: Base\n- [ ] T1: a\n\n## Detalhes\n\n### T1: a\n**Depende de:** T99\n",
    );
    write(
        &d("blocked").join("summary.md"),
        "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** falta acesso ao banco de testes\n",
    );
    write(
        &d("awaiting-review").join("tasks.md"),
        "### Fase 1: Base\n- [ ] T1 (aguardando revisão): a\n",
    );
    write(
        &d("done-without-gate").join("tasks.md"),
        "### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n- [x] T2: b (b2c3d4e)\n- [x] T3: sem commit\n",
    );
    write(
        &d("done-without-gate").join("gates.jsonl"),
        &gate("2026-03-01T10:00:00Z", "pass", "a1b2c3d"),
    );
    write(
        &d("waiting-ci").join("tasks.md"),
        "### Fase 1: Base\n- [ ] T1 (aguardando pipeline de CI): a\n",
    );
    let config = config(&["acme-ledger"], "exban");
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    let src = sources(&index, &config);
    let mut triage = Triage::new();
    let q = triage.refresh(&src);

    assert!(kinds_of(&q, "quiet").is_empty());
    assert_eq!(kinds_of(&q, "gate-failed"), [SignalKind::GateFailed]);
    assert_eq!(kinds_of(&q, "lint-error"), [SignalKind::LintError]);
    assert_eq!(kinds_of(&q, "blocked"), [SignalKind::Blocked]);
    assert_eq!(
        kinds_of(&q, "awaiting-review"),
        [SignalKind::AwaitingReview]
    );
    assert_eq!(
        kinds_of(&q, "done-without-gate"),
        [SignalKind::DoneWithoutGate]
    );
    assert!(kinds_of(&q, "waiting-ci").is_empty());
    assert_eq!(q.waiting.len(), 1);
    assert_eq!(q.unverifiable.len(), 1);
    // `changed` is not fed yet (A3c): unknown in every copy, never a reason.
    assert!(
        q.unknown
            .iter()
            .all(|u| u.kind == SignalKind::Changed && u.cause == UnknownCause::NotTracked)
    );
    assert_eq!(q.unknown.len(), src.len());
    // Lowest weight first.
    assert_eq!(q.groups[0].spec, "gate-failed");
}

/// TRG-02 on disk: the generic preset has no task grammar; gates and lint still count.
#[test]
fn generic_preset_leaves_task_results_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("demo-notes");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let dir = spec_dir(&repo, "notes-01");
    quiet_spec(&dir, 1);
    write(
        &dir.join("gates.jsonl"),
        &gate("2026-03-01T10:00:00Z", "fail", "a1b2c3d"),
    );
    let config = Config::default();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    let q = Triage::new().refresh(&sources(&index, &config));
    assert_eq!(kinds_of(&q, "notes-01"), [SignalKind::GateFailed]);
    let causes: Vec<(SignalKind, UnknownCause)> =
        q.unknown.iter().map(|u| (u.kind, u.cause)).collect();
    assert!(causes.contains(&(SignalKind::AwaitingReview, UnknownCause::NoTaskGrammar)));
    assert!(causes.contains(&(SignalKind::DoneWithoutGate, UnknownCause::NoTaskGrammar)));
}

/// TRG-08, TRG-03: a file that cannot be read is a reason with its cause; gates that cannot be
/// be read drop their conclusions. A link out of the worktree is excluded (C4a), not unreadable.
#[cfg(unix)]
#[test]
fn unreadable_files_are_reasons_with_a_cause() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("acme-ledger");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let dir = spec_dir(&repo, "locked");
    quiet_spec(&dir, 1);
    write(&dir.join("design.md"), "# Design\n");
    write(
        &dir.join("gates.jsonl"),
        &gate("2026-03-01T10:00:00Z", "fail", "a1b2c3d"),
    );
    let linked = spec_dir(&repo, "linked");
    quiet_spec(&linked, 2);
    let outside = tmp.path().join("outside.jsonl");
    write(&outside, &gate("2026-03-01T10:00:00Z", "fail", "a1b2c3d"));
    fs::remove_file(linked.join("gates.jsonl")).unwrap();
    std::os::unix::fs::symlink(&outside, linked.join("gates.jsonl")).unwrap();

    let config = config(&["acme-ledger"], "exban");
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    for f in ["design.md", "gates.jsonl"] {
        fs::set_permissions(dir.join(f), fs::Permissions::from_mode(0o000)).unwrap();
    }
    if fs::read(dir.join("design.md")).is_ok() {
        eprintln!("skipped: running with permission to read mode 000 files (root?)");
        return;
    }
    let q = Triage::new().refresh(&sources(&index, &config));
    for f in ["design.md", "gates.jsonl"] {
        fs::set_permissions(dir.join(f), fs::Permissions::from_mode(0o644)).unwrap();
    }
    let group = q.groups.iter().find(|g| g.spec == "locked").unwrap();
    let files: Vec<(&str, &str)> = group.copies[0]
        .signals
        .iter()
        .map(|s| match &s.origin {
            Origin::File { file, reason } => (file.as_str(), reason.as_str()),
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(
        files
            .iter()
            .all(|(_, reason)| reason.to_lowercase().contains("permission"))
    );
    let mut names: Vec<&str> = files.iter().map(|(f, _)| *f).collect();
    names.sort_unstable();
    assert_eq!(names, ["design.md", "gates.jsonl"]);
    let unknown: Vec<(SignalKind, UnknownCause)> = q
        .unknown
        .iter()
        .filter(|u| u.copy.spec == "locked")
        .map(|u| (u.kind, u.cause))
        .collect();
    assert!(unknown.contains(&(SignalKind::GateFailed, UnknownCause::GatesUnreadable)));

    // The link out of the worktree: as if there were no gates.jsonl.
    assert!(kinds_of(&q, "linked").is_empty());
    assert!(
        q.unknown
            .iter()
            .any(|u| u.copy.spec == "linked" && u.cause == UnknownCause::NoGates)
    );
}

/// A file that could not be read and reads again with the same size and mtime (only its
/// permission changed): the triage reads the copy again on every refresh while a read fails, and
/// the index hashes it again on every reconcile, so neither keeps the "unreadable" state.
#[cfg(unix)]
#[test]
fn a_file_readable_again_is_read_again() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("acme-ledger");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let dir = spec_dir(&repo, "locked");
    quiet_spec(&dir, 1);
    quiet_spec(&spec_dir(&repo, "other"), 2);
    let design = dir.join("design.md");
    write(&design, "# Design\n");
    let config = config(&["acme-ledger"], "exban");
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    let hash = |index: &Index| {
        sources(index, &config)
            .into_iter()
            .find(|c| c.identity.spec == "locked")
            .unwrap()
            .content_hash
    };
    let readable = hash(&index);
    let mut triage = Triage::new();
    let q0 = triage.refresh(&sources(&index, &config));

    // Locked with a new mtime, so the index sees it.
    let mtime = fs::metadata(&design).unwrap().modified().unwrap();
    let later = mtime + Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&design)
        .unwrap()
        .set_modified(later)
        .unwrap();
    fs::set_permissions(&design, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&design).is_ok() {
        eprintln!("skipped: running with permission to read mode 000 files (root?)");
        return;
    }
    reconcile(&mut index, &ws, &config);
    assert_ne!(hash(&index), readable);
    let src = sources(&index, &config);
    let locked = triage.refresh(&src);
    assert!(kinds_of(&locked, "locked").contains(&SignalKind::Unreadable));
    // While the read fails the copy is read on every refresh; only that copy.
    triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, 1);

    // Readable again, chmod only: the triage sees it before the index catches up.
    fs::set_permissions(&design, fs::Permissions::from_mode(0o644)).unwrap();
    let q = triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, 1);
    assert!(!kinds_of(&q, "locked").contains(&SignalKind::Unreadable));
    triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, 0);

    // The index hashes it again: the hash of the readable bytes, and the queue of a cold run.
    reconcile(&mut index, &ws, &config);
    let src = sources(&index, &config);
    let readable_again = triage.refresh(&src);
    assert_eq!(hash(&index), readable);
    assert_eq!(readable_again, Triage::new().refresh(&src));
    assert_eq!(kinds_of(&readable_again, "locked"), kinds_of(&q0, "locked"));
    reconcile(&mut index, &ws, &config);
    assert_eq!(hash(&index), readable);
}

/// Known limitation: a readable file that loses its read permission with nothing else changed
/// (same size, same mtime) is not noticed until something else changes in the copy or the cache
/// is rebuilt. Noticing it would mean opening every file on every reconcile and refresh, which
/// the TEC-10 budget does not allow; a lost permission is rare and shows on the next edit.
#[cfg(unix)]
#[test]
#[ignore = "limitation: a permission change alone moves neither size nor mtime (TEC-10)"]
fn a_file_locked_without_other_change_is_noticed() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("acme-ledger");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let dir = spec_dir(&repo, "locked");
    quiet_spec(&dir, 1);
    let design = dir.join("design.md");
    write(&design, "# Design\n");
    let config = config(&["acme-ledger"], "exban");
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    let mut triage = Triage::new();
    triage.refresh(&sources(&index, &config));

    fs::set_permissions(&design, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&design).is_ok() {
        eprintln!("skipped: running with permission to read mode 000 files (root?)");
        return;
    }
    reconcile(&mut index, &ws, &config);
    let q = triage.refresh(&sources(&index, &config));
    fs::set_permissions(&design, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(kinds_of(&q, "locked").contains(&SignalKind::Unreadable));
}

/// TRG-07: acting on a reason re-reads the same copy and follows the origin there.
#[test]
fn acting_on_a_reason_resolves_it_in_the_same_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let repo = ws.join("acme-ledger");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let dir = spec_dir(&repo, "review");
    quiet_spec(&dir, 1);
    let tasks = "### Fase 1: Base\n- [ ] T1: a\n- [ ] T2 (aguardando revisão): b\n";
    write(&dir.join("tasks.md"), tasks);
    let config = config(&["acme-ledger"], "exban");
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &ws, &config);
    let src = sources(&index, &config);
    let mut triage = Triage::new();
    let q = triage.refresh(&src);
    let signal = q.groups[0].copies[0].signals[0].clone();
    assert!(matches!(&signal.origin, Origin::Task { id, line: 3, .. } if id == "T2"));

    assert!(matches!(
        triage.resolve(&src, &signal),
        Resolution::Found { .. }
    ));
    assert_eq!(triage.stats().copies_recomputed, 1);
    // Acting again on the same reason, nothing changed: the same copy, and the queue still has
    // the reason (the UI looks it up there before acting); the next refresh reads nothing.
    assert!(matches!(
        triage.resolve(&src, &signal),
        Resolution::Found { .. }
    ));
    assert!(
        triage
            .report(&signal.copy)
            .is_some_and(|r| r.signals.contains(&signal))
    );
    assert_eq!(triage.refresh(&src), q);
    assert_eq!(triage.stats().copies_recomputed, 0);

    // Edited after the queue was built: the task moved two lines down.
    write(&dir.join("tasks.md"), &format!("# Tarefas\n\n{tasks}"));
    let Resolution::Moved { to, .. } = triage.resolve(&src, &signal) else {
        panic!("moved")
    };
    assert!(matches!(to, Origin::Task { line: 5, .. }));

    write(&dir.join("tasks.md"), "### Fase 1: Base\n- [ ] T1: a\n");
    assert_eq!(triage.resolve(&src, &signal), Resolution::Gone);

    // The copy is gone from the index: gone, never another copy.
    assert_eq!(triage.resolve(&[], &signal), Resolution::Gone);
}

// ------------------------------------------------------------------ TEC-10

const REPOS: usize = 10;
const SPECS: usize = 30;
/// Specs of each of the first two repositories that also live in a worktree.
const WORKTREE_SPECS: usize = 10;
const BIG_TASKS: usize = 200;
const BIG_GATES: usize = 1000;

fn repo_name(r: usize) -> String {
    format!("acme-{r:02}")
}

fn folder(r: usize, s: usize) -> String {
    format!("demo-{r}{s:02}-spec")
}

/// A spec with a few reasons, so the cold run does real work.
fn tec_spec(dir: &Path, r: usize, s: usize) {
    quiet_spec(dir, r * 100 + s);
    if s.is_multiple_of(3) {
        write(
            &dir.join("tasks.md"),
            "### Fase 1: Base\n- [x] T1: a (a1b2c3d)\n- [ ] T2 (aguardando revisão): b\n- [ ] T3 (aguardando CI): c\n",
        );
    }
    if s.is_multiple_of(4) {
        write(
            &dir.join("summary.md"),
            "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** falta acesso\n",
        );
    }
    if s.is_multiple_of(5) {
        write(
            &dir.join("gates.jsonl"),
            &gate("2026-03-01T10:00:00Z", "fail", "a1b2c3d"),
        );
    }
}

/// The biggest spec: 200 tasks and 1000 gate records.
fn big_spec(dir: &Path) {
    let mut tasks = String::new();
    for phase in 0..10 {
        tasks.push_str(&format!("### Fase {}: Parte {phase}\n", phase + 1));
        for t in 0..BIG_TASKS / 10 {
            let n = phase * 20 + t + 1;
            tasks.push_str(&format!("- [x] T{n}: tarefa {n} ({n:07x})\n"));
        }
    }
    write(&dir.join("tasks.md"), &tasks);
    let gates: String = (0..BIG_GATES)
        .map(|i| {
            gate(
                &format!("2026-03-01T{:02}:{:02}:00Z", (i / 60) % 24, i % 60),
                if i.is_multiple_of(2) { "pass" } else { "fail" },
                &format!("{:07x}", i % BIG_TASKS + 1),
            )
        })
        .collect();
    write(&dir.join("gates.jsonl"), &gates);
}

struct Workspace {
    _tmp: tempfile::TempDir,
    ws: PathBuf,
    config: Config,
}

/// 10 repositories × 30 specs = 300 specs; 20 of them also in a worktree (one divergent copy
/// each) = 320 copies; the biggest spec has 200 tasks and 1000 gate records (design.md, TEC-10).
fn tec10_workspace() -> Workspace {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let mut names = vec![];
    for r in 0..REPOS {
        let repo = ws.join(repo_name(r));
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        names.push(repo_name(r));
        let with_worktree = r < 2;
        let first = if with_worktree { WORKTREE_SPECS } else { SPECS };
        for s in 0..first {
            tec_spec(&spec_dir(&repo, &folder(r, s)), r, s);
        }
        if with_worktree {
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-q", "-m", "specs"]);
            let wt = ws.join(format!("{}-wt", repo_name(r)));
            git(
                &repo,
                &["worktree", "add", "-q", "-b", "wt", wt.to_str().unwrap()],
            );
            for s in 0..WORKTREE_SPECS {
                append(
                    &spec_dir(&wt, &folder(r, s)).join("spec.md"),
                    "\nMudança só na worktree.\n",
                );
            }
        }
        for s in first..SPECS {
            tec_spec(&spec_dir(&repo, &folder(r, s)), r, s);
        }
    }
    big_spec(&spec_dir(
        &ws.join(repo_name(REPOS - 1)),
        &folder(REPOS - 1, SPECS - 1),
    ));
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let config = config(&refs, "exban");
    Workspace {
        _tmp: tmp,
        ws,
        config,
    }
}

fn single_copy_file(w: &Workspace) -> PathBuf {
    spec_dir(&w.ws.join(repo_name(5)), &folder(5, 7)).join("tasks.md")
}

fn two_worktree_file(w: &Workspace) -> PathBuf {
    spec_dir(&w.ws.join(repo_name(0)), &folder(0, 3)).join("spec.md")
}

/// TRG-09 / TEC-10 counters (CI): cold open recomputes every copy; a change in one copy
/// recomputes it and, when its content changed, its sibling copies only.
#[test]
fn tec10_counters() {
    let w = tec10_workspace();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &w.ws, &w.config);
    let list = index.list().unwrap();
    assert_eq!(list.len(), REPOS);
    assert_eq!(list.iter().map(|p| p.specs.len()).sum::<usize>(), 300);
    let src = sources(&index, &w.config);
    assert_eq!(src.len(), 320);

    let mut triage = Triage::new();
    let q = triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, 320);
    assert!(triage.stats().files_read >= 320);
    // The 20 worktree specs diverge: one divergence reason each, two versions → the pair.
    let diverging: Vec<_> = q
        .groups
        .iter()
        .filter_map(|g| g.divergence.as_ref())
        .collect();
    assert_eq!(diverging.len(), 2 * WORKTREE_SPECS);
    assert!(
        diverging
            .iter()
            .all(|d| matches!(d.action, quire_core::triage::DivergenceAction::Pair { .. }))
    );

    // Nothing changed.
    let again = triage.refresh(&sources(&index, &w.config));
    assert_eq!(triage.stats().copies_recomputed, 0);
    assert_eq!(triage.stats().files_read, 0);
    assert_eq!(again, q);

    // One copy of a spec without siblings.
    append(
        &single_copy_file(&w),
        "- [ ] T9 (aguardando revisão): nova\n",
    );
    reconcile(&mut index, &w.ws, &w.config);
    let q1 = triage.refresh(&sources(&index, &w.config));
    assert_eq!(triage.stats().copies_recomputed, 1);
    assert_ne!(q1, q);

    // One copy of a spec with two worktrees: its sibling sees new content.
    append(&two_worktree_file(&w), "\nMais uma linha.\n");
    reconcile(&mut index, &w.ws, &w.config);
    triage.refresh(&sources(&index, &w.config));
    assert_eq!(triage.stats().copies_recomputed, 2);

    // A config change rebuilds everything.
    triage.clear();
    triage.refresh(&sources(&index, &w.config));
    assert_eq!(triage.stats().copies_recomputed, 320);
}

fn stats(mut v: Vec<Duration>) -> (f64, f64) {
    v.sort_unstable();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let p95 = v[(v.len() * 95).div_ceil(100) - 1];
    (ms(v[v.len() / 2]), ms(p95))
}

/// TEC-10 latency, for the journal (not run in CI; budgets in `design.md`, a change is 75 ms at p95):
/// `cargo test --release -p quire-core --test triage -- --ignored --nocapture`.
#[test]
#[ignore = "timing: run by hand in release mode"]
fn tec10_timing() {
    const REPS: usize = 20;
    let w = tec10_workspace();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &w.ws, &w.config);

    let cold_once = || {
        let t = Instant::now();
        let mut triage = Triage::new();
        let q = triage.refresh(&sources(&index, &w.config));
        let d = t.elapsed();
        assert_eq!(triage.stats().copies_recomputed, 320);
        (d, q, triage)
    };
    let _ = cold_once(); // warmup, discarded
    let cold: Vec<Duration> = (0..REPS).map(|_| cold_once().0).collect();

    let (_, _, mut triage) = cold_once();
    let mut change = |file: &Path, expected: usize| -> Vec<Duration> {
        let mut out = vec![];
        for i in 0..=REPS {
            append(file, &format!("\n<!-- {i} -->\n"));
            reconcile(&mut index, &w.ws, &w.config);
            let t = Instant::now();
            triage.refresh(&sources(&index, &w.config));
            let d = t.elapsed();
            assert_eq!(triage.stats().copies_recomputed, expected);
            if i > 0 {
                out.push(d); // the first one is the warmup
            }
        }
        out
    };
    let one = change(&single_copy_file(&w), 1);
    let two = change(&two_worktree_file(&w), 2);

    let (cm, cp) = stats(cold);
    let (om, op) = stats(one);
    let (tm, tp) = stats(two);
    eprintln!(
        "TEC-10 A2a (320 copies, {REPS} reps): cold median {cm:.1} ms p95 {cp:.1} ms; \
         one copy median {om:.2} ms p95 {op:.2} ms; two worktrees median {tm:.2} ms p95 {tp:.2} ms"
    );
}
