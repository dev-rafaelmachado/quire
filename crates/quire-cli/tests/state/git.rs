//! What the commands read of `.git`: only text, only under the paths given, and without running
//! `git`. That the paths refused are not even asked for is proven by the hook in the tests of
//! `quire_core::git::files`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::mcp::Session;
use crate::status::unknown;
use crate::*;

/// `acme_odd` with one spec and no `.git`, in a workspace with a `config.toml` for that name and
/// another for the name of the repository out of the paths.
fn odd(lab: &Lab) -> PathBuf {
    let at = lab.root.join("acme_odd");
    write(
        &at.join(".specs/features/odd-1-one/spec.md"),
        "# ODD-1 — One\n\n**Status:** Rascunho\n",
    );
    at
}

/// A repository out of the paths, with a linked worktree `x`. Its remote, its branches and its
/// folder all have the name [`OUTSIDE`].
fn outside_repo(lab: &Lab) -> PathBuf {
    let git = lab.outside().join(OUTSIDE).join(".git");
    write(&git.join("HEAD"), &format!("ref: refs/heads/{OUTSIDE}\n"));
    write(
        &git.join("config"),
        &format!("[remote \"origin\"]\n\turl = https://git.example.com/acme/{OUTSIDE}.git\n"),
    );
    fs::create_dir_all(git.join("objects")).unwrap();
    fs::create_dir_all(git.join("refs")).unwrap();
    let x = git.join("worktrees").join("x");
    write(&x.join("HEAD"), &format!("ref: refs/heads/{OUTSIDE}\n"));
    write(&x.join("commondir"), "../..\n");
    write(
        &x.join("gitdir"),
        &format!("{}\n", text(&lab.root.join("acme_odd").join(".git"))),
    );
    git
}

/// A path as git writes it in its files.
fn text(p: &Path) -> String {
    let p = p.to_string_lossy().replace('\\', "/");
    p.strip_prefix("//?/").unwrap_or(&p).to_owned()
}

/// A `.git` as `git init` leaves it, on the branch `main`, with `config`.
fn plain_git(git: &Path, config: &str) {
    write(&git.join("HEAD"), "ref: refs/heads/main\n");
    write(&git.join("config"), config);
    fs::create_dir_all(git.join("objects")).unwrap();
    fs::create_dir_all(git.join("refs")).unwrap();
}

/// The copy of `acme_odd`, after the three commands gave its project the name `name` and nothing
/// of the repository outside.
fn copy_named(lab: &Lab, name: &str) -> Value {
    let status = lab.json(&lab.root, &["acme_odd"]);
    let spec = &status["specs"][0];
    assert_eq!(spec["folder"], "odd-1-one", "{status:#}");
    assert_eq!(spec["title"], "ODD-1 — One");
    assert_eq!(spec["project"], name);

    // The name `config.toml` is read by is the same one.
    let config = lab.root.join("config.toml");
    for (project, why) in [(name, "config.toml"), ("other", "detected")] {
        write(
            &config,
            &format!("[projects.\"{project}\"]\npreset = \"generic\"\n"),
        );
        let o = lab.run(
            &lab.root,
            &[
                "lint",
                "--config",
                "config.toml",
                "--format",
                "json",
                "acme_odd",
            ],
        );
        assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
        assert_private(&o);
        let said = stderr(&o);
        assert_eq!(
            said.contains("(config.toml)"),
            why == "config.toml",
            "{said}"
        );
    }
    fs::remove_file(&config).unwrap();

    let mut s = Session::start(lab, &["acme_odd"]);
    assert_eq!(s.ok("quire_status", &json!({})), status);
    assert_eq!(s.ok("quire_lint", &json!({}))["specs"], 1);
    s.close();
    spec["copies"][0].clone()
}

/// The unknowns that depend on git.
fn of_git(copy: &Value) -> BTreeSet<String> {
    let about = ["branch", "kind", "diverged"];
    unknown(copy)
        .into_iter()
        .filter(|u| about.iter().any(|a| u.starts_with(&format!("{a}:"))))
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// The repository of `acme_odd` was not followed: the name of the folder, and no more.
fn assert_not_followed(lab: &Lab) {
    let copy = copy_named(lab, "acme_odd");
    assert_eq!(copy["branch"], Value::Null);
    assert_eq!(copy["kind"], Value::Null);
    let expected = [
        "branch: git-not-followed",
        "diverged: git-not-followed",
        "kind: git-not-followed",
    ];
    assert_eq!(of_git(&copy), set(&expected));
}

#[test]
fn a_git_file_that_leads_out_of_the_paths_is_not_followed() {
    let lab = Lab::empty();
    let dot = odd(&lab).join(".git");
    let git = outside_repo(&lab);
    let x = git.join("worktrees").join("x");
    let up = format!("../../outside/{OUTSIDE}/.git/worktrees/x");
    // A worktree whose files agree, the same by a relative path, and a submodule.
    for target in [text(&x), up, text(&git)] {
        write(&dot, &format!("gitdir: {target}\n"));
        assert_not_followed(&lab);
    }
}

#[test]
fn a_target_on_another_machine_is_not_followed() {
    let lab = Lab::empty();
    let dot = odd(&lab).join(".git");
    for target in [
        "//server.invalid/share/.git/worktrees/x",
        r"\\server.invalid\share\.git\worktrees\x",
        r"\\?\UNC\server.invalid\share\.git\worktrees\x",
        r"\\.\pipe\quire",
    ] {
        write(&dot, &format!("gitdir: {target}\n"));
        assert_not_followed(&lab);
    }
}

#[test]
fn a_linked_git_folder_is_not_followed() {
    let lab = Lab::empty();
    let dot = odd(&lab).join(".git");
    folder_link(&outside_repo(&lab), &dot);
    assert_not_followed(&lab);
}

#[test]
fn a_common_folder_out_of_the_paths_is_not_followed() {
    let lab = Lab::empty();
    let root = odd(&lab);
    let git = outside_repo(&lab);
    // In the `.git` folder itself.
    plain_git(&root.join(".git"), "");
    write(&root.join(".git/commondir"), &text(&git));
    assert_not_followed(&lab);
    fs::remove_dir_all(root.join(".git")).unwrap();
    // In that of a worktree whose other files are all inside.
    let x = root.join("main.git/worktrees/x");
    write(&root.join(".git"), "gitdir: main.git/worktrees/x\n");
    write(&x.join("HEAD"), "ref: refs/heads/main\n");
    write(&x.join("gitdir"), &text(&root.join(".git")));
    write(&x.join("commondir"), &text(&git));
    assert_not_followed(&lab);
}

#[cfg(unix)]
#[test]
fn a_linked_config_is_not_read() {
    let lab = Lab::empty();
    let git = odd(&lab).join(".git");
    plain_git(&git, "");
    fs::remove_file(git.join("config")).unwrap();
    std::os::unix::fs::symlink(outside_repo(&lab).join("config"), git.join("config")).unwrap();
    let copy = copy_named(&lab, "acme_odd");
    assert_eq!(copy["branch"], "main");
    assert_eq!(of_git(&copy), set(&[]));
}

#[test]
fn a_worktree_or_a_working_folder_elsewhere_is_only_counted() {
    let lab = Lab::empty();
    let root = odd(&lab);
    let out = lab.outside().join(OUTSIDE);
    fs::create_dir_all(&out).unwrap();
    plain_git(
        &root.join(".git"),
        &format!(
            "[core]\n\tworktree = {}\n[remote \"origin\"]\n\turl = https://u:{MARKER}@git.example.com/acme/acme_name.git\n",
            text(&out)
        ),
    );
    let copy = copy_named(&lab, "acme_name");
    assert_eq!(
        (&copy["branch"], &copy["kind"]),
        (&json!("main"), &json!("checkout"))
    );
    assert_eq!(of_git(&copy), set(&[]));
    let x = root.join(".git/worktrees/x");
    write(&x.join("HEAD"), &format!("ref: refs/heads/{OUTSIDE}\n"));
    write(&x.join("commondir"), "../..\n");
    for target in [
        text(&out.join(".git")),
        "//server.invalid/share/.git".to_owned(),
    ] {
        write(&x.join("gitdir"), &format!("{target}\n"));
        let copy = copy_named(&lab, "acme_name");
        assert_eq!(copy["branch"], "main");
        assert_eq!(of_git(&copy), set(&["diverged: worktrees-outside-paths"]));
    }
}

#[test]
fn a_head_that_names_no_branch_is_said() {
    let lab = Lab::empty();
    let git = odd(&lab).join(".git");
    plain_git(&git, "");
    for (head, cause) in [
        // What a repository with `reftable` has.
        (
            "ref: refs/heads/.invalid\n".to_owned(),
            "branch: head-unreadable",
        ),
        ("../../outside\n".to_owned(), "branch: head-unreadable"),
        (
            "0123456789abcdef0123456789abcdef01234567\n".to_owned(),
            "branch: detached-head",
        ),
    ] {
        write(&git.join("HEAD"), &head);
        let copy = copy_named(&lab, "acme_odd");
        assert_eq!(
            (&copy["branch"], &copy["kind"]),
            (&Value::Null, &json!("checkout"))
        );
        assert_eq!(of_git(&copy), set(&[cause]));
    }
}

#[test]
fn the_answers_need_no_git_program() {
    // A checkout and a worktree that git itself made, read without a `git` to run; on Unix, one
    // that tells on who runs it.
    let lab = Lab::fixtures();
    let bin = lab.outside().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let ran = lab.outside().join("ran");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fake = bin.join("git");
        write(&fake, &format!("#!/bin/sh\necho x > '{}'\n", ran.display()));
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
    }
    for args in [
        &["status", "--format", "json", "."][..],
        &["lint", "--format", "json", "."],
    ] {
        let o = lab
            .command(&lab.root, args)
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert_private(&o);
        assert!(!ran.exists(), "{args:?} ran git");
        if args[0] == "status" {
            assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            let copies: Vec<&Value> = v["specs"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|s| s["copies"].as_array().unwrap())
                .collect();
            for kind in ["checkout", "worktree"] {
                let one = copies.iter().find(|c| c["kind"] == kind).unwrap();
                assert!(one["branch"].is_string(), "{one:#}");
            }
        }
    }
}
