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
use quire_core::git::GitResolver;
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

fn file_url(repo: &Path) -> String {
    // A canonical Windows path carries the verbatim prefix `\\?\`, which is not valid in a URL.
    let path = repo.to_string_lossy();
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(&path)
        .replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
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

/// Runs every `git` call of the discovery (project, branch, worktrees).
fn every_discovery(repo: &Path) {
    let mut git = GitResolver::new();
    assert_eq!(git.project(repo).git_error, None);
    assert_eq!(git.worktree_facts(repo).branch.as_deref(), Some("main"));
    assert_eq!(git.worktrees(repo).unwrap().len(), 1);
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
    every_discovery(&lab);
    assert!(!sentinel.exists(), "a hostile command ran");
    assert_eq!(snapshot(&lab.join(".git")), before, ".git changed");
}

/// A program of the repository's own configuration that leaves a file when it runs.
struct Marker {
    _tmp: tempfile::TempDir,
    ran: PathBuf,
    program: String,
}

fn marker() -> Marker {
    let tmp = tempfile::tempdir().unwrap();
    let ran = tmp.path().join("ran");
    let program = tmp.path().join("program.sh");
    let body = format!(
        "touch '{}'\necho 'text of the program' >&2",
        ran.to_string_lossy().replace('\\', "/")
    );
    #[cfg(unix)]
    script(&program, &body);
    #[cfg(not(unix))]
    fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
    Marker {
        program: program.to_string_lossy().replace('\\', "/"),
        ran,
        _tmp: tmp,
    }
}

/// Opening the history never checks a signature: the check runs the program of `gpg.program`
/// and prints its output before the commit, which spoils the hash. Covers the list and the
/// detail of a signed commit.
#[test]
fn a_signed_commit_runs_no_program_and_keeps_its_hash() {
    let f = Fixtures::new();
    let lab = f.lab();
    // A commit with a signature in its header, written by hand: no key and no gpg needed.
    fs::write(lab.join(FOLDER).join("summary.md"), "assinado\n").unwrap();
    git(&lab, &["add", "."]);
    let tree = git(&lab, &["write-tree"]);
    let parent = git(&lab, &["rev-parse", "HEAD"]);
    let who = "Fixture <fixture@example.invalid> 1800000000 +0000";
    let raw = format!(
        "tree {tree}\nparent {parent}\nauthor {who}\ncommitter {who}\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n iQ==\n -----END PGP SIGNATURE-----\n\nSigned commit\n\nThe body.\n"
    );
    let tmp = tempfile::tempdir().unwrap();
    let object = tmp.path().join("commit");
    fs::write(&object, raw).unwrap();
    let hash = git(
        &lab,
        &[
            "hash-object",
            "-t",
            "commit",
            "-w",
            &object.to_string_lossy(),
        ],
    );
    git(&lab, &["update-ref", "refs/heads/main", &hash]);
    let m = marker();
    git(&lab, &["config", "gpg.format", "openpgp"]);
    git(&lab, &["config", "gpg.program", &m.program]);
    git(&lab, &["config", "log.showSignature", "true"]);
    // Control (Unix): plain git runs the program on this commit.
    #[cfg(unix)]
    {
        for _ in 0..50 {
            git(&lab, &["log", "-1", "--format=%H"]);
            if m.ran.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            m.ran.exists(),
            "the control must show the program would run"
        );
        fs::remove_file(&m.ran).unwrap();
    }
    let h = History::new();
    let c = Cancel::default();
    let page = h.log(&lab, FOLDER, 0, &c).unwrap();
    assert_eq!(page.commits.len(), 5);
    assert_eq!(page.commits[0].hash, hash);
    assert!(hash.starts_with(&page.commits[0].short));
    assert_eq!(page.commits[0].subject, "Signed commit");
    assert!(!m.ran.exists(), "the list ran the program");
    let detail = h.commit(&lab, &hash[..10], FOLDER, &c).unwrap();
    assert_eq!(detail.commit, page.commits[0]);
    assert_eq!(detail.body, "The body.");
    assert_eq!(detail.spec_files.len(), 1);
    assert_eq!(detail.spec_files[0].after.as_deref(), Some("assinado\n"));
    assert!(!m.ran.exists(), "the detail ran the program");
    h.changes(&lab, &parent, Some(&hash), FOLDER, &c).unwrap();
    h.changes(&lab, &hash, None, FOLDER, &c).unwrap();
    every_discovery(&lab);
    assert!(!m.ran.exists(), "another call ran the program");
}

/// Discovery goes through the same hardening as the history.
#[cfg(unix)]
#[test]
fn discovery_has_the_hardening_of_the_history() {
    let f = Fixtures::new();
    let lab = f.lab();
    let tmp = tempfile::tempdir().unwrap();
    let calls = tmp.path().join("calls");
    let fake = tmp.path().join("git");
    script(
        &fake,
        &format!(
            "echo \"$GIT_NO_LAZY_FETCH $GIT_ALLOW_PROTOCOL $*\" >> '{}'\nexec git \"$@\"",
            calls.display()
        ),
    );
    // Retried: "Text file busy" while another test thread forks.
    for _ in 0..50 {
        let mut git = GitResolver::with_binary(&fake);
        if git.project(&lab).git_error.is_none() && git.worktrees(&lab).is_ok() {
            break;
        }
        let _ = fs::remove_file(&calls);
        std::thread::sleep(Duration::from_millis(20));
    }
    let calls = fs::read_to_string(&calls).unwrap();
    for sub in ["rev-parse", "symbolic-ref", "config --get", "worktree list"] {
        assert!(calls.contains(sub), "{sub} did not run: {calls}");
    }
    for call in calls.lines() {
        assert!(call.starts_with("1 no-protocol "), "{call}");
        for flag in [
            "--no-pager",
            "core.fsmonitor=false",
            "log.showSignature=false",
        ] {
            assert!(call.contains(flag), "{flag} missing: {call}");
        }
    }
}

/// A partial clone of `src` through `file://`, so nothing here uses the network.
fn partial_clone(src: &Path, dest: &Path, filter: &str) {
    git(src, &["config", "uploadpack.allowFilter", "true"]);
    git(src, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    let out = git_command()
        .args(["clone", "-q", &format!("--filter={filter}"), &file_url(src)])
        .arg(dest)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The lab with one more commit, which renames `summary.md` and edits it, so telling the rename
/// needs the text of both.
fn lab_with_rename(f: &Fixtures) -> PathBuf {
    let lab = f.lab();
    let summary = lab.join(FOLDER).join("summary.md");
    let text = fs::read_to_string(&summary).unwrap();
    git(
        &lab,
        &[
            "mv",
            &format!("{FOLDER}/summary.md"),
            &format!("{FOLDER}/resumo.md"),
        ],
    );
    fs::write(
        lab.join(FOLDER).join("resumo.md"),
        format!("{text}\nmais\n"),
    )
    .unwrap();
    git(&lab, &["add", "."]);
    git(&lab, &["commit", "-q", "--no-gpg-sign", "-m", "rename"]);
    // Another commit on top: the files of the rename commit are not checked out by the clone.
    fs::write(lab.join(FOLDER).join("resumo.md"), "reescrito\n").unwrap();
    git(&lab, &["add", "."]);
    git(&lab, &["commit", "-q", "--no-gpg-sign", "-m", "rewrite"]);
    lab
}

/// What the panel answers in a partial clone without the old contents, with `h`.
fn reads_without_downloading(h: &History, clone: &Path) {
    let c = Cancel::default();
    let m = marker();
    // What `git` would run to reach the remote, if it got that far.
    git(clone, &["config", "remote.origin.uploadpack", &m.program]);
    git(clone, &["config", "log.follow", "true"]);
    git(clone, &["config", "diff.renames", "copies"]);
    let before = snapshot(&clone.join(".git"));
    let page = h.log(clone, FOLDER, 0, &c).unwrap();
    assert_eq!(page.commits.len(), 6);
    let by = |end: &str| {
        page.commits
            .iter()
            .find(|x| x.subject.ends_with(end))
            .unwrap()
            .clone()
    };
    let (head, rename, t1) = (by("rewrite"), by("rename"), by("(T1)"));

    // The current version is here, an old one is not, and a file that never existed still says so.
    let resumo = format!("{FOLDER}/resumo.md");
    let summary = format!("{FOLDER}/summary.md");
    let here = h.files_at(clone, &head.hash, std::slice::from_ref(&resumo), &c);
    assert_eq!(here.unwrap(), [Some("reescrito\n".to_owned())]);
    let e = h
        .files_at(clone, &t1.hash, std::slice::from_ref(&summary), &c)
        .unwrap_err();
    assert_eq!(e.code(), "content_not_local", "{e}");
    for nope in ["nope.md", "two words.md"] {
        let absent = h.files_at(clone, &t1.hash, &[format!("{FOLDER}/{nope}")], &c);
        assert_eq!(absent.unwrap(), [None], "{nope}");
    }

    // The detail still lists the commit and its files, and marks the ones it cannot show.
    let detail = h.commit(clone, &t1.short, FOLDER, &c).unwrap();
    assert_eq!(detail.commit, t1);
    assert!(detail.files.iter().any(|x| x.path == summary));
    assert_eq!(detail.spec_files.len(), 1);
    let file = &detail.spec_files[0];
    assert!(file.not_local && file.before.is_none() && file.after.is_none());
    // One side here and the other not.
    let top = h.commit(clone, &head.hash, FOLDER, &c).unwrap();
    assert!(top.spec_files[0].not_local);
    assert_eq!(top.spec_files[0].after.as_deref(), Some("reescrito\n"));
    assert_eq!(top.spec_files[0].before, None);

    // A rename that needs the contents shows as deleted and added.
    let status = |changes: &[quire_core::history::Change]| -> Vec<(ChangeStatus, String)> {
        changes.iter().map(|x| (x.status, x.path.clone())).collect()
    };
    let apart = [
        (ChangeStatus::Added, resumo.clone()),
        (ChangeStatus::Deleted, summary.clone()),
    ];
    let detail = h.commit(clone, &rename.hash, FOLDER, &c).unwrap();
    assert_eq!(status(&detail.files), apart);
    let between = h
        .changes(clone, &t1.hash, Some(&rename.hash), FOLDER, &c)
        .unwrap();
    for change in &apart {
        assert!(status(&between).contains(change), "{between:?}");
    }
    // Against the disk, the old contents are needed to say what changed.
    let e = h.changes(clone, &t1.hash, None, FOLDER, &c).unwrap_err();
    assert_eq!(e.code(), "content_not_local", "{e}");
    // A hash that is nowhere is still "not found".
    let e = h.commit(clone, &"1".repeat(40), FOLDER, &c).unwrap_err();
    assert_eq!(e.code(), "commit_not_found", "{e}");
    every_discovery(clone);

    assert!(!m.ran.exists(), "git tried to reach the remote");
    assert_eq!(
        snapshot(&clone.join(".git")),
        before,
        ".git changed: something was downloaded"
    );
}

/// No history read downloads what a partial clone left out.
#[test]
fn a_partial_clone_is_read_without_downloading() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("partial");
    partial_clone(&lab, &clone, "blob:none");
    reads_without_downloading(&History::new(), &clone);
    // Control: plain git does download the old file from the same clone.
    git(&clone, &["config", "--unset", "remote.origin.uploadpack"]);
    let before = snapshot(&clone.join(".git"));
    git(
        &clone,
        &["cat-file", "-p", &format!("HEAD~2:{FOLDER}/summary.md")],
    );
    assert_ne!(
        snapshot(&clone.join(".git")),
        before,
        "the control must show plain git downloads"
    );
}

/// The same with a `git` that does not know `GIT_NO_LAZY_FETCH` (before 2.45.0 and its
/// backports): here, the current one without the variable.
#[cfg(unix)]
#[test]
fn a_git_without_the_lazy_fetch_switch_downloads_nothing_either() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("partial");
    partial_clone(&lab, &clone, "blob:none");
    let old = tmp.path().join("git");
    script(&old, "unset GIT_NO_LAZY_FETCH\nexec git \"$@\"");
    let h = History::new().with_binary(&old);
    retry_busy(|| h.is_shallow(&clone, &Cancel::default())).unwrap();
    reads_without_downloading(&h, &clone);
}

/// A clone without the trees cannot even list the commits of a folder: the answer says why.
#[test]
fn a_clone_without_trees_says_the_content_is_not_here() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("treeless");
    partial_clone(&lab, &clone, "tree:0");
    let before = snapshot(&clone.join(".git"));
    let h = History::new();
    let c = Cancel::default();
    let old = git(&clone, &["rev-parse", "HEAD~2"]);
    for e in [
        h.log(&clone, FOLDER, 0, &c).unwrap_err(),
        h.commit(&clone, &old, FOLDER, &c).unwrap_err(),
        h.changes(&clone, &old, None, FOLDER, &c).unwrap_err(),
        h.files_at(&clone, &old, &[format!("{FOLDER}/summary.md")], &c)
            .unwrap_err(),
    ] {
        assert_eq!(e.code(), "content_not_local", "{e}");
    }
    assert_eq!(
        snapshot(&clone.join(".git")),
        before,
        "something was downloaded"
    );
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
    let url = file_url(&lab);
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
