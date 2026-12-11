//! The integrated triage scenario of §7.2 (level A, items 2 and 3), built with real `git` in a
//! directory the caller owns. Synthetic data only. Shared by `tests/triage_scenario.rs` and the
//! IPC test of the desktop app (`apps/desktop/src-tauri/src/tests/triage_scenario.rs`), so both
//! read the same workspace.
//!
//! ```text
//! ws/acme-ledger         led-102-reconcile (committed), pay-101-billing (main checkout only)
//! ws/worktrees/ledger-a  led-102-reconcile, variant A
//! ws/worktrees/ledger-b  led-102-reconcile, variant B
//! ws/worktrees/ledger-c  led-102-reconcile, variant A again (identical to ledger-a)
//! ws/acme-portal         pay-101-billing (the same spec key), por-104-deps
//! ws/acme-notes          not-103-gates, not-105-blocked, not-107-empty (no evidence at all)
//! ```
//!
//! Only `std` and `git`: LF line endings everywhere (`core.autocrlf=false`), no symlinks.

#![allow(dead_code, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const LEDGER: &str = "acme-ledger";
pub const PORTAL: &str = "acme-portal";
pub const NOTES: &str = "acme-notes";
pub const LEDGER_A: &str = "ledger-a";
pub const LEDGER_B: &str = "ledger-b";
pub const LEDGER_C: &str = "ledger-c";

/// The spec key repeated in two projects (R3: two groups, never one).
pub const BILLING: &str = "pay-101-billing";
/// The spec with three worktrees besides the main checkout.
pub const RECONCILE: &str = "led-102-reconcile";
pub const GATES: &str = "not-103-gates";
pub const DEPS: &str = "por-104-deps";
pub const BLOCKED: &str = "not-105-blocked";
/// A spec with nothing to read: no gates, no tasks, no summary. Never a row.
pub const EMPTY: &str = "not-107-empty";

/// Date of the two failed gates of `pay-101-billing`: the tie of the queue.
pub const TIE_TS: &str = "2026-03-01T10:00:00Z";
pub const TIE_MS: i64 = 1_772_359_200_000;
/// Date of the failed gate of `not-103-gates`: newer, so it comes first.
pub const NEWER_TS: &str = "2026-03-02T09:00:00Z";
pub const NEWER_MS: i64 = 1_772_442_000_000;
/// The pass the external writer appends to `not-103-gates` (TEC-07c).
pub const PASS_TS: &str = "2026-03-04T08:00:00Z";

pub const HEAD_LEDGER: &str = "a1b2c3d";
pub const HEAD_PORTAL: &str = "b2c3d4e";
pub const HEAD_NOTES: &str = "c3d4e5f";

pub const BLOCKER: &str = "falta acesso ao banco de testes";

/// `quire.toml` of the scenario: the three projects with the task grammar.
pub const CONFIG: &str = "[projects.acme-ledger]\npreset = \"exban\"\n\
[projects.acme-portal]\npreset = \"exban\"\n\
[projects.acme-notes]\npreset = \"exban\"\n";

pub const SUMMARY_CLEAR: &str = "# Resumo\n\n## Onde parou\n\n- **Bloqueios:** nenhum\n";
pub const RECONCILE_TASKS: &str =
    "### Fase 1: Base\n- [ ] T1: a\n- [ ] T2 (aguardando revisão): b\n";

pub fn git(dir: &Path, args: &[&str]) {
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
            "-c",
            "core.autocrlf=false",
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

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn append(path: &Path, text: &str) {
    let mut t = fs::read_to_string(path).unwrap();
    t.push_str(text);
    fs::write(path, t).unwrap();
}

pub fn gate(ts: &str, status: &str, head: &str) -> String {
    format!(
        "{{\"ts\":\"{ts}\",\"level\":\"fase\",\"cmd\":\"make check\",\"status\":\"{status}\",\"head\":\"{head}\"}}\n"
    )
}

/// `<copy root>/.specs/features/<folder>`.
pub fn spec_dir(root: &Path, folder: &str) -> PathBuf {
    root.join(".specs").join("features").join(folder)
}

fn spec(dir: &Path, key: &str, title: &str) {
    write(
        &dir.join("spec.md"),
        &format!("# {key} — {title}\n\n**Status:** Em andamento\n"),
    );
}

/// A spec whose inputs are all readable and say nothing.
fn quiet(dir: &Path, key: &str, title: &str) {
    spec(dir, key, title);
    write(&dir.join("tasks.md"), "### Fase 1: Base\n- [ ] T1: a\n");
    write(&dir.join("summary.md"), SUMMARY_CLEAR);
    write(&dir.join("gates.jsonl"), "");
}

/// Where everything is.
pub struct Scenario {
    pub ws: PathBuf,
    pub ledger: PathBuf,
    pub portal: PathBuf,
    pub notes: PathBuf,
    pub ledger_a: PathBuf,
    pub ledger_b: PathBuf,
    pub ledger_c: PathBuf,
}

impl Scenario {
    /// The root of a copy by its label (the folder name of the checkout or worktree).
    pub fn root(&self, label: &str) -> &Path {
        match label {
            LEDGER => &self.ledger,
            PORTAL => &self.portal,
            NOTES => &self.notes,
            LEDGER_A => &self.ledger_a,
            LEDGER_B => &self.ledger_b,
            LEDGER_C => &self.ledger_c,
            other => panic!("no copy {other}"),
        }
    }

    pub fn dir(&self, label: &str, folder: &str) -> PathBuf {
        spec_dir(self.root(label), folder)
    }

    /// Change 1 of §7.2 item 2: the origin line moves. Two lines go above the tasks of the main
    /// checkout of `led-102-reconcile`, so T2 goes from line 3 to line 5.
    pub fn move_origin_line(&self) {
        write(
            &self.dir(LEDGER, RECONCILE).join("tasks.md"),
            &format!("# Tarefas\n\n{RECONCILE_TASKS}"),
        );
    }

    /// Change 2: one copy goes away (`ledger-b`, the only copy of variant B).
    pub fn remove_copy(&self) {
        let path = self.ledger_b.to_str().unwrap().to_owned();
        git(&self.ledger, &["worktree", "remove", "--force", &path]);
        assert!(!self.ledger_b.exists());
    }

    /// Change 3: a read the index promised is no longer there (`gates.jsonl` of
    /// `pay-101-billing` in acme-portal).
    pub fn remove_read(&self) {
        fs::remove_file(self.dir(PORTAL, BILLING).join("gates.jsonl")).unwrap();
    }
}

/// Builds the workspace in `<root>/ws`.
pub fn build(root: &Path) -> Scenario {
    let ws = root.join("ws");
    let s = Scenario {
        ledger: ws.join(LEDGER),
        portal: ws.join(PORTAL),
        notes: ws.join(NOTES),
        ledger_a: ws.join("worktrees").join(LEDGER_A),
        ledger_b: ws.join("worktrees").join(LEDGER_B),
        ledger_c: ws.join("worktrees").join(LEDGER_C),
        ws,
    };
    for repo in [&s.ledger, &s.portal, &s.notes] {
        fs::create_dir_all(repo).unwrap();
        git(repo, &["init", "-q"]);
    }

    // acme-ledger: the spec of the worktrees, committed first so they all have it.
    let dir = spec_dir(&s.ledger, RECONCILE);
    spec(&dir, "LED-102", "Conciliação");
    write(&dir.join("tasks.md"), RECONCILE_TASKS);
    write(&dir.join("summary.md"), SUMMARY_CLEAR);
    write(&dir.join("gates.jsonl"), "");
    git(&s.ledger, &["add", "-A"]);
    git(&s.ledger, &["commit", "-q", "-m", "specs"]);
    for (wt, branch) in [
        (&s.ledger_a, "wt-a"),
        (&s.ledger_b, "wt-b"),
        (&s.ledger_c, "wt-c"),
    ] {
        git(
            &s.ledger,
            &["worktree", "add", "-q", "-b", branch, wt.to_str().unwrap()],
        );
    }
    // Two divergent worktrees and a third identical to one of them.
    append(
        &spec_dir(&s.ledger_a, RECONCILE).join("spec.md"),
        "\nVariante A.\n",
    );
    append(
        &spec_dir(&s.ledger_b, RECONCILE).join("spec.md"),
        "\nVariante B.\n",
    );
    append(
        &spec_dir(&s.ledger_c, RECONCILE).join("spec.md"),
        "\nVariante A.\n",
    );

    // The same spec key in two projects, each with a failed gate of the same date.
    let dir = spec_dir(&s.ledger, BILLING);
    quiet(&dir, "PAY-101", "Cobrança");
    write(&dir.join("design.md"), "# Design\n");
    write(&dir.join("gates.jsonl"), &gate(TIE_TS, "fail", HEAD_LEDGER));
    let dir = spec_dir(&s.portal, BILLING);
    quiet(&dir, "PAY-101", "Cobrança");
    write(&dir.join("gates.jsonl"), &gate(TIE_TS, "fail", HEAD_PORTAL));

    let dir = spec_dir(&s.portal, DEPS);
    quiet(&dir, "POR-104", "Dependências");
    write(
        &dir.join("tasks.md"),
        "### Fase 1: Base\n- [ ] T1: a\n\n## Detalhes\n\n### T1: a\n**Depende de:** T99\n",
    );

    let dir = spec_dir(&s.notes, GATES);
    quiet(&dir, "NOT-103", "Gates");
    write(
        &dir.join("gates.jsonl"),
        &gate(NEWER_TS, "fail", HEAD_NOTES),
    );
    let dir = spec_dir(&s.notes, BLOCKED);
    quiet(&dir, "NOT-105", "Bloqueada");
    write(
        &dir.join("summary.md"),
        &format!("# Resumo\n\n## Onde parou\n\n- **Bloqueios:** {BLOCKER}\n"),
    );
    spec(&spec_dir(&s.notes, EMPTY), "NOT-107", "Sem evidência");
    s
}

/// The label of a copy: the folder name of its checkout or worktree (`…/<root>/.specs/features/<spec>`).
pub fn copy_label(copy: &str) -> String {
    let path = Path::new(copy);
    let root = path.ancestors().nth(3).unwrap();
    root.file_name().unwrap().to_string_lossy().into_owned()
}

/// The label of a project: the folder of its main checkout (the key is the git common dir).
pub fn project_label(key: &str) -> String {
    let path = Path::new(key);
    let named = if path.file_name().is_some_and(|n| n == ".git") {
        path.parent().unwrap()
    } else {
        path
    };
    named.file_name().unwrap().to_string_lossy().into_owned()
}
