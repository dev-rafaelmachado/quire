#![allow(clippy::unwrap_used)] // test-only crate

//! "Retomar de onde parei" (A2c) on a real index: a recent kept by identity is found again
//! after the index is rebuilt with other row ids (RES-03), a copy removed from disk offers only
//! the other copies of its spec (RES-04), and a root taken out of the scan paths hides its
//! recents (RES-05). Synthetic data only.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, ProjectSummary};
use quire_core::userstate::resume::{Whereabouts, locate, recent_for, visit};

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

fn spec(repo: &Path, folder: &str) {
    let dir = repo.join(".specs/features").join(folder);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("spec.md"), format!("# {folder}\n")).unwrap();
}

/// A repository with `folders` as specs, committed.
fn repo(path: &Path, folders: &[&str]) {
    fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q"]);
    for f in folders {
        spec(path, f);
    }
    git(path, &["add", "-A"]);
    git(path, &["commit", "-q", "-m", "specs"]);
}

fn reconcile(index: &mut Index, roots: &[PathBuf]) {
    index
        .reconcile(roots, &Config::default(), &mut GitResolver::new(), |_| {})
        .unwrap();
}

fn instance_id(list: &[ProjectSummary], path_suffix: &str) -> i64 {
    list.iter()
        .flat_map(|p| &p.specs)
        .flat_map(|s| &s.instances)
        .find(|i| i.path.ends_with(path_suffix))
        .unwrap()
        .id
}

#[test]
fn recents_survive_a_rebuilt_index_and_follow_the_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let billing_root = tmp.path().join("billing");
    let portal_root = tmp.path().join("portal");
    let billing = billing_root.join("acme_billing");
    repo(&billing, &["acme-101-invoice-retry", "acme-102-ledger"]);
    let wt = billing_root.join("acme_billing-wt");
    git(
        &billing,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feat/retry",
            wt.to_str().unwrap(),
        ],
    );
    repo(
        &portal_root.join("acme_portal"),
        &["acme-201-login", "acme-202-theme", "acme-203-search"],
    );
    let roots =
        |r: &[&PathBuf]| -> Vec<PathBuf> { r.iter().map(|p| p.canonicalize().unwrap()).collect() };

    // First index: only billing. The reader opens the worktree copy on its tasks tab.
    let mut index = Index::open(&tmp.path().join("a.sqlite")).unwrap();
    reconcile(&mut index, &roots(&[&billing_root]));
    let list = index.list().unwrap();
    let wt_suffix = "acme_billing-wt/.specs/features/acme-101-invoice-retry";
    let before = instance_id(&list, wt_suffix);
    let mut recents = Vec::new();
    assert!(visit(
        &mut recents,
        recent_for(&list, before, Some("tasks.md".into()), 1).unwrap()
    ));
    drop(index);

    // RES-03: the cache is rebuilt from scratch, portal first, so every row id moves.
    let mut index = Index::open(&tmp.path().join("b.sqlite")).unwrap();
    reconcile(&mut index, &roots(&[&portal_root]));
    reconcile(&mut index, &roots(&[&portal_root, &billing_root]));
    let list = index.list().unwrap();
    let after = instance_id(&list, wt_suffix);
    assert_ne!(after, before, "the rebuilt index has other row ids");
    let scope = roots(&[&portal_root, &billing_root]);
    match locate(&recents[0], &list, &scope) {
        Whereabouts::Available(f) => {
            assert_eq!(f.instance.id, after);
            assert_eq!(f.instance.branch.as_deref(), Some("feat/retry"));
            assert_eq!(f.spec.folder, "acme-101-invoice-retry");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(recents[0].file.as_deref(), Some("tasks.md"));

    // RES-04: the worktree is removed; only the other copy of the same spec is offered.
    git(
        &billing,
        &["worktree", "remove", "--force", wt.to_str().unwrap()],
    );
    reconcile(&mut index, &scope);
    let list = index.list().unwrap();
    match locate(&recents[0], &list, &scope) {
        Whereabouts::Gone {
            project,
            alternatives,
        } => {
            assert!(project.is_some());
            assert_eq!(alternatives.len(), 1);
            assert!(
                alternatives[0]
                    .instance
                    .path
                    .ends_with("acme_billing/.specs/features/acme-101-invoice-retry")
            );
        }
        other => panic!("{other:?}"),
    }

    // RES-05: the billing root leaves the scan paths; its recent is hidden, before and after
    // the rescan.
    let narrow = roots(&[&portal_root]);
    assert_eq!(locate(&recents[0], &list, &narrow), Whereabouts::Hidden);
    reconcile(&mut index, &narrow);
    let list = index.list().unwrap();
    assert_eq!(locate(&recents[0], &list, &narrow), Whereabouts::Hidden);
}
