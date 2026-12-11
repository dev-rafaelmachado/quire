#![allow(clippy::unwrap_used)] // test-only crate

//! Read-only history through `git` (T16: HIS-01..HIS-06, TD-31). Every repository lives in a
//! temporary folder of the test.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::Duration;

use common::Fixtures;
use quire_core::history::{Cancel, ChangeStatus, History, HistoryError, PAGE};

const FOLDER: &str = ".specs/features/spec-10-clean";

/// `git` with a fixed identity. Without one, a command that writes a reflog (clone,
/// fast-import) builds a default e-mail from the host name, and on a host missing from
/// `/etc/hosts` that is a DNS query, which the no-network check counts.
fn git_command() -> Command {
    let mut cmd = Command::new("git");
    for (key, value) in [
        ("GIT_AUTHOR_NAME", "Fixture"),
        ("GIT_AUTHOR_EMAIL", "fixture@example.invalid"),
        ("GIT_COMMITTER_NAME", "Fixture"),
        ("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
    ] {
        cmd.env(key, value);
    }
    cmd
}

fn git(repo: &Path, args: &[&str]) -> String {
    let out = git_command()
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, u128> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.clone(),
                    xxhash_rust::xxh3::xxh3_128(&fs::read(&p).unwrap()),
                );
            }
        }
    }
    out
}

/// Runs every history operation of the panel on the lab's spec-10.
fn every_operation(h: &History, lab: &Path) {
    let c = Cancel::default();
    let page = h.log(lab, FOLDER, 0, &c).unwrap();
    assert_eq!(page.commits.len(), 4);
    let t1 = page
        .commits
        .iter()
        .find(|x| x.subject.ends_with("(T1)"))
        .unwrap()
        .clone();
    let first = page.commits.last().unwrap().clone();
    let summary = format!("{FOLDER}/summary.md");
    let at_t1 = h
        .files_at(
            lab,
            &t1.hash,
            &[summary.clone(), format!("{FOLDER}/nope.md")],
            &c,
        )
        .unwrap();
    assert!(at_t1[0].as_deref().unwrap().contains("T1 feita"));
    assert!(!at_t1[0].as_deref().unwrap().contains("T2 feita"));
    assert_eq!(at_t1[1], None);
    let between = h
        .changes(lab, &first.hash, Some(&page.commits[0].hash), FOLDER, &c)
        .unwrap();
    let paths: Vec<&str> = between.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            format!("{FOLDER}/gates.jsonl"),
            format!("{FOLDER}/summary.md"),
            format!("{FOLDER}/tasks.md")
        ]
    );
    let detail = h.commit(lab, &t1.short, FOLDER, &c).unwrap();
    assert_eq!(detail.commit.hash, t1.hash);
    assert_eq!(detail.spec_files.len(), 1);
    assert!(
        detail.spec_files[0]
            .after
            .as_deref()
            .unwrap()
            .contains("T1 feita")
    );
    assert!(
        !detail.spec_files[0]
            .before
            .as_deref()
            .unwrap()
            .contains("T1 feita")
    );
    let root = h.commit(lab, &first.hash, FOLDER, &c).unwrap();
    assert!(
        root.spec_files
            .iter()
            .all(|f| f.before.is_none() && f.after.is_some())
    );
    assert!(matches!(
        h.resolve(lab, "0000000", &c),
        Err(HistoryError::NotFound(_))
    ));
    assert!(!h.is_shallow(lab, &c).unwrap());
}

#[test]
fn the_panel_reads_history_and_leaves_the_repository_untouched() {
    let f = Fixtures::new();
    let lab = f.lab();
    let before = snapshot(&lab.join(".git"));
    every_operation(&History::new(), &lab);
    assert_eq!(snapshot(&lab.join(".git")), before, ".git changed");
}

#[test]
fn a_commit_against_the_disk_is_compared_by_the_app() {
    let f = Fixtures::new();
    let lab = f.lab();
    let h = History::new();
    let c = Cancel::default();
    let head = git(&lab, &["rev-parse", "HEAD"]);
    assert!(h.changes(&lab, &head, None, FOLDER, &c).unwrap().is_empty());
    let dir = lab.join(".specs").join("features").join("spec-10-clean");
    // A CRLF copy of the same text is not a change; new text is; a new file is added.
    let design = fs::read_to_string(dir.join("design.md")).unwrap();
    fs::write(dir.join("design.md"), design.replace('\n', "\r\n")).unwrap();
    assert!(h.changes(&lab, &head, None, FOLDER, &c).unwrap().is_empty());
    fs::write(dir.join("summary.md"), "outro texto\n").unwrap();
    fs::write(dir.join("notes.md"), "nota\n").unwrap();
    let before = snapshot(&lab.join(".git"));
    let changes = h.changes(&lab, &head, None, FOLDER, &c).unwrap();
    let got: Vec<(ChangeStatus, String)> =
        changes.into_iter().map(|x| (x.status, x.path)).collect();
    assert_eq!(
        got,
        [
            (ChangeStatus::Added, format!("{FOLDER}/notes.md")),
            (ChangeStatus::Modified, format!("{FOLDER}/summary.md"))
        ]
    );
    assert_eq!(snapshot(&lab.join(".git")), before);
}

/// C4a (SCP-02, SCP-05): a tracked file replaced on disk by a link out of the worktree is never
/// read for the comparison. The outside file has the committed text, so reading it would hide
/// the change; it is listed as gone instead.
#[cfg(unix)]
#[test]
fn a_commit_against_the_disk_never_reads_a_link_out_of_the_worktree() {
    let f = Fixtures::new();
    let lab = f.lab();
    let h = History::new();
    let c = Cancel::default();
    let head = git(&lab, &["rev-parse", "HEAD"]);
    let away = tempfile::tempdir().unwrap();
    let file = lab
        .join(".specs")
        .join("features")
        .join("spec-10-clean")
        .join("summary.md");
    let outside = away.path().join("summary.md");
    fs::copy(&file, &outside).unwrap();
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&outside, &file).unwrap();
    let got: Vec<(ChangeStatus, String)> = h
        .changes(&lab, &head, None, FOLDER, &c)
        .unwrap()
        .into_iter()
        .map(|x| (x.status, x.path))
        .collect();
    assert_eq!(
        got,
        [(ChangeStatus::Deleted, format!("{FOLDER}/summary.md"))]
    );
}

/// C4a (SCP-02): the spec folder on disk replaced by a link to a folder out of the worktree. Its
/// committed files count as gone and no name from the outside folder is listed as added.
#[cfg(unix)]
#[test]
fn a_commit_against_the_disk_lists_no_names_from_a_folder_out_of_the_worktree() {
    let f = Fixtures::new();
    let lab = f.lab();
    let h = History::new();
    let c = Cancel::default();
    let head = git(&lab, &["rev-parse", "HEAD"]);
    let away = tempfile::tempdir().unwrap();
    fs::write(away.path().join("x.md"), "fora\n").unwrap();
    let dir = lab.join(FOLDER);
    let committed: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| format!("{FOLDER}/{}", e.unwrap().file_name().to_string_lossy()))
        .collect();
    fs::remove_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(away.path(), &dir).unwrap();
    let changes = h.changes(&lab, &head, None, FOLDER, &c).unwrap();
    assert!(
        changes.iter().all(|x| !x.path.ends_with("x.md")),
        "{changes:?}"
    );
    assert!(
        changes.iter().all(|x| x.status == ChangeStatus::Deleted),
        "{changes:?}"
    );
    assert_eq!(changes.len(), committed.len(), "{changes:?}");
}

/// C4a (SCP-02): a new link to a file out of the worktree is not listed as added; a new link to
/// a file inside is, as the scan lists it.
#[cfg(unix)]
#[test]
fn a_commit_against_the_disk_does_not_add_a_link_out_of_the_worktree() {
    let f = Fixtures::new();
    let lab = f.lab();
    let h = History::new();
    let c = Cancel::default();
    let head = git(&lab, &["rev-parse", "HEAD"]);
    let away = tempfile::tempdir().unwrap();
    fs::write(away.path().join("new.md"), "fora\n").unwrap();
    let dir = lab.join(FOLDER);
    std::os::unix::fs::symlink(away.path().join("new.md"), dir.join("new.md")).unwrap();
    std::os::unix::fs::symlink(dir.join("design.md"), dir.join("internal.md")).unwrap();
    let got: Vec<(ChangeStatus, String)> = h
        .changes(&lab, &head, None, FOLDER, &c)
        .unwrap()
        .into_iter()
        .map(|x| (x.status, x.path))
        .collect();
    assert_eq!(
        got,
        [(ChangeStatus::Added, format!("{FOLDER}/internal.md"))]
    );
}

/// Retries while the kernel says "Text file busy": a script written by this test can still be
/// open in a child that another test thread is forking at that moment (ETXTBSY). Test-only: the
/// app never writes executables.
#[cfg(unix)]
fn retry_busy<T>(f: impl Fn() -> Result<T, HistoryError>) -> Result<T, HistoryError> {
    for _ in 0..50 {
        match f() {
            Err(HistoryError::Failed(m)) if m.contains("Text file busy") => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
    f()
}

#[cfg(unix)]
fn script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_hostile_repository_config_runs_nothing() {
    let f = Fixtures::new();
    let lab = f.lab();
    let tmp = tempfile::tempdir().unwrap();
    let sentinel = tmp.path().join("ran");
    let s = sentinel.to_string_lossy().replace('\\', "/");
    let hook = tmp.path().join("hook.sh");
    let command = format!("touch '{s}'");
    #[cfg(unix)]
    script(&hook, &command);
    #[cfg(not(unix))]
    fs::write(&hook, format!("#!/bin/sh\n{command}\n")).unwrap();
    let h = hook.to_string_lossy().replace('\\', "/");
    git(&lab, &["config", "core.fsmonitor", &h]);
    git(&lab, &["config", "diff.external", &command]);
    git(&lab, &["config", "diff.x.textconv", &command]);
    git(&lab, &["config", "core.pager", &command]);
    fs::write(lab.join(".gitattributes"), "* diff=x\n").unwrap();
    // Control (Unix): without the hardening, plain git runs the hostile commands.
    #[cfg(unix)]
    {
        // Retried: the hook can hit "Text file busy" while another test thread forks.
        for _ in 0..50 {
            let _ = git_command()
                .arg("-C")
                .arg(&lab)
                .args(["diff", "HEAD~1", "HEAD"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if sentinel.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            sentinel.exists(),
            "the control must show the config would run"
        );
        fs::remove_file(&sentinel).unwrap();
    }
    let before = snapshot(&lab.join(".git"));
    every_operation(&History::new(), &lab);
    let head = git(&lab, &["rev-parse", "HEAD"]);
    History::new()
        .changes(&lab, &head, None, FOLDER, &Cancel::default())
        .unwrap();
    assert!(!sentinel.exists(), "a hostile command ran");
    assert_eq!(snapshot(&lab.join(".git")), before, ".git changed");
}

#[test]
fn hashes_and_paths_are_refused_before_git_runs() {
    // A missing binary: if validation let them through, the error would be NotInstalled.
    let h = History::new().with_binary("quire-no-such-git-binary");
    let dir = tempfile::tempdir().unwrap();
    let c = Cancel::default();
    for bad in ["--all", "abc 1234", "abc1;rm", "..", "HEAD"] {
        assert!(
            matches!(
                h.resolve(dir.path(), bad, &c),
                Err(HistoryError::InvalidHash(_))
            ),
            "{bad}"
        );
        assert!(
            matches!(
                h.files_at(dir.path(), bad, &[], &c),
                Err(HistoryError::InvalidHash(_))
            ),
            "{bad}"
        );
    }
    for bad in ["../x", "a/../../x", "--output=x", "/etc"] {
        assert!(
            matches!(
                h.log(dir.path(), bad, 0, &c),
                Err(HistoryError::InvalidPath(_))
            ),
            "{bad}"
        );
    }
    assert!(matches!(
        h.log(dir.path(), "a", 0, &c),
        Err(HistoryError::NotInstalled)
    ));
}

#[test]
fn outside_a_repository_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let e = History::new()
        .log(dir.path(), "a", 0, &Cancel::default())
        .unwrap_err();
    assert_eq!(e.code(), "not_a_repository");
}

#[cfg(unix)]
#[test]
fn a_slow_git_is_stopped_and_leaves_no_process() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = tmp.path().join("git");
    script(&fake, "exec sleep 9.4321");
    let h = History::new()
        .with_binary(&fake)
        .with_timeout(Duration::from_millis(300));
    let c = Cancel::default();
    let page = retry_busy(|| h.log(tmp.path(), "a", 0, &c)).unwrap();
    assert!(page.partial && page.commits.is_empty());
    assert!(matches!(
        retry_busy(|| h.files_at(tmp.path(), "abc1234", &["a".into()], &c)),
        Err(HistoryError::Timeout { .. })
    ));
    // Cancelling stops a call too.
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(matches!(
        h.files_at(tmp.path(), "abc1234", &["a".into()], &cancelled),
        Err(HistoryError::Cancelled)
    ));
    #[cfg(target_os = "linux")]
    {
        std::thread::sleep(Duration::from_millis(100));
        let left = fs::read_dir("/proc").unwrap().flatten().any(|e| {
            fs::read(e.path().join("cmdline"))
                .is_ok_and(|c| String::from_utf8_lossy(&c).contains("9.4321"))
        });
        assert!(!left, "a git process was left running");
    }
}

#[test]
fn a_shallow_clone_ends_early() {
    let f = Fixtures::new();
    let lab = f.lab();
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("shallow");
    // A canonical Windows path carries the verbatim prefix `\\?\`, which is not valid in a URL.
    let src = lab.to_string_lossy();
    let src = src.strip_prefix(r"\\?\").unwrap_or(&src).replace('\\', "/");
    let url = if src.starts_with('/') {
        format!("file://{src}")
    } else {
        format!("file:///{src}")
    };
    let status = git_command()
        .args(["clone", "-q", "--depth", "1", &url])
        .arg(&dest)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(status.success());
    let page = History::new()
        .log(&dest, FOLDER, 0, &Cancel::default())
        .unwrap();
    assert_eq!(page.commits.len(), 1);
    assert!(page.shallow && !page.more);
}

#[test]
fn an_ambiguous_prefix_lists_the_commits() {
    // Many tiny commits until two share a 4-character prefix.
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("r");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    let mut stream = Vec::new();
    for c in 1..=1500 {
        stream.extend_from_slice(format!("commit refs/heads/main\nmark :{c}\ncommitter T <t@example.invalid> {} +0000\ndata 1\nx\n", 1_700_000_000 + c).as_bytes());
        if c > 1 {
            stream.extend_from_slice(format!("from :{}\n", c - 1).as_bytes());
        }
        stream.extend_from_slice(
            format!(
                "M 100644 inline f.txt\ndata {}\n{c}\n\n",
                c.to_string().len() + 1
            )
            .as_bytes(),
        );
    }
    let mut child = git_command()
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(&stream).unwrap();
    assert!(child.wait().unwrap().success());
    let hashes = git(&repo, &["log", "--format=%H"]);
    let mut by_prefix: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for h in hashes.lines() {
        by_prefix
            .entry(h[..4].to_owned())
            .or_default()
            .push(h.to_owned());
    }
    let (prefix, commits) = by_prefix
        .into_iter()
        .find(|(_, v)| v.len() > 1)
        .expect("no 4-character collision among 1500 commits");
    match History::new().resolve(&repo, &prefix, &Cancel::default()) {
        Err(HistoryError::Ambiguous { candidates, .. }) => {
            for c in &commits {
                assert!(candidates.contains(c), "{c} not in {candidates:?}");
            }
        }
        other => panic!("expected ambiguous, got {other:?}"),
    }
    // A full page and the next one.
    let h = History::new();
    let page = h.log(&repo, "f.txt", 0, &Cancel::default()).unwrap();
    assert_eq!(page.commits.len(), PAGE);
    assert!(page.more);
    let second = h.log(&repo, "f.txt", 1, &Cancel::default()).unwrap();
    assert_ne!(second.commits[0].hash, page.commits[0].hash);
}
