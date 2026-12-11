#![allow(clippy::unwrap_used)] // test-only crate

//! References in the index (T10: REF-02..REF-05, REF-08, REF-10, TD-27, TD-39).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, ReconcileReport};
use quire_core::preset::Preset;
use quire_core::reference_index::{RefUse, TargetKind, UsedKind};
use quire_core::refs::{self, FileRole};

fn config() -> Config {
    Config::parse(
        "[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n[projects.acme_lab]\npreset = \"sdd\"\n",
    )
    .unwrap()
}

fn reconcile(index: &mut Index, paths: &[PathBuf]) -> ReconcileReport {
    index
        .reconcile(paths, &config(), &mut GitResolver::new(), |_| {})
        .unwrap()
}

fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap() == b.canonicalize().unwrap()
}

/// The id of the instance whose folder is `dir`.
fn instance(index: &Index, dir: &Path) -> i64 {
    for p in index.list().unwrap() {
        for s in p.specs {
            for i in s.instances {
                if same(&i.path, dir) {
                    return i.id;
                }
            }
        }
    }
    panic!("no instance at {}", dir.display());
}

#[test]
fn identical_content_is_read_once_and_one_change_adds_only_its_references() {
    let fx = common::Fixtures::new();
    let mut index = Index::open_in_memory().unwrap();
    let paths = [fx.projects(), fx.path("lab")];
    let first = reconcile(&mut index, &paths);

    // Expected: one document per distinct (file role, content) in the instances seen, plus the
    // STATE.md files; three copies of acme-142 count once.
    let sdd = Preset::sdd();
    let grammar = sdd.references();
    let mut distinct: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut roots: BTreeSet<PathBuf> = BTreeSet::new();
    for p in index.list().unwrap() {
        for s in &p.specs {
            for i in &s.instances {
                roots.insert(i.repo_root.canonicalize().unwrap());
                // The files of the spec as the scan lists them: links out of the worktree and
                // broken links are never read (C4a), so their text adds no reference.
                for name in quire_core::scan::list_files(&i.repo_root, &i.path) {
                    let Ok(text) = fs::read_to_string(i.path.join(&name)) else {
                        continue;
                    };
                    let n = if name.ends_with(".md") {
                        refs::extract(&text, FileRole::of(&name), &grammar).len()
                    } else if name == "lessons.jsonl" {
                        refs::extract_lessons(&text, &grammar).len()
                    } else {
                        continue;
                    };
                    let role = format!("{:?}", FileRole::of(&name));
                    distinct.insert((role, text), n);
                }
            }
        }
    }
    let mut states: BTreeMap<String, usize> = BTreeMap::new();
    for root in &roots {
        if let Ok(text) = fs::read_to_string(root.join(".specs").join("STATE.md")) {
            let n = refs::extract(&text, FileRole::State, &grammar).len();
            states.insert(text, n);
        }
    }
    let expected: usize = distinct.values().sum::<usize>() + states.values().sum::<usize>();
    assert_eq!(first.references, expected);

    // Nothing changed: nothing added.
    assert_eq!(reconcile(&mut index, &paths).references, 0);

    // One file changes in one copy: only its references are added.
    let file = fx
        .projects()
        .join("acme_gateway")
        .join(".specs")
        .join("features")
        .join("acme-170-rate-limit")
        .join("design.md");
    let text = format!(
        "{}\nMais uma citação da AD-001 e da ACME-142.\n",
        fs::read_to_string(&file).unwrap()
    );
    fs::write(&file, &text).unwrap();
    let again = reconcile(&mut index, &paths);
    assert_eq!(
        again.references,
        refs::extract(&text, FileRole::Other, &grammar).len()
    );
}

#[test]
fn referenced_by_keeps_ids_in_their_spec_and_lists_citing_specs() {
    let fx = common::Fixtures::new();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &[fx.projects(), fx.path("lab")]);
    let features = fx.lab().join(".specs").join("features");

    for (spec, other) in [
        ("spec-10-clean", "spec-12-collide"),
        ("spec-12-collide", "spec-10-clean"),
    ] {
        let id = instance(&index, &features.join(spec));
        let uses = index
            .referenced_by(id, UsedKind::Requirement, "TOK-01")
            .unwrap();
        assert!(!uses.is_empty());
        assert!(
            uses.iter().all(|u| u.folder.as_deref() == Some(spec)),
            "{spec}: {uses:?}"
        );
        assert!(uses.iter().all(|u| u.folder.as_deref() != Some(other)));
        assert!(uses.iter().any(|u| u.definition && u.file == "spec.md"));
    }
    // spec-10: definition first, then tasks, then validation (REF-05 order).
    let id = instance(&index, &features.join("spec-10-clean"));
    let files: Vec<String> = index
        .referenced_by(id, UsedKind::Requirement, "TOK-01")
        .unwrap()
        .into_iter()
        .map(|u| u.file)
        .collect();
    let mut dedup = files.clone();
    dedup.dedup();
    assert_eq!(dedup, ["spec.md", "tasks.md", "validation.md"]);

    // ACME-142 is cited by spec-12-collide, in another project; its own spec does not count.
    let acme = fx
        .projects()
        .join("acme_gateway")
        .join(".specs")
        .join("features")
        .join("acme-142-service-tokens");
    let id = instance(&index, &acme);
    let citing: Vec<RefUse> = index
        .referenced_by(id, UsedKind::IssueKey, "ACME-142")
        .unwrap();
    assert!(
        citing
            .iter()
            .any(|u| u.folder.as_deref() == Some("spec-12-collide") && u.other_project),
        "{citing:?}"
    );
    assert!(
        citing
            .iter()
            .all(|u| u.folder.as_deref() != Some("acme-142-service-tokens"))
    );
    // Identical copies appear once.
    let unique: BTreeSet<(Option<i64>, String, u32)> = citing
        .iter()
        .map(|u| (u.spec_id, u.file.clone(), u.line))
        .collect();
    assert_eq!(unique.len(), citing.len());

    // Decisions: STATE.md definitions and the uses in the project's specs.
    let acme170 = fx
        .projects()
        .join("acme_gateway")
        .join(".specs")
        .join("features")
        .join("acme-170-rate-limit");
    let id = instance(&index, &acme170);
    let ad2 = index
        .referenced_by(id, UsedKind::Decision, "AD-002")
        .unwrap();
    assert!(
        ad2.iter()
            .any(|u| u.file == ".specs/STATE.md" && u.definition && u.line == 12),
        "{ad2:?}"
    );
    assert!(
        ad2.iter()
            .any(|u| u.folder.as_deref() == Some("acme-170-rate-limit") && u.file == "design.md")
    );
}

#[test]
fn references_of_a_file_resolve_or_say_why_not() {
    let fx = common::Fixtures::new();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, &[fx.projects(), fx.path("lab")]);
    let defects = fx
        .lab()
        .join(".specs")
        .join("features")
        .join("spec-11-defects");
    let id = instance(&index, &defects);
    let resolved = index.references_in(id, "spec.md").unwrap();
    let by_key = |k: &str| {
        resolved
            .iter()
            .find(|r| r.key == k)
            .unwrap_or_else(|| panic!("{k}: {resolved:?}"))
    };
    assert_eq!(
        by_key("AD-099").target.broken.as_deref(),
        Some("missing_definition")
    );
    let far = by_key("src/catalog.rs:999");
    assert_eq!(
        (far.target.broken.as_deref(), far.target.file_lines),
        (Some("line_out_of_range"), Some(8))
    );
    assert_eq!(
        by_key("falta.md").target.broken.as_deref(),
        Some("missing_file")
    );
    assert_eq!(
        by_key("design.md#nao-existe").target.broken.as_deref(),
        Some("missing_anchor")
    );
    // Prose tokens that are not requirements are plain text, never broken (TD-39).
    assert_eq!(by_key("TD-07").target.kind, TargetKind::Text);
    assert_eq!(by_key("DEF-99").target.kind, TargetKind::Text);
    let def = resolved
        .iter()
        .find(|r| r.key == "DEF-01" && r.definition)
        .unwrap();
    assert_eq!(def.target.kind, TargetKind::Requirement);
    assert_eq!(def.target.lines, [8, 11]);

    // A link to a file of the same spec opens its tab; a path to code stays a repository path.
    let clean = fx
        .lab()
        .join(".specs")
        .join("features")
        .join("spec-10-clean");
    let id = instance(&index, &clean);
    let resolved = index.references_in(id, "spec.md").unwrap();
    let link = resolved
        .iter()
        .find(|r| r.key == "design.md#arquitetura")
        .unwrap();
    assert_eq!(
        (
            link.target.spec_file.as_deref(),
            link.target.anchor.as_deref()
        ),
        (Some("design.md"), Some("arquitetura"))
    );
    let code = resolved
        .iter()
        .find(|r| r.key == "src/catalog.rs:2")
        .unwrap();
    assert_eq!(
        (
            code.target.path.as_deref(),
            code.target.spec_file.as_deref(),
            code.target.lines.as_slice()
        ),
        (Some("src/catalog.rs"), None, &[2][..])
    );
    let key = resolved.iter().find(|r| r.key == "SPEC-12").unwrap();
    assert_eq!(key.target.kind, TargetKind::Specs);
    assert_eq!(key.target.specs.len(), 1);
    assert!(!key.target.specs[0].other_project);

    // A decision without definition, in the gateway.
    let acme170 = fx
        .projects()
        .join("acme_gateway")
        .join(".specs")
        .join("features")
        .join("acme-170-rate-limit");
    let id = instance(&index, &acme170);
    let resolved = index.references_in(id, "design.md").unwrap();
    assert_eq!(
        resolved
            .iter()
            .find(|r| r.key == "AD-004")
            .unwrap()
            .target
            .broken
            .as_deref(),
        Some("missing_definition")
    );
    assert_eq!(
        resolved
            .iter()
            .find(|r| r.key == "AD-003")
            .unwrap()
            .target
            .lines,
        [19]
    );
}

/// REF-10 on ~300 synthetic specs (spike T5's shape). Ignored by default: run with
/// `cargo test --release -p quire-core --test references -- --ignored --nocapture`.
#[test]
#[ignore]
fn referenced_by_stays_within_budget_on_300_specs() {
    let tmp = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    let mut text_bytes = 0usize;
    for r in 0..10 {
        let repo = tmp.path().join(format!("repo{r}"));
        fs::create_dir_all(repo.join(".specs").join("features")).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let mut state = String::from("# Decisões\n\n");
        for a in 1..=20 {
            state.push_str(&format!("## AD-{a:03}: decisão\n\n"));
        }
        fs::write(repo.join(".specs").join("STATE.md"), state).unwrap();
        for s in 0..30 {
            let key = format!("pr{r}-{}", 100 + s);
            let dir = repo
                .join(".specs")
                .join("features")
                .join(format!("{key}-spec"));
            fs::create_dir_all(&dir).unwrap();
            let mut spec = format!("# {}\n\n", key.to_uppercase());
            for c in 1..=15 {
                spec.push_str(&format!(
                    "{c}. QUANDO a ENTÃO b, ver PR{}-{} e AD-{:03}. <!-- TOK-{c:02} -->\n",
                    (r + 1) % 10,
                    100 + (s + c) % 30,
                    1 + c % 20
                ));
            }
            let mut tasks = String::from("### Fase 1: Única\n\n");
            for t in 1..=12 {
                tasks.push_str(&format!("- [x] T{t}: tarefa\n"));
            }
            for t in 1..=12 {
                tasks.push_str(&format!("\n### T{t}: tarefa\n\n**Requirement**: TOK-{:02}, TOK-{:02}\n**Pronto quando**:\n\n- ok TD-{t:02}\n", 1 + t % 15, 1 + (t + 3) % 15));
            }
            let design = format!(
                "# Design\n\n{}",
                "Texto com AD-003, PR1-101, TD-12 e `src/a.rs:3`. [x](spec.md)\n".repeat(80)
            );
            for (name, text) in [
                ("spec.md", spec),
                ("tasks.md", tasks),
                ("design.md", design),
            ] {
                text_bytes += text.len();
                fs::write(dir.join(name), text).unwrap();
            }
        }
        paths.push(repo);
    }
    let db = tmp.path().join("index.sqlite");
    let mut index = Index::open(&db).unwrap();
    let t = Instant::now();
    let config: String = (0..10)
        .map(|r| format!("[projects.repo{r}]\npreset = \"sdd\"\n"))
        .collect();
    let config = Config::parse(&config).unwrap();
    let report = index
        .reconcile(&paths, &config, &mut GitResolver::new(), |_| {})
        .unwrap();
    let full = t.elapsed();
    let id = instance(
        &index,
        &paths[3]
            .join(".specs")
            .join("features")
            .join("pr3-115-spec"),
    );
    let mut times = Vec::new();
    for _ in 0..30 {
        for (kind, key) in [
            (UsedKind::Requirement, "TOK-03"),
            (UsedKind::Decision, "AD-003"),
            (UsedKind::IssueKey, "PR3-115"),
        ] {
            let t = Instant::now();
            let n = index.referenced_by(id, kind, key).unwrap().len();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            assert!(n > 0, "{kind:?} {key}");
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p95 = times[(times.len() as f64 * 0.95) as usize];
    println!(
        "300 specs, {:.1} MB of markdown: full index {:.0} ms, {} references; referenced_by p95 {p95:.2} ms",
        text_bytes as f64 / 1e6,
        full.as_secs_f64() * 1000.0,
        report.references
    );
    assert!(p95 <= 50.0, "p95 {p95} ms");
}

/// C4a (SCP-02, SCP-05): the line shown under "Referenciado em" is read from disk when asked.
/// A spec file or `STATE.md` pointed out of the worktree after indexing gives an empty line,
/// never the line of the outside file.
#[cfg(unix)]
#[test]
fn referenced_by_never_shows_a_line_of_a_file_pointed_out_of_the_worktree() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let (repo, away) = (tmp.path().join("acme_lab"), tmp.path().join("away"));
    let dir = repo.join(".specs").join("features").join("lab-1-links");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(&away).unwrap();
    git_init(&repo);
    let state = repo.join(".specs").join("STATE.md");
    fs::write(&state, "# Decisões\n\n## AD-001: dentro\n").unwrap();
    let spec = dir.join("spec.md");
    fs::write(
        &spec,
        "# LAB-1\n\n1. QUANDO a ENTÃO b, ver AD-001. <!-- TOK-01 -->\n",
    )
    .unwrap();
    let mut index = Index::open_in_memory().unwrap();
    reconcile(&mut index, std::slice::from_ref(&repo));
    let id = instance(&index, &dir);
    let texts = |index: &Index, kind: UsedKind, key: &str| -> Vec<(String, String)> {
        index
            .referenced_by(id, kind, key)
            .unwrap()
            .into_iter()
            .map(|u| (u.file, u.text))
            .collect()
    };
    let before = texts(&index, UsedKind::Requirement, "TOK-01");
    assert!(
        before
            .iter()
            .any(|(f, t)| f == "spec.md" && t.contains("QUANDO a")),
        "{before:?}"
    );
    let before = texts(&index, UsedKind::Decision, "AD-001");
    assert!(
        before
            .iter()
            .any(|(f, t)| f == ".specs/STATE.md" && t.contains("dentro")),
        "{before:?}"
    );

    // Same lines, now in files outside the worktree that the spec's files link to.
    fs::write(
        away.join("spec.md"),
        "# OUTSIDE-MARKER\n\n1. OUTSIDE-MARKER AD-001. <!-- TOK-01 -->\n",
    )
    .unwrap();
    fs::write(
        away.join("STATE.md"),
        "# OUTSIDE-MARKER\n\n## AD-001: OUTSIDE-MARKER\n",
    )
    .unwrap();
    for (link, target) in [
        (&spec, away.join("spec.md")),
        (&state, away.join("STATE.md")),
    ] {
        fs::remove_file(link).unwrap();
        symlink(target, link).unwrap();
    }
    for (kind, key) in [
        (UsedKind::Requirement, "TOK-01"),
        (UsedKind::Decision, "AD-001"),
    ] {
        let after = texts(&index, kind, key);
        assert!(!after.is_empty());
        assert!(
            after.iter().all(|(_, t)| !t.contains("OUTSIDE-MARKER")),
            "{after:?}"
        );
    }
}

#[cfg(unix)]
fn git_init(repo: &Path) {
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(repo)
            .status()
            .unwrap()
            .success()
    );
}
