#![allow(clippy::unwrap_used)] // test-only crate

mod common;

use std::fs;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

use quire_core::git::{GitResolver, NameSource};
use quire_core::scan::{ScanEvent, generic_filter, scan_with_worktrees};
#[cfg(unix)]
use quire_core::{Config, GitError, index::Index};

#[test]
fn worktrees_of_the_same_repo_resolve_to_the_same_project() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::new();
    let main = git.project(&fx.path("projects/acme_gateway"));
    let inside = git.project(&fx.path("projects/.worktrees/acme-142/acme_gateway"));
    let outside = git.project(&fx.path("external/acme-170/acme_gateway"));
    assert_eq!(main.key, inside.key);
    assert_eq!(main.key, outside.key);
    assert_eq!(main.name, "acme_gateway");
    assert_eq!(main.name_source, NameSource::Origin);
    assert_eq!(main.main_root, fx.path("projects/acme_gateway"));
    assert!(main.git_error.is_none());
}

#[test]
fn repo_without_origin_uses_the_main_folder_name() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::new();
    let billing = git.project(&fx.path("projects/acme_billing"));
    assert_eq!(billing.name, "acme_billing");
    assert_eq!(billing.name_source, NameSource::Folder);
    assert_eq!(billing.origin_url, None);
    let gateway = git.project(&fx.path("projects/acme_gateway"));
    assert_ne!(billing.key, gateway.key);
}

#[test]
fn branch_and_kind_per_working_tree() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::new();
    let main = git.worktree_facts(&fx.path("projects/acme_gateway"));
    assert_eq!(main.branch.as_deref(), Some("main"));
    assert!(!main.linked);
    let wt = git.worktree_facts(&fx.path("projects/.worktrees/acme-142/acme_gateway"));
    assert_eq!(wt.branch.as_deref(), Some("feat/acme-142-service-tokens"));
    assert!(wt.linked);
    let ext = git.worktree_facts(&fx.path("external/acme-170/acme_gateway"));
    assert_eq!(ext.branch.as_deref(), Some("feat/acme-170-rate-limit"));
    assert!(ext.linked);
}

#[test]
fn worktree_outside_scan_paths_is_scanned_too() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::new();
    let mut found = vec![];
    let report = scan_with_worktrees(&[fx.projects()], &generic_filter, &mut git, |e| {
        if let ScanEvent::Found(d) = e {
            found.push(d.spec_dir);
        }
    });
    let external = fx.path("external");
    let ext: Vec<_> = found.iter().filter(|p| p.starts_with(&external)).collect();
    assert_eq!(ext.len(), 3, "{ext:?}");
    assert_eq!(report.found, 12);
    let mut unique = found.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), found.len());
}

#[test]
fn without_git_the_scan_still_works() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::with_binary("/nonexistent/quire-test-git");
    let mut found = 0;
    scan_with_worktrees(&[fx.projects()], &generic_filter, &mut git, |e| {
        if let ScanEvent::Found(_) = e {
            found += 1;
        }
    });
    assert_eq!(found, 9);
}

/// A `git` that runs `body` with the arguments and then the real one. Each call leaves a line in
/// the returned file: the folder of `-C` and what follows the hardening.
#[cfg(unix)]
fn logged_git(dir: &Path, body: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (fake, calls) = (dir.join("git"), dir.join("calls"));
    let text = format!(
        "#!/bin/sh\n[ \"$1\" = --ready ] && exit 0\nall=\"$*\"\necho \"$2 ${{all#*log.follow=false }}\" >> '{}'\n{body}\nexec git \"$@\"\n",
        calls.display()
    );
    fs::write(&fake, text).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    // "Text file busy" while another test thread forks with it open for writing.
    while Command::new(&fake).arg("--ready").status().is_err() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (fake, calls)
}

#[cfg(unix)]
const CHECK: &str = "-c quire.probe=true config -z --no-includes --get-regexp ";

/// Reads `calls`, requires a check of the same folder right before each command, and returns
/// the commands.
#[cfg(unix)]
fn checked_commands(calls: &Path) -> Vec<String> {
    let calls = fs::read_to_string(calls).unwrap();
    let lines: Vec<&str> = calls.lines().collect();
    let commands = lines.chunks(2).map(|pair| {
        let [check, command] = pair else {
            panic!("a call without its pair: {calls}");
        };
        let (checked, what) = check.split_once(' ').unwrap();
        let (dir, command) = command.split_once(' ').unwrap();
        assert!(what.starts_with(CHECK), "{what} ran unchecked: {calls}");
        assert!(!command.starts_with(CHECK), "checked twice: {calls}");
        assert_eq!(checked, dir, "another folder was checked: {calls}");
        command.to_owned()
    });
    commands.collect()
}

/// The app reconciles after each save, and the progress must follow within a second (CHK-05). A
/// process is what costs there, most of all on Windows, so this counts them: for each working
/// tree one command, for each project one more, and the check of each.
#[cfg(unix)]
#[test]
fn a_reconcile_starts_two_processes_per_working_tree_and_two_per_project() {
    let fx = common::Fixtures::new();
    let tmp = tempfile::tempdir().unwrap();
    let (fake, calls) = logged_git(tmp.path(), "");
    let mut index = Index::open_in_memory().unwrap();
    // The second round is the one after a save: nothing is left from the first.
    for round in 1..=2 {
        let _ = fs::remove_file(&calls);
        let mut git = GitResolver::with_binary(&fake);
        let report = index
            .reconcile(&[fx.projects()], &Config::default(), &mut git, |_| {})
            .unwrap();
        assert_eq!(report.path_errors, 0);
        let commands = checked_commands(&calls);
        let count = |sub: &str| commands.iter().filter(|c| c.starts_with(sub)).count();
        // Three working trees of acme_gateway and one of acme_billing.
        assert_eq!(count("rev-parse "), 4, "round {round}: {commands:?}");
        assert_eq!(count("worktree list "), 2, "round {round}: {commands:?}");
        assert_eq!(commands.len(), 6, "round {round}: {commands:?}");
    }
    let gateway = GitResolver::with_binary(&fake).project(&fx.path("projects/acme_gateway"));
    assert_eq!(gateway.name_source, NameSource::Origin);
}

/// The check is not kept from one command to the next: an include that appears after the first
/// one is refused, and so is one that appears before the branch is asked on its own.
#[cfg(unix)]
#[test]
fn an_include_added_between_two_commands_is_refused() {
    let fx = common::Fixtures::new();
    let repo = fx.path("projects/acme_gateway");
    let config = repo.join(".git").join("config");
    let original = fs::read_to_string(&config).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let add = |after: &str| {
        format!(
            "case \"$*\" in *{after}*) git \"$@\"; code=$?; printf '[include]\\n\\tpath = /nonexistent\\n' >> '{}'; exit $code;; esac",
            config.display()
        )
    };

    let (fake, calls) = logged_git(tmp.path(), &add("rev-parse"));
    let mut git = GitResolver::with_binary(&fake);
    assert_eq!(git.worktrees(&repo), Err(GitError::ConfigIncludes));
    let said = fs::read_to_string(&calls).unwrap();
    assert!(!said.contains("worktree list"), "{said}");
    fs::write(&config, &original).unwrap();

    // Without commits the first command fails, and the ones in its place are checked as well.
    git_in(&repo, &["symbolic-ref", "HEAD", "refs/heads/unborn"]);
    let tmp = tempfile::tempdir().unwrap();
    let (fake, calls) = logged_git(tmp.path(), &add("--verify"));
    let mut git = GitResolver::with_binary(&fake);
    assert_eq!(git.worktrees(&repo), Err(GitError::ConfigIncludes));
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 3);
}

fn git_in(repo: &Path, args: &[&str]) -> Option<String> {
    let out = common::git_command()
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    (out.status.success() && !out.stdout.is_empty())
        .then(|| String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

/// The branch comes with the folders in one command, and is the one `symbolic-ref` gives.
#[test]
fn the_branch_is_the_one_symbolic_ref_gives() {
    let fx = common::Fixtures::new();
    let repo = fx.path("projects/acme_gateway");
    let check = |what: &str, expected: Option<&str>| {
        let says = git_in(&repo, &["symbolic-ref", "--short", "-q", "HEAD"]);
        assert_eq!(says.as_deref(), expected, "{what}: the control");
        let mut git = GitResolver::new();
        assert_eq!(git.worktree_facts(&repo).branch, says, "{what}");
        let project = git.project(&repo);
        assert_eq!(project.git_error, None, "{what}");
        assert_eq!(project.main_root, repo, "{what}");
        assert_eq!(project.name_source, NameSource::Origin, "{what}");
    };
    let set = |args: &[&str]| {
        git_in(&repo, args);
    };
    check("a branch", Some("main"));
    fs::write(repo.join("HEAD"), "a file\n").unwrap();
    check("a file named HEAD", Some("main"));
    set(&["update-ref", "refs/tags/main", "HEAD"]);
    check("a tag with the name of the branch", Some("heads/main"));
    set(&["update-ref", "-d", "refs/tags/main"]);
    for other in ["refs/tags/HEAD", "refs/heads/HEAD"] {
        set(&["update-ref", other, "refs/heads/main"]);
        check(other, Some("main"));
        set(&["update-ref", "-d", other]);
    }
    set(&["symbolic-ref", "HEAD", "refs/heads/feat/unborn"]);
    check("no commits, with a file named HEAD", Some("feat/unborn"));
    set(&["symbolic-ref", "HEAD", "refs/heads/main"]);
    set(&["update-ref", "--no-deref", "HEAD", "refs/heads/main"]);
    check("detached", None);
}

/// The resolver of the console commands gives what git says, for a repository git made.
#[test]
fn the_files_say_what_git_says() {
    let fx = common::Fixtures::new();
    let mut git = GitResolver::new();
    let mut files = GitResolver::within(&[fx.root().canonicalize().unwrap()]);
    let trees = [
        "projects/acme_gateway",
        "projects/.worktrees/acme-142/acme_gateway",
        "external/acme-170/acme_gateway",
        "projects/acme_billing",
    ];
    for tree in trees {
        let at = fx.path(tree).canonicalize().unwrap();
        let (a, b) = (git.project(&at), files.project(&at));
        assert_eq!((a.name, a.name_source), (b.name, b.name_source), "{tree}");
        assert_eq!((a.origin_url, a.git_error), (b.origin_url, b.git_error));
        let same = |a: &Path, b: &Path| a.canonicalize().unwrap() == b.canonicalize().unwrap();
        assert!(same(&a.key, &b.key) && same(&a.main_root, &b.main_root));
        let (a, b) = (git.worktree_facts(&at), files.worktree_facts(&at));
        assert_eq!((a.branch, a.linked), (b.branch, b.linked), "{tree}");
        assert!(files.head_is_known(&at));
        let mut listed: Vec<_> = git.worktrees(&at).unwrap();
        listed.retain(|w| !w.prunable);
        let mut listed: Vec<_> = listed
            .iter()
            .map(|w| w.path.canonicalize().unwrap())
            .collect();
        let known = files.known_worktrees(&at).unwrap();
        let mut here = known.here;
        listed.sort();
        here.sort();
        assert_eq!((listed, false), (here, known.elsewhere), "{tree}");
    }
}
