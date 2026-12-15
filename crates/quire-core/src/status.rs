//! The state of one copy at a glance (A4, BAR-01): progress, the next task (R1) and the last gate
//! (R2). Each part is read on its own, so a missing or unreadable file only affects its own part
//! (BAR-04). The interface draws what this module returns and decides nothing (P1).
//!
//! The rules are the shared ones: R1 is [`TasksDoc::next_task`], R2 is [`gate::last_gate_index`],
//! and the outcome of a run is the one computed when it is read (C2). The tasks panel, the triage
//! and the status strip all reach them through here or through the same functions.

use std::path::Path;

use serde::Serialize;

use crate::gate::{self, GateOutcome};
use crate::parse::{self, GateRun, Task, TasksDoc};
use crate::preset::{Preset, TasksGrammar};
use crate::scope::{self, ScopeError};
use crate::triage::GatesInput;

/// The next task by R1, with what is needed to open it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NextTask {
    pub id: String,
    pub title: String,
    /// 1-based line of the task in `tasks.md`.
    pub line: u32,
}

impl From<&Task> for NextTask {
    fn from(t: &Task) -> Self {
        Self {
            id: t.id.clone(),
            title: t.title.clone(),
            line: n32(t.line),
        }
    }
}

/// Progress and the next task of a copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum TasksStatus {
    /// No `tasks.md` in this copy: "sem tasks".
    Missing,
    /// The project's preset reads no phases: `tasks.md` is plain markdown.
    NotApplicable,
    /// `tasks.md` exists but could not be read.
    Unreadable { reason: String },
    /// `tasks.md` has no task line: also "sem tasks".
    Empty,
    /// `next` is R1; `None` means every task is done ("concluído").
    Read {
        done: u32,
        total: u32,
        next: Option<NextTask>,
    },
}

/// The last gate of a copy by R2, with the fields that identify the record (as in the triage).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LastGate {
    /// 1-based physical line in `gates.jsonl`.
    pub line: u32,
    pub outcome: GateOutcome,
    pub ts: Option<String>,
    pub level: Option<String>,
    pub head: Option<String>,
    pub cmd: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum GateStatus {
    /// No `gates.jsonl`: "nenhum gate registrado" (GAT-05).
    Missing,
    /// `gates.jsonl` exists but could not be read: "gates ilegíveis".
    Unreadable { reason: String },
    /// The file has no readable record: also "nenhum gate registrado".
    Empty,
    /// The last run by R2 and the number of runs.
    Read { runs: u32, last: LastGate },
}

/// Tasks and gate of one copy. The lint count comes from the lint itself (LNT-04), which the
/// problems panel runs anyway when the copy opens.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpecStatus {
    pub tasks: TasksStatus,
    pub gate: GateStatus,
}

/// Counters of one [`read`], for TEC-10 (`files_read <= 3` per copy).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StatusStats {
    #[cfg_attr(feature = "specta", specta(type = u32))]
    pub files_read: usize,
}

/// One copy to read: its folder, its worktree and what the index knows about its files.
pub struct StatusSource<'a> {
    pub dir: &'a Path,
    pub repo_root: &'a Path,
    pub preset: &'a Preset,
    /// The index lists `tasks.md` / `gates.jsonl` in this copy.
    pub has_tasks: bool,
    pub has_gates: bool,
}

fn n32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A scoped read (C4a): `Ok(None)` for no file (gone since the index saw it, or a link that leads
/// out of the worktree or nowhere, which the scan leaves out), `Err` for a file that is there
/// but cannot be read.
fn read_file(
    src: &StatusSource,
    name: &str,
    stats: &mut StatusStats,
) -> Result<Option<String>, String> {
    stats.files_read += 1;
    match scope::read_if_present(src.repo_root, &src.dir.join(name)) {
        Ok(Some(bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Ok(None) | Err(ScopeError::Outside | ScopeError::Broken | ScopeError::Missing) => Ok(None),
        Err(
            e @ (ScopeError::Changed
            | ScopeError::NotAFile
            | ScopeError::NotAFolder
            | ScopeError::Io(_)),
        ) => Err(e.to_string()),
    }
}

/// The tasks part of `text`, the `tasks.md` of a copy with `preset`.
pub fn tasks_status(text: &str, preset: &Preset) -> TasksStatus {
    if preset.tasks != TasksGrammar::Phases {
        return TasksStatus::NotApplicable;
    }
    tasks_status_of(&parse::tasks(text, preset.id_pattern.as_ref()))
}

/// The tasks part of a parsed `tasks.md`.
pub fn tasks_status_of(doc: &TasksDoc) -> TasksStatus {
    let (done, total) = doc.progress();
    if total == 0 {
        return TasksStatus::Empty;
    }
    TasksStatus::Read {
        done: n32(done),
        total: n32(total),
        next: doc.next_task().map(NextTask::from),
    }
}

/// The gate part of `text`, a `gates.jsonl`.
pub fn gate_status(text: &str) -> GateStatus {
    let input = GatesInput::parse(text);
    let runs: Vec<GateRun> = input.runs.iter().map(|(_, r)| r.clone()).collect();
    match gate::last_gate_index(&runs, None) {
        None => GateStatus::Empty,
        Some(i) => {
            let (line, run) = &input.runs[i];
            GateStatus::Read {
                runs: n32(runs.len()),
                last: LastGate {
                    line: n32(*line),
                    outcome: run.outcome,
                    ts: run.ts.clone(),
                    level: run.level.clone(),
                    head: run.head.clone(),
                    cmd: run.cmd.clone(),
                    status: run.status.clone(),
                },
            }
        }
    }
}

/// Reads `tasks.md` and `gates.jsonl` of one copy, each on its own (BAR-04), at most once each.
pub fn read(src: &StatusSource) -> (SpecStatus, StatusStats) {
    let mut stats = StatusStats::default();
    let tasks = if !src.has_tasks {
        TasksStatus::Missing
    } else if src.preset.tasks != TasksGrammar::Phases {
        // Nothing to compute: the file is not read.
        TasksStatus::NotApplicable
    } else {
        match read_file(src, "tasks.md", &mut stats) {
            Ok(Some(text)) => tasks_status(&text, src.preset),
            Ok(None) => TasksStatus::Missing,
            Err(reason) => TasksStatus::Unreadable { reason },
        }
    };
    let gate = if !src.has_gates {
        GateStatus::Missing
    } else {
        match read_file(src, "gates.jsonl", &mut stats) {
            Ok(Some(text)) => gate_status(&text),
            Ok(None) => GateStatus::Missing,
            Err(reason) => GateStatus::Unreadable { reason },
        }
    };
    (SpecStatus { tasks, gate }, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn preset() -> Preset {
        Preset::sdd()
    }

    const TASKS: &str = "### Fase 1: Base\n\n- [x] T1: Um (a1b2c3d)\n- [ ] T2: Dois\n\n### Fase 2: Resto\n\n- [ ] T3: Três\n";

    #[test]
    fn tasks_progress_and_next() {
        let s = tasks_status(TASKS, &preset());
        let TasksStatus::Read { done, total, next } = s else {
            panic!("{s:?}")
        };
        assert_eq!((done, total), (1, 3));
        let next = next.unwrap();
        assert_eq!(
            (next.id.as_str(), next.title.as_str(), next.line),
            ("T2", "Dois", 4)
        );
    }

    #[test]
    fn all_done_has_no_next_and_no_tasks_is_empty() {
        let done = "### Fase 1: Base\n\n- [x] T1: Um\n- [x] T2: Dois\n";
        assert_eq!(
            tasks_status(done, &preset()),
            TasksStatus::Read {
                done: 2,
                total: 2,
                next: None
            }
        );
        assert_eq!(
            tasks_status("# Tarefas\n\nNada ainda.\n", &preset()),
            TasksStatus::Empty
        );
    }

    #[test]
    fn plain_markdown_preset_is_not_applicable() {
        let mut p = preset();
        p.tasks = TasksGrammar::None;
        assert_eq!(tasks_status(TASKS, &p), TasksStatus::NotApplicable);
    }

    #[test]
    fn last_gate_by_r2_with_its_line() {
        // The dated run on line 2 is newer than line 3's; line 4 has no date and inherits line
        // 3's, so line 2 stays the last. A broken line does not count.
        let text = concat!(
            "{\"ts\":\"2026-12-01T10:00:00Z\",\"level\":\"fase\",\"status\":\"pass\",\"head\":\"a1b2c3d\"}\n",
            "{\"ts\":\"2026-12-03T10:00:00Z\",\"level\":\"final\",\"status\":\"fail\",\"head\":\"b2c3d4e\"}\n",
            "{\"ts\":\"2026-12-02T10:00:00Z\",\"level\":\"fase\",\"exit\":0}\n",
            "{\"level\":\"e2e\"}\n",
            "not json\n",
        );
        let GateStatus::Read { runs, last } = gate_status(text) else {
            panic!()
        };
        assert_eq!(runs, 4);
        assert_eq!(last.line, 2);
        assert_eq!(last.outcome, GateOutcome::Failed);
        assert_eq!(last.head.as_deref(), Some("b2c3d4e"));
        // Same answer as the shared R2 function on the same runs.
        let parsed: Vec<GateRun> = parse::jsonl::<GateRun>(text).items;
        assert_eq!(
            gate::last_gate(&parsed, None).unwrap().head.as_deref(),
            Some("b2c3d4e")
        );
    }

    #[test]
    fn ties_and_undated_runs_fall_back_to_file_position() {
        let text = "{\"status\":\"pass\"}\n{\"status\":\"fail\"}\n{}\n";
        let GateStatus::Read { last, .. } = gate_status(text) else {
            panic!()
        };
        assert_eq!((last.line, last.outcome), (3, GateOutcome::Unknown));
    }

    #[test]
    fn empty_gates_file_has_no_last_gate() {
        assert_eq!(gate_status(""), GateStatus::Empty);
        assert_eq!(gate_status("garbage\n\n"), GateStatus::Empty);
    }

    struct Copy {
        _tmp: tempfile::TempDir,
        root: std::path::PathBuf,
        dir: std::path::PathBuf,
    }

    fn copy(files: &[(&str, &str)]) -> Copy {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("specs").join("acme_billing");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        Copy {
            _tmp: tmp,
            root,
            dir,
        }
    }

    fn read_copy(c: &Copy, has_tasks: bool, has_gates: bool) -> (SpecStatus, StatusStats) {
        let p = preset();
        read(&StatusSource {
            dir: &c.dir,
            repo_root: &c.root,
            preset: &p,
            has_tasks,
            has_gates,
        })
    }

    #[test]
    fn reads_two_files_at_most() {
        let c = copy(&[
            ("tasks.md", TASKS),
            ("gates.jsonl", "{\"status\":\"pass\"}\n"),
            ("spec.md", "# S\n"),
        ]);
        let (status, stats) = read_copy(&c, true, true);
        assert!(matches!(status.tasks, TasksStatus::Read { .. }));
        assert!(matches!(status.gate, GateStatus::Read { .. }));
        assert_eq!(stats.files_read, 2);
        assert!(stats.files_read <= 3, "TEC-10 budget");
    }

    #[test]
    fn missing_files_are_not_read_and_each_part_stands_alone() {
        let c = copy(&[("gates.jsonl", "{\"status\":\"fail\"}\n")]);
        let (status, stats) = read_copy(&c, false, true);
        assert_eq!(status.tasks, TasksStatus::Missing);
        assert!(matches!(
            status.gate,
            GateStatus::Read {
                last: LastGate {
                    outcome: GateOutcome::Failed,
                    ..
                },
                ..
            }
        ));
        assert_eq!(stats.files_read, 1);

        let c = copy(&[("tasks.md", TASKS)]);
        let (status, stats) = read_copy(&c, true, false);
        assert_eq!(status.gate, GateStatus::Missing);
        assert!(matches!(status.tasks, TasksStatus::Read { .. }));
        assert_eq!(stats.files_read, 1);
    }

    #[test]
    fn a_file_removed_since_the_scan_is_missing() {
        let c = copy(&[]);
        let (status, _) = read_copy(&c, true, true);
        assert_eq!(status.tasks, TasksStatus::Missing);
        assert_eq!(status.gate, GateStatus::Missing);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_gates_file_leaves_the_tasks_alone() {
        use std::os::unix::fs::PermissionsExt;
        let c = copy(&[
            ("tasks.md", TASKS),
            ("gates.jsonl", "{\"status\":\"pass\"}\n"),
        ]);
        let gates = c.dir.join("gates.jsonl");
        std::fs::set_permissions(&gates, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&gates).is_ok() {
            return; // running as root: permissions do not apply
        }
        let (status, _) = read_copy(&c, true, true);
        assert!(
            matches!(status.gate, GateStatus::Unreadable { .. }),
            "{:?}",
            status.gate
        );
        assert!(matches!(
            status.tasks,
            TasksStatus::Read {
                done: 1,
                total: 3,
                ..
            }
        ));
        std::fs::set_permissions(&gates, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
}
