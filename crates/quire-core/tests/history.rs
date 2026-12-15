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
#[cfg(unix)]
use quire_core::GitError;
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
    every_discovery_with(GitResolver::new(), repo);
}

fn every_discovery_with(mut git: GitResolver, repo: &Path) {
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
/// a file inside is, as the scan lists it. A named pipe is listed by the scan (MSG-04) and is not
/// added here: git does not track it.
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
    let made = Command::new("mkfifo").arg(dir.join("pipe.md")).status();
    assert!(made.unwrap().success());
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
    let ready = "[ \"$1\" = --ready ] && exit 0";
    fs::write(path, format!("#!/bin/sh\n{ready}\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    // See `retry_busy`: once it starts, no other thread holds it open any more.
    for _ in 0..50 {
        if Command::new(path).arg("--ready").status().is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("{} does not start", path.display());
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

/// A value that turns a setting off must not be taken as the name of a program, which is all that
/// `core.fsmonitor` is in old versions. A new `git` passes with `false` there too, so the case
/// that does not depend on the version is in `gitcmd`.
#[cfg(unix)]
#[test]
fn no_setting_is_taken_as_the_name_of_a_program() {
    let f = Fixtures::new();
    let lab = f.lab();
    let tmp = tempfile::tempdir().unwrap();
    let ran = tmp.path().join("ran");
    let programs = tmp.path().join("programs");
    fs::create_dir(&programs).unwrap();
    for name in ["false", "true", "cat"] {
        script(
            &programs.join(name),
            &format!("echo {name} >> '{}'\nexit 1", ran.display()),
        );
    }
    let wrapper = tmp.path().join("git");
    script(
        &wrapper,
        &format!("PATH='{}':\"$PATH\" exec git \"$@\"", programs.display()),
    );
    // Control: a program named by the setting would be found and leave its mark.
    for _ in 0..50 {
        let _ = Command::new(&wrapper)
            .arg("-C")
            .arg(&lab)
            .args(["-c", "core.fsmonitor=cat", "status"])
            .output();
        if ran.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ran.exists(), "the control must run the program");
    fs::remove_file(&ran).unwrap();

    every_operation(&History::new().with_binary(&wrapper), &lab);
    every_discovery_with(GitResolver::with_binary(&wrapper), &lab);
    assert!(
        !ran.exists(),
        "ran: {}",
        fs::read_to_string(&ran).unwrap_or_default()
    );
}

/// The history and the discovery of a repository that includes other configuration files are
/// refused, and nothing opens what an include names. The first include names a fifo: whoever
/// opened it would block until the timeout of the call, and no refusal would come out of it. The
/// second is readable and says the clone is partial; what it says is not read either, because the
/// directive alone is what the repository is refused for.
#[cfg(unix)]
#[test]
fn config_includes_are_refused_without_opening_what_they_name() {
    let f = Fixtures::new();
    let lab = f.lab();
    // The helper `git` of the test follows includes, so the hash comes first.
    let hash = git(&lab, &["rev-parse", "HEAD"]);
    let tmp = tempfile::tempdir().unwrap();
    let fifo = tmp.path().join("included.cfg");
    let status = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(status.success(), "mkfifo {}", fifo.display());
    let said = tmp.path().join("said.cfg");
    fs::write(&said, "remote.origin.promisor = true\n").unwrap();

    let config = lab.join(".git").join("config");
    let original = fs::read_to_string(&config).unwrap();
    let includes = |target: &Path| {
        let mut text = original.clone();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("[include]\n\tpath = \"{}\"\n", target.display()));
        fs::write(&config, text).unwrap();
    };

    for (what, target) in [
        ("a fifo", &fifo),
        ("a file that would say the clone is partial", &said),
    ] {
        includes(target);
        let before = snapshot(&lab.join(".git"));
        for (name, answer) in each_operation_at(&History::new(), &lab, &hash) {
            let e = answer.expect_err(name);
            assert_eq!(e.code(), "git_config_includes", "{what}, {name}: {e}");
        }
        assert_eq!(snapshot(&lab.join(".git")), before, "{what}: .git changed");
        // The discovery refuses too: no command of the app runs against this configuration.
        let mut resolver = GitResolver::new();
        assert_eq!(
            resolver.worktrees(&lab).unwrap_err(),
            GitError::ConfigIncludes,
            "{what}: discovery"
        );
        assert_eq!(
            resolver.project(&lab).git_error,
            Some(GitError::ConfigIncludes),
            "{what}: project"
        );
        fs::write(&config, &original).unwrap();
    }

    // Without an include, the same repository is read: the refusal is about the directive.
    every_operation(&History::new(), &lab);
    every_discovery(&lab);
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
    // A repository without commits takes the command of its own for the branch.
    let unborn = f.root().join("unborn");
    fs::create_dir(&unborn).unwrap();
    git(&unborn, &["init", "-q", "-b", "main"]);
    // Retried: "Text file busy" while another test thread forks.
    for _ in 0..50 {
        let mut git = GitResolver::with_binary(&fake);
        if git.project(&lab).git_error.is_none()
            && git.worktrees(&lab).is_ok()
            && git.project(&unborn).git_error.is_none()
        {
            break;
        }
        let _ = fs::remove_file(&calls);
        std::thread::sleep(Duration::from_millis(20));
    }
    let calls = fs::read_to_string(&calls).unwrap();
    let mut transports = std::collections::BTreeSet::new();
    for sub in [
        "rev-parse",
        "symbolic-ref",
        "config -z --no-includes --get-regexp",
        "worktree list",
    ] {
        assert!(calls.contains(sub), "{sub} did not run: {calls}");
    }
    for call in calls.lines() {
        assert!(call.starts_with("1 none-"), "{call}");
        assert!(
            transports.insert(call.split(' ').nth(1)),
            "the name of the transport was used before: {call}"
        );
        for flag in [
            "--no-pager",
            "-c core.fsmonitor= -c",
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

/// Whether the `git` of this machine really stops every download with `GIT_NO_LAZY_FETCH`. Asked
/// by looking for a rename in a clone without the files, not by the version.
fn system_git_has_the_switch(lab: &Path) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("probe");
    partial_clone(lab, &clone, "blob:none");
    let before = snapshot(&clone.join(".git"));
    git_command()
        .arg("-C")
        .arg(&clone)
        .args(["diff-tree", "-r", "-M", "--name-status", "HEAD~2", "HEAD~1"])
        .env("GIT_NO_LAZY_FETCH", "1")
        .output()
        .unwrap();
    snapshot(&clone.join(".git")) == before
}

/// The six operations of the history, each one called on its own.
fn each_operation(h: &History, repo: &Path) -> Vec<(&'static str, Result<(), HistoryError>)> {
    // A raw `git` follows configuration includes, so a repository that has them cannot come here
    // for its hash: `each_operation_at` takes one read before they existed.
    each_operation_at(h, repo, &git(repo, &["rev-parse", "HEAD"]))
}

/// The same operations with a hash that is already known.
fn each_operation_at(
    h: &History,
    repo: &Path,
    hash: &str,
) -> Vec<(&'static str, Result<(), HistoryError>)> {
    let c = Cancel::default();
    let path = format!("{FOLDER}/design.md");
    vec![
        ("log", h.log(repo, FOLDER, 0, &c).map(drop)),
        ("resolve", h.resolve(repo, hash, &c).map(drop)),
        ("files_at", h.files_at(repo, hash, &[path], &c).map(drop)),
        (
            "changes",
            h.changes(repo, hash, Some(hash), FOLDER, &c).map(drop),
        ),
        (
            "changes to the disk",
            h.changes(repo, hash, None, FOLDER, &c).map(drop),
        ),
        ("commit", h.commit(repo, hash, FOLDER, &c).map(drop)),
        ("is_shallow", h.is_shallow(repo, &c).map(drop)),
    ]
}

/// Every operation is refused with `code`, and nothing in the repository changes or runs.
fn every_operation_is_refused(h: &History, repo: &Path, code: &str) {
    let m = marker();
    let url = git(
        repo,
        &["config", "--default", "", "--get", "remote.origin.url"],
    );
    if !url.is_empty() {
        git(repo, &["config", "remote.origin.uploadpack", &m.program]);
    }
    let before = snapshot(&repo.join(".git"));
    for (name, answer) in each_operation(h, repo) {
        let e = answer.expect_err(name);
        assert_eq!(e.code(), code, "{name}: {e}");
        assert!(e.to_string().contains("git 2.45.1 or newer"), "{name}: {e}");
    }
    assert_eq!(snapshot(&repo.join(".git")), before, ".git changed");
    assert!(!m.ran.exists(), "git tried to reach the remote");
}

#[cfg(unix)]
fn every_operation_is_read(h: &History, repo: &Path) {
    for (name, answer) in each_operation(h, repo) {
        answer.unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// No history read downloads what a partial clone left out, whatever `git` this machine has:
/// with the switch the history reads what is here, without it nothing is read.
#[test]
fn a_partial_clone_is_read_without_downloading() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("partial");
    partial_clone(&lab, &clone, "blob:none");
    if system_git_has_the_switch(&lab) {
        reads_without_downloading(&History::new(), &clone);
    } else {
        every_operation_is_refused(&History::new(), &clone, "partial_clone_old_git");
        every_discovery(&clone);
    }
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

/// A `git` that ignores `GIT_NO_LAZY_FETCH` and answers `--version` with the text of `version`,
/// which a test can change. Every call is kept in `calls`.
#[cfg(unix)]
struct OldGit {
    _tmp: tempfile::TempDir,
    binary: PathBuf,
    version: PathBuf,
    calls: PathBuf,
}

/// The call that asks whether the clone is complete.
#[cfg(unix)]
const CHECK: &str = "quire.probe";

#[cfg(unix)]
impl OldGit {
    fn new(version: &str) -> Self {
        Self::with(version, "")
    }

    /// `extra` runs before the real `git`.
    fn with(version: &str, extra: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let old = Self {
            binary: tmp.path().join("git"),
            version: tmp.path().join("version"),
            calls: tmp.path().join("calls"),
            _tmp: tmp,
        };
        old.says(version);
        script(
            &old.binary,
            &format!(
                "echo \"$*\" >> '{}'\nunset GIT_NO_LAZY_FETCH\n\
                 for last; do :; done\n\
                 if [ \"$last\" = --version ]; then cat '{}'; exit; fi\n{extra}\nexec git \"$@\"",
                old.calls.display(),
                old.version.display()
            ),
        );
        old
    }

    fn says(&self, version: &str) {
        fs::write(&self.version, format!("{version}\n")).unwrap();
    }

    fn history(&self) -> History {
        History::new().with_binary(&self.binary)
    }

    /// The calls since the last time.
    fn calls(&self) -> Vec<String> {
        let text = fs::read_to_string(&self.calls).unwrap_or_default();
        let _ = fs::remove_file(&self.calls);
        text.lines().map(str::to_owned).collect()
    }

    /// Only the check and the version ran: nothing that reads the repository's content.
    fn only_checked(&self) {
        let calls = self.calls();
        assert!(!calls.is_empty());
        for call in calls {
            assert!(
                call.contains(CHECK) || call.ends_with(" --version"),
                "ran before the refusal: {call}"
            );
        }
    }
}

/// A `git` without the switch never reads a partial clone: every operation is refused before any
/// content is asked for, and the rest of the app keeps its project, branch and worktrees.
#[cfg(unix)]
#[test]
fn a_partial_clone_is_refused_with_an_old_git_before_anything_is_read() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    for (filter, version) in [
        ("blob:none", "git version 2.43.0"),
        ("tree:0", "git version 2.30.2"),
        ("blob:none", "git version 2.45.0"),
    ] {
        let clone = tmp.path().join(version.replace(' ', "-"));
        partial_clone(&lab, &clone, filter);
        let old = OldGit::new(version);
        every_operation_is_refused(&old.history(), &clone, "partial_clone_old_git");
        old.only_checked();
        let e = old
            .history()
            .log(&clone, FOLDER, 0, &Cancel::default())
            .unwrap_err();
        let found = version.strip_prefix("git version ").unwrap();
        assert!(e.to_string().ends_with(&format!("found {found}")), "{e}");
        every_discovery_with(GitResolver::with_binary(&old.binary), &clone);
    }
}

/// A complete clone is read by any `git`, also one whose version says nothing, and its version is
/// not even asked.
#[cfg(unix)]
#[test]
fn a_complete_clone_is_read_by_any_git() {
    let f = Fixtures::new();
    let lab = f.lab();
    for version in [
        "git version 2.30.2",
        "git version next",
        "",
        "something else",
    ] {
        let old = OldGit::new(version);
        every_operation(&old.history(), &lab);
        every_operation_is_read(&old.history(), &lab);
        assert!(!old.calls().iter().any(|c| c.ends_with(" --version")));
    }
}

/// With a partial clone, a version that cannot be read is not trusted.
#[cfg(unix)]
#[test]
fn an_unknown_version_does_not_read_a_partial_clone() {
    let f = Fixtures::new();
    let lab = f.lab();
    git(&lab, &["config", "remote.origin.promisor", "true"]);
    for version in ["git version next", "", "something else", "git version 2.46"] {
        let old = OldGit::new(version);
        every_operation_is_refused(&old.history(), &lab, "partial_clone_old_git");
        old.only_checked();
    }
    let old = OldGit::new("something else");
    let e = old
        .history()
        .log(&lab, FOLDER, 0, &Cancel::default())
        .unwrap_err();
    assert!(
        e.to_string()
            .ends_with("the installed version could not be read"),
        "{e}"
    );
    // Nor is one that fails to say it.
    let failing = OldGit::new("git version 2.50.0");
    fs::remove_file(&failing.version).unwrap();
    every_operation_is_refused(&failing.history(), &lab, "partial_clone_old_git");
}

/// The settings that make a clone partial count in the configuration of the repository and in the
/// one of a worktree. An include is refused before what it names is read, and the file of the user
/// is not read at all: the commands of the app skip it, so a setting there changes nothing.
#[cfg(unix)]
#[test]
fn a_partial_clone_is_seen_where_the_repository_says_it() {
    for (key, value) in [
        ("extensions.partialClone", "origin"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.partialclonefilter", "blob:none"),
    ] {
        for place in ["repository", "worktree", "include", "user"] {
            let f = Fixtures::new();
            let lab = f.lab();
            let home = tempfile::tempdir().unwrap();
            // `GIT_CONFIG_GLOBAL` of the app already names a file that cannot be read, so HOME is
            // all that is left for the file of the user to be found at all.
            let old = OldGit::with(
                "git version 2.43.0",
                &format!("export HOME='{}'", home.path().display()),
            );
            every_operation_is_read(&old.history(), &lab);
            let included = home.path().join("included");
            match place {
                "include" => {
                    git(
                        &lab,
                        &["config", "-f", &included.to_string_lossy(), key, value],
                    );
                    git(
                        &lab,
                        &["config", "include.path", &included.to_string_lossy()],
                    );
                }
                "worktree" => {
                    git(&lab, &["config", "extensions.worktreeConfig", "true"]);
                    git(&lab, &["config", "--worktree", key, value]);
                }
                "user" => {
                    let file = home.path().join(".gitconfig");
                    git(&lab, &["config", "-f", &file.to_string_lossy(), key, value]);
                }
                _ => {
                    git(&lab, &["config", key, value]);
                }
            }
            old.calls();
            let code = match place {
                // The file exists and says it, and the history is read anyway.
                "user" => {
                    every_operation(&old.history(), &lab);
                    continue;
                }
                "include" => "git_config_includes",
                _ => "partial_clone_old_git",
            };
            for (name, answer) in each_operation(&old.history(), &lab) {
                let e = answer.expect_err(&format!("{key} in {place}: {name}"));
                assert_eq!(e.code(), code, "{key} in {place}: {e}");
            }
            old.only_checked();
        }
    }
}

/// A check that fails, says something else, stops half way or takes too long is no answer. An old
/// `git` is refused with the version it would need; a new one is refused with the configuration
/// that was not checked, because nothing may run where the includes are unknown. An answer that
/// there are none is enough for both, and the clone is read.
#[cfg(unix)]
#[test]
fn a_check_without_an_answer_reads_nothing_with_an_old_git() {
    let f = Fixtures::new();
    let lab = f.lab();
    for (check, answers) in [
        ("exit 1", false),
        ("echo broken >&2; exit 128", false),
        ("exit 0", false),
        ("echo something else; exit 0", false),
        (
            "printf 'remote.origin.url\\nx\\0quire.probe\\ntrue\\0'; exit 0",
            false,
        ),
        ("printf 'quire.probe\\ntrue'; exit 0", false),
        ("printf 'quire.probe\\ntrue\\0'; exit 1", false),
        ("exec sleep 9.8765", false),
        // The whole answer, ending with the marker that says it is complete: no include, no
        // remote that promises objects.
        ("printf 'quire.probe\\ntrue\\0'; exit 0", true),
    ] {
        let extra = format!("case \"$*\" in *{CHECK}*) {check};; esac");
        let old = OldGit::with("git version 2.43.0", &extra);
        let h = old.history().with_timeout(Duration::from_millis(700));
        if answers {
            every_operation(&h, &lab);
        } else {
            every_operation_is_refused(&h, &lab, "clone_not_checked");
            old.only_checked();
        }
        // Not an error of an old git only: the switch ends the question of the version, but not
        // the one of the includes, which the answer has to have settled.
        old.says("git version 2.45.1");
        let h = old.history().with_timeout(Duration::from_millis(700));
        for (name, answer) in each_operation(&h, &lab) {
            if answers {
                answer.unwrap_or_else(|e| panic!("{check}, {name}: {e}"));
            } else {
                let e = answer.expect_err(name);
                assert_eq!(e.code(), "git_config_not_checked", "{check}, {name}: {e}");
            }
        }
    }
}

/// The answer is not kept: a repository that becomes partial and a `git` that is replaced are
/// seen by the next call of the same `History`.
#[cfg(unix)]
#[test]
fn a_repository_or_a_git_that_changes_is_checked_again() {
    let f = Fixtures::new();
    let lab = f.lab();
    let old = OldGit::new("git version 2.43.0");
    let h = old.history();
    every_operation_is_read(&h, &lab);
    git(&lab, &["config", "remote.origin.promisor", "true"]);
    every_operation_is_refused(&h, &lab, "partial_clone_old_git");
    old.says("git version 2.45.1");
    every_operation_is_read(&h, &lab);
    old.says("git version 2.45.0");
    every_operation_is_refused(&h, &lab, "partial_clone_old_git");
    git(&lab, &["config", "--unset", "remote.origin.promisor"]);
    every_operation_is_read(&h, &lab);
}

/// Discovery is not refused in a partial clone because it reads no object: it gives the same
/// answers when the repository has none left.
#[test]
fn discovery_reads_no_object() {
    let f = Fixtures::new();
    let lab = f.lab();
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("partial");
    partial_clone(&lab, &clone, "blob:none");
    let m = marker();
    git(&clone, &["config", "remote.origin.uploadpack", &m.program]);
    let objects = clone.join(".git").join("objects");
    fs::remove_dir_all(&objects).unwrap();
    fs::create_dir(&objects).unwrap();
    let before = snapshot(&clone.join(".git"));
    every_discovery(&clone);
    assert!(!m.ran.exists(), "git tried to reach the remote");
    assert_eq!(snapshot(&clone.join(".git")), before, ".git changed");
}

/// A clone without the trees cannot even list the commits of a folder: the answer says why.
#[test]
fn a_clone_without_trees_says_the_content_is_not_here() {
    let f = Fixtures::new();
    let lab = lab_with_rename(&f);
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("treeless");
    partial_clone(&lab, &clone, "tree:0");
    let h = History::new();
    if !system_git_has_the_switch(&lab) {
        every_operation_is_refused(&h, &clone, "partial_clone_old_git");
        return;
    }
    let before = snapshot(&clone.join(".git"));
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
        assert!(
            matches!(
                h.commit(dir.path(), bad, "a", &c),
                Err(HistoryError::InvalidHash(_))
            ),
            "{bad}"
        );
        assert!(
            matches!(
                h.changes(dir.path(), "abc1234", Some(bad), "a", &c),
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
        assert!(
            matches!(
                h.files_at(dir.path(), "abc1234", &[bad.to_owned()], &c),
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
    // It answers that the clone is complete, and everything else takes too long.
    script(
        &fake,
        &format!(
            "case \"$*\" in *{CHECK}*) printf 'quire.probe\\ntrue\\0'; exit;; esac\nexec sleep 9.4321"
        ),
    );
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
    // Without even that answer, the call says it took too long.
    script(&fake, "exec sleep 9.4321");
    assert!(matches!(
        h.log(tmp.path(), "a", 0, &c),
        Err(HistoryError::Timeout { .. })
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
