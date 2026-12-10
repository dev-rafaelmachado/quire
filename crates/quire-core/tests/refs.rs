#![allow(clippy::unwrap_used)] // test-only crate

//! References on the generated fixtures (T9: REF-01..REF-03, REF-11, TD-39).

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::Fixtures;
use quire_core::preset::Preset;
use quire_core::refs::{
    self, Broken, FileRole, Occurrence, RefKind, Role, TokenClass, classify_token, definitions,
};

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn extract_file(root: &Path, rel: &str, preset: &Preset) -> Vec<Occurrence> {
    let name = rel.rsplit('/').next().unwrap();
    refs::extract(
        &read(&root.join(rel)),
        FileRole::of(name),
        &preset.references(),
    )
}

#[test]
fn decision_references_match_the_expected_list() {
    let f = Fixtures::new();
    let gw = f.path("projects/acme_gateway");
    let exban = Preset::exban();
    let expected: serde_json::Value = serde_json::from_str(&read(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/templates/acme_gateway/expected-refs.json"),
    ))
    .unwrap();
    let state_rel = expected["state"].as_str().unwrap();
    let state = extract_file(&gw, state_rel, &exban);
    let defs: Vec<(String, usize)> = state
        .iter()
        .filter(|o| o.kind == RefKind::Decision && o.role == Role::Definition)
        .map(|o| (o.key.clone(), o.line))
        .collect();
    let want: Vec<(String, usize)> = expected["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["key"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    assert_eq!(defs, want);

    // Uses: every decision occurrence that is not a definition, in STATE.md and in the specs.
    let mut uses: BTreeSet<(String, String, usize)> = BTreeSet::new();
    let files: BTreeSet<&str> = expected["uses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["file"].as_str().unwrap())
        .collect();
    for file in &files {
        for o in extract_file(&gw, file, &exban) {
            if o.kind == RefKind::Decision && o.role == Role::Use {
                uses.insert((o.key, (*file).to_owned(), o.line));
            }
        }
    }
    let want: BTreeSet<(String, String, usize)> = expected["uses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            (
                u["key"].as_str().unwrap().to_owned(),
                u["file"].as_str().unwrap().to_owned(),
                u["line"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    assert_eq!(uses, want);

    // AD-009 only exists in a code block; AD-004 is used but never defined.
    let by_key = definitions(&state, RefKind::Decision);
    assert_eq!(
        refs::resolve_decision(Some(&by_key), "AD-009"),
        Err(Broken::MissingDefinition)
    );
    assert_eq!(
        refs::resolve_decision(Some(&by_key), "AD-004"),
        Err(Broken::MissingDefinition)
    );
    assert_eq!(
        refs::resolve_decision(Some(&by_key), "AD-001"),
        Ok(&[6, 26][..])
    );
    // acme_billing has no STATE.md.
    assert!(
        !f.path("projects/acme_billing")
            .join(".specs")
            .join("STATE.md")
            .exists()
    );
    assert_eq!(
        refs::resolve_decision(None, "AD-001"),
        Err(Broken::NoStateFile)
    );
}

#[test]
fn the_same_id_resolves_in_its_own_spec() {
    let f = Fixtures::new();
    let lab = f.lab();
    let exban = Preset::exban();
    for spec in ["spec-10-clean", "spec-12-collide"] {
        let rel = format!(".specs/features/{spec}/spec.md");
        let occ = extract_file(&lab, &rel, &exban);
        let defs = definitions(&occ, RefKind::Requirement);
        let lines = refs::resolve_requirement(&defs, "TOK-01").unwrap();
        // Each spec has its own TOK-01, on its own line; none sees the other's.
        assert_eq!(lines.len(), 1, "{spec}");
        let text = read(&lab.join(&rel));
        assert!(
            text.lines()
                .nth(lines[0] - 1)
                .unwrap()
                .contains("<!-- TOK-01 -->")
        );
    }
}

#[test]
fn prose_tokens_are_requirements_keys_or_text() {
    let f = Fixtures::new();
    let lab = f.lab();
    let exban = Preset::exban();
    let rel = ".specs/features/spec-10-clean/spec.md";
    let occ = extract_file(&lab, rel, &exban);
    let defs = definitions(&occ, RefKind::Requirement);
    // Issue keys of the lab and of the projects workspace.
    let keys = [
        "SPEC-10", "SPEC-11", "SPEC-12", "ACME-142", "ACME-170", "ACME-200", "BILL-31", "BILL-40",
    ];
    let classes: BTreeSet<(String, TokenClass)> = occ
        .iter()
        .filter(|o| o.kind == RefKind::Token)
        .map(|o| {
            (
                o.key.clone(),
                classify_token(&o.key, |k| defs.contains_key(k), |k| keys.contains(&k)),
            )
        })
        .collect();
    assert!(
        classes.contains(&("SPEC-12".to_owned(), TokenClass::IssueKey)),
        "{classes:?}"
    );
    assert!(classes.contains(&("BILL-31".to_owned(), TokenClass::IssueKey)));
    assert!(classes.contains(&("TD-12".to_owned(), TokenClass::Text)));
    assert!(classes.contains(&("PRG-02".to_owned(), TokenClass::Text)));
    // No structured use is ever made from prose.
    assert!(
        occ.iter()
            .all(|o| !(o.kind == RefKind::Requirement && o.role == Role::Use))
    );
}

#[test]
fn an_issue_key_in_two_projects_has_two_destinations() {
    let f = Fixtures::new();
    let exban = Preset::exban();
    let re = exban.issue_key_pattern.as_ref().unwrap();
    let mut owners = Vec::new();
    for project in ["acme_gateway", "acme_billing"] {
        let features = f
            .path(&format!("projects/{project}"))
            .join(".specs")
            .join("features");
        for e in std::fs::read_dir(features).unwrap().flatten() {
            let folder = e.file_name().to_string_lossy().into_owned();
            if re
                .captures(&folder)
                .is_some_and(|c| c[1].eq_ignore_ascii_case("acme-200"))
            {
                owners.push(project);
            }
        }
    }
    let ordered = refs::same_project_first(owners, |p| *p == "acme_billing");
    assert_eq!(ordered, ["acme_billing", "acme_gateway"]);
}

#[test]
fn paths_of_the_lab_resolve_or_say_why_not() {
    let f = Fixtures::new();
    let lab = f.lab();
    let exban = Preset::exban();
    let occ = extract_file(&lab, ".specs/features/spec-11-defects/spec.md", &exban);
    let paths: Vec<&Occurrence> = occ.iter().filter(|o| o.kind == RefKind::FileLine).collect();
    assert_eq!(paths.len(), 1);
    assert_eq!(
        refs::resolve_file_line(&lab, &paths[0].key),
        Err(Broken::LineOutOfRange { lines: 8 })
    );
    assert!(refs::resolve_file_line(&lab, "src/catalog.rs:2").is_ok());
    let from = lab
        .join(".specs")
        .join("features")
        .join("spec-11-defects")
        .join("spec.md");
    let links: Vec<String> = occ
        .iter()
        .filter(|o| o.kind == RefKind::Link)
        .map(|o| o.key.clone())
        .collect();
    assert_eq!(links, ["falta.md", "design.md#nao-existe"]);
    assert_eq!(
        refs::resolve_link(&lab, &from, "falta.md"),
        Err(Broken::MissingFile)
    );
    assert_eq!(
        refs::resolve_link(&lab, &from, "design.md#nao-existe"),
        Err(Broken::MissingAnchor)
    );
    assert!(refs::resolve_link(&lab, &from, "design.md#arquitetura").is_ok());
}

#[test]
fn an_invalid_decision_pattern_is_a_config_error() {
    let err = quire_core::Config::parse(
        "[presets.team]\nextends = \"exban\"\ndecision_pattern = \"AD-(\"\n",
    )
    .unwrap_err();
    assert!(err.to_string().contains("decision_pattern"), "{err}");
    let ok = quire_core::Config::parse("[presets.team]\nextends = \"exban\"\ndecision_pattern = \"DEC-\\\\d{2}\"\nfile_line = false\n").unwrap();
    let p = ok.preset("team").unwrap();
    assert!(p.decision_pattern.as_ref().unwrap().is_match("DEC-07"));
    assert!(!p.file_line);
}
