#![allow(clippy::unwrap_used)] // test-only crate

//! The v0.3 lab fixtures (T22): real commits behind the task hashes, and an expected lint list
//! that points to lines that exist.

mod common;

use std::process::Command;

use common::Fixtures;

fn git(repo: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?} failed");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn task_hashes_and_gate_heads_are_real_commits() {
    let f = Fixtures::new();
    let lab = f.lab();
    let clean = lab.join(".specs").join("features").join("spec-10-clean");
    let tasks = std::fs::read_to_string(clean.join("tasks.md")).unwrap();
    let doc = quire_core::parse::tasks(&tasks, None);
    let task_list: Vec<_> = doc.phases.iter().flat_map(|p| &p.tasks).collect();
    assert_eq!(task_list.len(), 2);
    let gates = std::fs::read_to_string(clean.join("gates.jsonl")).unwrap();
    for (task, tag) in task_list.iter().zip(["(T1)", "(T2)"]) {
        assert_eq!(task.commits.len(), 1, "{task:?}");
        let full = git(
            &lab,
            &[
                "rev-parse",
                "--verify",
                &format!("{}^{{commit}}", task.commits[0]),
            ],
        );
        assert!(git(&lab, &["log", "-1", "--format=%s", &full]).ends_with(tag));
        // The commit touched the spec folder, and a gate records it as its head.
        let files = git(
            &lab,
            &["diff-tree", "--no-commit-id", "-r", "--name-only", &full],
        );
        assert!(files.contains(".specs/features/spec-10-clean/"), "{files}");
        assert!(gates.contains(&format!("\"head\":\"{full}\"")), "{gates}");
    }
}

#[test]
fn the_expected_lint_list_points_to_existing_lines() {
    let f = Fixtures::new();
    let features = f.lab().join(".specs").join("features");
    let expected = Fixtures::expected_lint();
    let problems = expected["problems"].as_array().unwrap();
    let rules: std::collections::BTreeSet<&str> = problems
        .iter()
        .map(|p| p["rule"].as_str().unwrap())
        .collect();
    // One planted defect (at least) for each of the ten rules of LNT-02.
    assert_eq!(rules.len(), 10, "{rules:?}");
    for p in problems {
        let file = features
            .join(p["spec"].as_str().unwrap())
            .join(p["file"].as_str().unwrap());
        let lines = std::fs::read_to_string(&file).unwrap().lines().count();
        let line = p["line"].as_u64().unwrap() as usize;
        assert!(line >= 1 && line <= lines, "{p}");
    }
    for spec in expected["clean"].as_array().unwrap() {
        assert!(
            features
                .join(spec.as_str().unwrap())
                .join("spec.md")
                .is_file()
        );
    }
}

#[test]
fn the_lab_stays_outside_the_projects_scan_path() {
    let f = Fixtures::new();
    let lab = f.lab();
    assert!(!lab.starts_with(f.projects()));
    // The generator leaves the lab clean: every change is committed.
    assert_eq!(git(&lab, &["status", "--porcelain"]), "");
}

#[test]
fn the_expected_decision_references_match_the_gateway_state_file() {
    let f = Fixtures::new();
    let gateway = f.path("projects/acme_gateway");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/templates/acme_gateway/expected-refs.json");
    let expected: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let line_of = |file: &str, n: u64| -> String {
        let text = std::fs::read_to_string(gateway.join(file)).unwrap();
        text.lines().nth(n as usize - 1).unwrap().to_owned()
    };
    let state = expected["state"].as_str().unwrap();
    let forms = ["heading", "list-item", "table-row"];
    let mut seen_forms = std::collections::BTreeSet::new();
    for d in expected["definitions"].as_array().unwrap() {
        let key = d["key"].as_str().unwrap();
        let line = line_of(state, d["line"].as_u64().unwrap());
        assert!(line.contains(key), "{d} -> {line}");
        let form = d["form"].as_str().unwrap();
        assert!(forms.contains(&form));
        seen_forms.insert(form);
    }
    // The three forms of Q8 are all exercised.
    assert_eq!(seen_forms.len(), 3);
    for u in expected["uses"].as_array().unwrap() {
        let line = line_of(u["file"].as_str().unwrap(), u["line"].as_u64().unwrap());
        assert!(line.contains(u["key"].as_str().unwrap()), "{u} -> {line}");
    }
    for i in expected["ignored"].as_array().unwrap() {
        let line = line_of(i["file"].as_str().unwrap(), i["line"].as_u64().unwrap());
        assert!(line.contains(i["key"].as_str().unwrap()), "{i}");
    }
    assert!(
        !f.path("projects/acme_billing")
            .join(".specs")
            .join("STATE.md")
            .exists()
    );
}
