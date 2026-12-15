#![allow(clippy::unwrap_used)] // test-only crate

//! Which copy opens by default (DUP-04, DEF-01..DEF-04), on a real repository with a linked
//! worktree.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, InstanceSummary};
use quire_core::model::InstanceKind;
use quire_core::reference_index::{TargetKind, UsedKind};

const CITED: &str = "acme-7-pagination";
const CITING: &str = "acme-8-export";

fn git(repo: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    // A fixed identity: without one, git may look the host name up on the network.
    for (key, value) in [
        ("GIT_AUTHOR_NAME", "Fixture"),
        ("GIT_AUTHOR_EMAIL", "fixture@example.invalid"),
        ("GIT_COMMITTER_NAME", "Fixture"),
        ("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
    ] {
        cmd.env(key, value);
    }
    let out = cmd.arg("-C").arg(repo).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn spec_dir(root: &Path, folder: &str) -> PathBuf {
    root.join(".specs").join("features").join(folder)
}

/// Gives both specs of a copy the same modification time.
fn set_modified(root: &Path, secs: u64) {
    for folder in [CITED, CITING] {
        fs::File::options()
            .write(true)
            .open(spec_dir(root, folder).join("spec.md"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
}

fn append(root: &Path, text: &str) {
    for folder in [CITED, CITING] {
        let path = spec_dir(root, folder).join("spec.md");
        let old = fs::read_to_string(&path).unwrap();
        fs::write(path, old + text).unwrap();
    }
}

/// The main checkout and the linked worktree of a new repository.
fn repo_with_worktree(tmp: &Path) -> (PathBuf, PathBuf) {
    let main = tmp.join("main").join("acme_api");
    for (folder, text) in [
        (CITED, "# Pagination\n"),
        (CITING, "# Export\n\nSame pages as ACME-7.\n"),
    ] {
        let dir = spec_dir(&main, folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("spec.md"), text).unwrap();
    }
    git(&main, &["init", "-q", "-b", "main"]);
    git(&main, &["add", "-A"]);
    git(&main, &["commit", "-q", "-m", "chore: initial content"]);
    // Sorts before the main checkout, so a tie by path would pick it too.
    let tree = tmp.join("agent").join("acme_api");
    let target = tree.to_str().unwrap();
    git(
        &main,
        &["worktree", "add", "-q", "-b", "feat/acme-7", target],
    );
    (main, tree)
}

fn config() -> Config {
    Config::parse("[projects.acme_api]\npreset = \"sdd\"\n").unwrap()
}

/// The kinds of the copies each place opens: the list (sidebar, palette and `quire open`), the
/// issue-key link and "Referenciado em".
fn opened(index: &mut Index, tmp: &Path) -> [InstanceKind; 3] {
    index
        .reconcile(
            &[tmp.to_owned()],
            &config(),
            &mut GitResolver::new(),
            |_| {},
        )
        .unwrap();
    let list = index.list().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    let spec = |folder: &str| list[0].specs.iter().find(|s| s.folder == folder).unwrap();
    let (cited, citing) = (spec(CITED), spec(CITING));
    assert_eq!((cited.instances.len(), citing.instances.len()), (2, 2));
    let kind =
        |copies: &[InstanceSummary], id: i64| copies.iter().find(|i| i.id == id).unwrap().kind;

    let refs = index
        .references_in(citing.instances[0].id, "spec.md")
        .unwrap();
    let link = refs.iter().find(|r| r.key == "ACME-7").unwrap();
    assert_eq!(link.target.kind, TargetKind::Specs);
    assert_eq!(link.target.specs.len(), 1);

    let uses = index
        .referenced_by(cited.instances[0].id, UsedKind::IssueKey, "ACME-7")
        .unwrap();
    assert_eq!(uses.len(), 1, "{uses:?}");

    [
        cited.instances[cited.default_index].kind,
        kind(&cited.instances, link.target.specs[0].instance_id),
        kind(&citing.instances, uses[0].instance_id.unwrap()),
    ]
}

#[test]
fn def_04_a_newer_worktree_opens_only_while_its_content_differs() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, tree) = repo_with_worktree(tmp.path());
    let mut index = Index::open_in_memory().unwrap();

    // DEF-01: the worktree is newer, with the same content.
    set_modified(&main, 1_000);
    set_modified(&tree, 2_000);
    assert_eq!(opened(&mut index, tmp.path()), [InstanceKind::Checkout; 3]);

    // DEF-02: the agent writes in the worktree.
    append(&tree, "\nWritten by the agent.\n");
    set_modified(&tree, 3_000);
    assert_eq!(opened(&mut index, tmp.path()), [InstanceKind::Worktree; 3]);

    // The same text reaches the main copy, which stays the older one.
    append(&main, "\nWritten by the agent.\n");
    set_modified(&main, 2_500);
    assert_eq!(opened(&mut index, tmp.path()), [InstanceKind::Checkout; 3]);
}

#[test]
fn a_copy_that_could_not_be_read_is_not_equal_to_the_main_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (main, tree) = repo_with_worktree(tmp.path());
    set_modified(&main, 1_000);
    set_modified(&tree, 2_000);
    let db = tmp.path().join("index.sqlite");
    let mut index = Index::open(&db).unwrap();
    assert_eq!(opened(&mut index, tmp.path()), [InstanceKind::Checkout; 3]);
    // As the scan stores a copy with a primary file it cannot read.
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute("UPDATE instances SET unreadable = 1", [])
        .unwrap();
    for spec in &index.list().unwrap()[0].specs {
        let newest = &spec.instances[spec.default_index];
        assert_eq!(newest.kind, InstanceKind::Worktree);
        let all: Vec<i64> = spec.instances.iter().map(|i| i.id).collect();
        assert_eq!(index.copy_to_open(spec.id, &all).unwrap(), Some(newest.id));
    }
}
