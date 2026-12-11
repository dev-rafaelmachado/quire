//! From a criterion to its evidence (REF-06): the tasks that cite the id in `**Requirement**`,
//! with their state and commits; the row of `validation.md`; and the runs of `gates.jsonl` whose
//! `head` starts with one of those commits. Read from the instance folder on disk, like the
//! other views of a spec, and only through the scope reader: a file that leads out of the
//! worktree is read as missing (C4a, SCP-02, SCP-05). Nothing is written.

use std::path::Path;

use serde::Serialize;

use crate::parse::{self, GateRun};
use crate::preset::Preset;

/// Short hashes shorter than this never match a gate head (a 4-character prefix would match
/// unrelated commits).
pub const MIN_HASH: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChainTask {
    pub id: String,
    pub title: String,
    pub done: bool,
    pub commits: Vec<String>,
    /// Line of the checkbox in `tasks.md`.
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChainValidation {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub line: usize,
    /// The other cells of the row: result, evidence and status (empty when missing).
    pub result: String,
    pub evidence: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChainGate {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub line: usize,
    /// The task commit that matched `head`.
    pub commit: String,
    pub run: GateRun,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EvidenceChain {
    pub id: String,
    pub tasks: Vec<ChainTask>,
    pub validation: Vec<ChainValidation>,
    pub gates: Vec<ChainGate>,
    /// Why the chain stops early: `no_tasks_file`, `no_task` (no task cites the id),
    /// `no_commit` (the tasks have no hash yet) or `no_gate` (no gate tested those commits).
    pub gap: Option<String>,
}

fn read(worktree: &Path, dir: &Path, name: &str) -> Option<String> {
    crate::scope::read(worktree, &dir.join(name)).ok().map(|b| {
        String::from_utf8_lossy(&b)
            .trim_start_matches('\u{feff}')
            .to_owned()
    })
}

/// Rows of `validation.md` whose first cell is `id`.
fn validation_rows(text: &str, id: &str) -> Vec<ChainValidation> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if !t.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
        if cells
            .first()
            .is_some_and(|c| c.trim_matches(['*', '`']) == id)
        {
            let cell = |n: usize| cells.get(n).map_or(String::new(), |c| (*c).to_owned());
            out.push(ChainValidation {
                line: i + 1,
                result: cell(1),
                evidence: cell(2),
                status: cell(3),
            });
        }
    }
    out
}

/// The evidence chain of requirement `id` in the spec folder `dir` of the worktree `worktree`
/// (REF-06).
pub fn evidence_chain(worktree: &Path, dir: &Path, preset: &Preset, id: &str) -> EvidenceChain {
    let mut chain = EvidenceChain {
        id: id.to_owned(),
        tasks: vec![],
        validation: vec![],
        gates: vec![],
        gap: None,
    };
    if let Some(v) = read(worktree, dir, "validation.md") {
        chain.validation = validation_rows(&v, id);
    }
    let Some(tasks_md) = read(worktree, dir, "tasks.md") else {
        chain.gap = Some("no_tasks_file".into());
        return chain;
    };
    let doc = parse::tasks(&tasks_md, preset.id_pattern.as_ref());
    for task in doc.phases.iter().flat_map(|p| &p.tasks) {
        if task.requirements.iter().any(|r| r == id) {
            chain.tasks.push(ChainTask {
                id: task.id.clone(),
                title: task.title.clone(),
                done: task.done,
                commits: task.commits.clone(),
                line: task.line,
            });
        }
    }
    let commits: Vec<&str> = chain
        .tasks
        .iter()
        .flat_map(|t| t.commits.iter().map(String::as_str))
        .filter(|c| c.len() >= MIN_HASH)
        .collect();
    if chain.tasks.is_empty() {
        chain.gap = Some("no_task".into());
        return chain;
    }
    if commits.is_empty() {
        chain.gap = Some("no_commit".into());
        return chain;
    }
    if let Some(gates) = read(worktree, dir, "gates.jsonl") {
        for (i, line) in gates.lines().enumerate() {
            let Ok(run) = serde_json::from_str::<GateRun>(line) else {
                continue;
            };
            let Some(head) = run.head.as_deref().map(str::to_ascii_lowercase) else {
                continue;
            };
            if let Some(c) = commits
                .iter()
                .find(|c| head.starts_with(&c.to_ascii_lowercase()))
            {
                chain.gates.push(ChainGate {
                    line: i + 1,
                    commit: (*c).to_owned(),
                    run,
                });
            }
        }
    }
    if chain.gates.is_empty() {
        chain.gap = Some("no_gate".into());
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    const TASKS: &str = "### Fase 1: Única\n\n```\nT1 → T2\n```\n\n- [x] T1: Primeira (abc1234)\n- [ ] T2: Segunda\n\n### T1: Primeira\n\n**Requirement**: TOK-01\n\n### T2: Segunda\n\n**Requirement**: TOK-02\n";

    #[test]
    fn criterion_to_task_validation_and_gate() {
        let dir = spec(&[
            ("tasks.md", TASKS),
            (
                "validation.md",
                "| ID | Resultado | Evidência | Status |\n|---|---|---|---|\n| TOK-01 | ok | `src/a.rs:3` | PASS |\n",
            ),
            (
                "gates.jsonl",
                "{\"head\":\"abc1234ffff\",\"status\":\"pass\",\"level\":\"fase\"}\n{\"head\":\"0000000\",\"status\":\"fail\"}\nnot json\n",
            ),
        ]);
        let chain = evidence_chain(dir.path(), dir.path(), &Preset::sdd(), "TOK-01");
        assert_eq!(chain.tasks.len(), 1);
        assert_eq!(
            (
                chain.tasks[0].id.as_str(),
                chain.tasks[0].done,
                chain.tasks[0].line
            ),
            ("T1", true, 7)
        );
        assert_eq!(chain.validation[0].line, 3);
        assert_eq!(chain.validation[0].evidence, "`src/a.rs:3`");
        assert_eq!(chain.gates.len(), 1);
        assert_eq!(
            (chain.gates[0].line, chain.gates[0].commit.as_str()),
            (1, "abc1234")
        );
        assert_eq!(chain.gap, None);
    }

    #[test]
    fn the_chain_says_where_it_stops() {
        let dir = spec(&[("tasks.md", TASKS)]);
        assert_eq!(
            evidence_chain(dir.path(), dir.path(), &Preset::sdd(), "TOK-09")
                .gap
                .as_deref(),
            Some("no_task")
        );
        assert_eq!(
            evidence_chain(dir.path(), dir.path(), &Preset::sdd(), "TOK-02")
                .gap
                .as_deref(),
            Some("no_commit")
        );
        assert_eq!(
            evidence_chain(dir.path(), dir.path(), &Preset::sdd(), "TOK-01")
                .gap
                .as_deref(),
            Some("no_gate")
        );
        let empty = spec(&[]);
        assert_eq!(
            evidence_chain(empty.path(), empty.path(), &Preset::sdd(), "TOK-01")
                .gap
                .as_deref(),
            Some("no_tasks_file")
        );
    }

    /// C4a (SCP-02, SCP-05): `validation.md`, `tasks.md` and `gates.jsonl` that link out of the
    /// worktree are read as missing; nothing of the outside files reaches the chain.
    #[cfg(unix)]
    #[test]
    fn files_that_link_out_of_the_worktree_are_not_read() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let (work, away) = (tmp.path().join("work"), tmp.path().join("away"));
        let dir = work.join(".specs/features/acme-1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&away).unwrap();
        let outside = [
            ("tasks.md", TASKS.replace("Primeira", "OUTSIDE-MARKER")),
            (
                "validation.md",
                "| TOK-01 | OUTSIDE-MARKER | `x` | PASS |\n".to_owned(),
            ),
            (
                "gates.jsonl",
                "{\"head\":\"abc1234ffff\",\"status\":\"pass\",\"level\":\"OUTSIDE-MARKER\"}\n"
                    .to_owned(),
            ),
        ];
        for (name, text) in &outside {
            std::fs::write(away.join(name), text).unwrap();
            symlink(away.join(name), dir.join(name)).unwrap();
        }
        let chain = evidence_chain(&work, &dir, &Preset::sdd(), "TOK-01");
        assert!(chain.tasks.is_empty() && chain.validation.is_empty() && chain.gates.is_empty());
        assert_eq!(chain.gap.as_deref(), Some("no_tasks_file"));
        assert!(!format!("{chain:?}").contains("OUTSIDE-MARKER"));

        // The same files inside the worktree are read: the links are what keeps them out.
        for (name, _) in &outside {
            std::fs::remove_file(dir.join(name)).unwrap();
            std::fs::copy(away.join(name), dir.join(name)).unwrap();
        }
        let chain = evidence_chain(&work, &dir, &Preset::sdd(), "TOK-01");
        assert!(format!("{chain:?}").contains("OUTSIDE-MARKER"));
    }
}
