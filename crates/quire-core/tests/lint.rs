#![allow(clippy::unwrap_used)] // test-only crate

//! Structure lint (T13: LNT-01..LNT-03, LNT-06, PRG-02).

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::Fixtures;
use quire_core::Config;
use quire_core::lint::{self, Levels, Problem, Rule, Severity, SpecInput};
use quire_core::preset::Preset;

fn lint_dir(dir: &Path, root: &Path, preset: &Preset) -> Vec<Problem> {
    lint::lint(&SpecInput::read(dir, root), preset, &Levels::default())
}

/// Hash of every file under `root`, to prove nothing was written.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, u128> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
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

#[test]
fn the_lab_gives_exactly_the_planted_problems_and_writes_nothing() {
    let f = Fixtures::new();
    let lab = f.lab();
    let before = snapshot(&lab);
    let expected = Fixtures::expected_lint();
    let sdd = Preset::sdd();
    let features = lab.join(".specs").join("features");
    for spec in expected["clean"].as_array().unwrap() {
        let problems = lint_dir(&features.join(spec.as_str().unwrap()), &lab, &sdd);
        assert!(problems.is_empty(), "{spec}: {problems:#?}");
    }
    let got: Vec<(String, String, String, usize)> =
        lint_dir(&features.join("spec-11-defects"), &lab, &sdd)
            .into_iter()
            .map(|p| {
                (
                    p.rule.name().to_owned(),
                    p.severity.as_str().to_owned(),
                    p.file,
                    p.line,
                )
            })
            .collect();
    let mut want: Vec<(String, String, String, usize)> = expected["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["rule"].as_str().unwrap().to_owned(),
                p["severity"].as_str().unwrap().to_owned(),
                p["file"].as_str().unwrap().to_owned(),
                p["line"].as_u64().unwrap() as usize,
            )
        })
        .collect();
    let mut got_sorted = got.clone();
    got_sorted.sort();
    want.sort();
    assert_eq!(got_sorted, want);
    // LNT-01: nothing under the repository changed.
    assert_eq!(snapshot(&lab), before);
}

fn spec(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".specs").join("features").join("x-1-a");
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        fs::write(dir.join(name), text).unwrap();
    }
    (tmp, dir)
}

fn rules(problems: &[Problem]) -> Vec<&'static str> {
    problems.iter().map(|p| p.rule.name()).collect()
}

const SPEC: &str =
    "# X-1\n\n1. QUANDO a ENTÃO b. <!-- ABC-01 -->\n2. QUANDO c ENTÃO d. <!-- ABC-02 -->\n";

#[test]
fn rules_need_the_structure_they_check() {
    let sdd = Preset::sdd();
    // spec.md alone: no tasks.md, no validation.md: nothing about tasks or evidence.
    let (tmp, dir) = spec(&[("spec.md", SPEC)]);
    assert!(lint_dir(&dir, tmp.path(), &sdd).is_empty());

    // tasks.md without phases is plain markdown: no task rule.
    let (tmp, dir) = spec(&[
        ("spec.md", SPEC),
        ("tasks.md", "# Tarefas\n\nFazer coisas.\n"),
    ]);
    assert!(lint_dir(&dir, tmp.path(), &sdd).is_empty());

    // Phases but no task cites any requirement: tasks are flagged, criteria are not (LNT-06).
    let tasks = "### Fase 1: A\n\n- [ ] T1: um\n\n### T1: um\n\n**Depende de**: nenhuma\n**Pronto quando**:\n\n- feito\n";
    let (tmp, dir) = spec(&[("spec.md", SPEC), ("tasks.md", tasks)]);
    assert_eq!(
        rules(&lint_dir(&dir, tmp.path(), &sdd)),
        ["task-without-requirement"]
    );

    // A validation.md that covers one of two criteria.
    let validation = "| ID | R | E | S |\n|---|---|---|---|\n| ABC-01 | ok | x | PASS |\n";
    let (tmp, dir) = spec(&[("spec.md", SPEC), ("validation.md", validation)]);
    let p = lint_dir(&dir, tmp.path(), &sdd);
    assert_eq!(rules(&p), ["criterion-without-evidence"]);
    assert_eq!((p[0].severity, p[0].line), (Severity::Info, 4));
}

#[test]
fn generic_checks_only_links_and_paths() {
    let generic = Preset::generic();
    let text = "<!-- ABC-01 --> <!-- ABC-01 --> AD-009 [x](falta.md) `src/a.rs:3`\n";
    let (tmp, dir) = spec(&[
        ("spec.md", text),
        ("tasks.md", "### Fase 1: A\n\n- [ ] T1: um\n\n### T1: um\n"),
    ]);
    let p = lint_dir(&dir, tmp.path(), &generic);
    let mut names = rules(&p);
    names.sort();
    assert_eq!(names, ["broken-reference", "dead-link"]);
}

#[test]
fn prose_tokens_never_become_problems() {
    let sdd = Preset::sdd();
    let text = format!("{SPEC}\nCita TD-12, PRG-02, BILL-31 e ABC-99 em texto.\n");
    let (tmp, dir) = spec(&[("spec.md", text.as_str())]);
    assert!(lint_dir(&dir, tmp.path(), &sdd).is_empty());
}

#[test]
fn levels_come_from_preset_project_and_spec_with_warnings() {
    let config = Config::parse(
        r#"
[presets.team]
extends = "sdd"
[presets.team.lint]
criterion-without-evidence = "off"
dead-link = "loud"

[projects.acme_lab]
preset = "team"
[projects.acme_lab.lint]
broken-reference = "error"
unknwon-id = "off"
[projects.acme_lab.lint.specs."spec-11-defects"]
duplicate-id = "off"
"#,
    )
    .unwrap();
    let (levels, warnings) = Levels::resolve(&config, "acme_lab", "team", "spec-11-defects");
    assert_eq!(levels.of(Rule::CriterionWithoutEvidence), Severity::Off);
    assert_eq!(levels.of(Rule::BrokenReference), Severity::Error);
    assert_eq!(levels.of(Rule::DuplicateId), Severity::Off);
    // The unknown level keeps the default; the typo is reported, not fatal.
    assert_eq!(levels.of(Rule::DeadLink), Severity::Warning);
    let codes: Vec<(&str, &str)> = warnings
        .iter()
        .map(|w| (w.key.as_str(), w.code.as_str()))
        .collect();
    assert_eq!(
        codes,
        [
            ("dead-link", "unknown_level"),
            ("unknwon-id", "unknown_rule")
        ]
    );
    assert_eq!(Levels::warnings(&config).len(), 2);
    // Another spec of the project keeps duplicate-id.
    let (other, _) = Levels::resolve(&config, "acme_lab", "team", "spec-10-clean");
    assert_eq!(other.of(Rule::DuplicateId), Severity::Error);

    let f = Fixtures::new();
    let lab = f.lab();
    let dir = lab.join(".specs").join("features").join("spec-11-defects");
    let p = lint::lint(
        &SpecInput::read(&dir, &lab),
        config.preset("team").unwrap(),
        &levels,
    );
    assert!(
        p.iter()
            .all(|p| p.rule != Rule::DuplicateId && p.rule != Rule::CriterionWithoutEvidence)
    );
    assert!(
        p.iter()
            .filter(|p| p.rule == Rule::BrokenReference)
            .all(|p| p.severity == Severity::Error)
    );
}

#[test]
fn messages_have_an_english_text() {
    let f = Fixtures::new();
    let lab = f.lab();
    let dir = lab.join(".specs").join("features").join("spec-11-defects");
    let problems = lint_dir(&dir, &lab, &Preset::sdd());
    let far = problems
        .iter()
        .find(|p| p.params.get("key").map(String::as_str) == Some("src/catalog.rs:999"))
        .unwrap();
    assert_eq!(far.params.get("lines").map(String::as_str), Some("8"));
    for p in problems {
        let m = lint::message_en(&p);
        assert!(!m.is_empty() && !m.contains("{}"), "{m}");
    }
}

/// MSG-03: no reason reaches the message as an internal code; the code stays in the parameters.
#[test]
fn msg_03_messages_explain_the_reason_without_its_code() {
    use quire_core::refs::Broken;
    for b in [
        Broken::MissingDefinition,
        Broken::MissingFile,
        Broken::NotAFile,
        Broken::LineOutOfRange { lines: 8 },
        Broken::OutsideRepo,
        Broken::NoStateFile,
        Broken::MissingAnchor,
    ] {
        // Adding a variant without a text of its own stops here.
        match b {
            Broken::MissingDefinition
            | Broken::MissingFile
            | Broken::NotAFile
            | Broken::LineOutOfRange { .. }
            | Broken::OutsideRepo
            | Broken::NoStateFile
            | Broken::MissingAnchor => {}
        }
        for rule in [Rule::BrokenReference, Rule::DeadLink] {
            let p = quire_core::lint::Problem {
                rule,
                severity: Severity::Warning,
                file: "spec.md".into(),
                line: 1,
                params: [
                    ("key", "alvo"),
                    ("target", "alvo"),
                    ("reason", b.code()),
                    ("lines", "8"),
                ]
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .into(),
            };
            let m = lint::message_en(&p);
            assert!(!m.contains(b.code()) && !m.contains('_'), "{m}");
            assert!(!m.contains("could not follow"), "{} has no text", b.code());
        }
    }
}

/// The Quire's own specs, for the record (OSS-08 runs the CLI on them later). Ignored by
/// default: `cargo test -p quire-core --test lint -- --ignored --nocapture`.
#[test]
#[ignore]
fn lint_the_quire_specs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let features = root.join(".specs").join("features");
    for e in fs::read_dir(&features).unwrap().flatten() {
        let problems = lint_dir(&e.path(), &root, &Preset::sdd());
        let mut by_rule: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &problems {
            *by_rule.entry(p.rule.name()).or_default() += 1;
        }
        println!(
            "{}: {} problems {by_rule:?}",
            e.file_name().to_string_lossy(),
            problems.len()
        );
        for p in problems
            .iter()
            .filter(|p| p.severity != Severity::Info)
            .take(12)
        {
            println!(
                "  {}:{} {} {}",
                p.file,
                p.line,
                p.rule.name(),
                lint::message_en(p)
            );
        }
    }
}

#[test]
fn the_same_problem_twice_on_a_line_is_listed_once() {
    let (_tmp, dir) = spec(&[(
        "spec.md",
        "# X-1\n\nVer `src/nada.rs:1` e de novo `src/nada.rs:1`, e `src/outro.rs:2`.\n",
    )]);
    let root = dir.ancestors().nth(3).unwrap().to_path_buf();
    let got: Vec<String> = lint_dir(&dir, &root, &Preset::generic())
        .into_iter()
        .map(|p| p.params["key"].clone())
        .collect();
    assert_eq!(got, ["src/nada.rs:1", "src/outro.rs:2"]);
}

/// Keeps a file unreadable for this process until dropped.
#[cfg(unix)]
struct Denied(PathBuf);

#[cfg(unix)]
impl Drop for Denied {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o600));
    }
}

#[cfg(windows)]
struct Denied(#[allow(dead_code)] fs::File);

/// Makes `path` unreadable: mode 0000 on Unix, an exclusive handle on Windows. `None` when the
/// file stays readable anyway (e.g. running as root).
fn deny(path: &Path) -> Option<Denied> {
    #[cfg(unix)]
    let guard = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        Denied(path.to_path_buf())
    };
    #[cfg(windows)]
    let guard = {
        use std::os::windows::fs::OpenOptionsExt;
        Denied(
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap(),
        )
    };
    fs::read(path).is_err().then_some(guard)
}

#[test]
fn files_left_out_keep_their_reason() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".specs").join("features").join("spec-x");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("spec.md"), "# Spec\n\nSee [gone](missing.md).\n").unwrap();
    fs::write(dir.join("design.md"), [0xff, 0xfe, 0x00, 0x41]).unwrap();
    let big = fs::File::create(dir.join("notes.md")).unwrap();
    big.set_len(lint::MAX_BYTES + 1).unwrap();
    drop(big);

    // A missing STATE.md is optional; too large and binary are listed but not errors.
    let input = SpecInput::read(&dir, root);
    assert_eq!(input.files.keys().collect::<Vec<_>>(), ["spec.md"]);
    let mut reasons: Vec<(String, lint::SkipReason)> = input
        .skipped
        .iter()
        .map(|s| {
            let name = s.path.file_name().unwrap().to_string_lossy().into_owned();
            (name, s.reason.clone())
        })
        .collect();
    reasons.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        reasons,
        [
            ("design.md".to_owned(), lint::SkipReason::NotText),
            ("notes.md".to_owned(), lint::SkipReason::TooLarge),
        ]
    );
    assert!(!input.is_incomplete());

    // A file the system refuses is listed as unreadable and makes the input incomplete.
    let Some(_guard) = deny(&dir.join("spec.md")) else {
        eprintln!("skipped: the file stays readable for this user");
        return;
    };
    let input = SpecInput::read(&dir, root);
    assert!(input.files.is_empty());
    assert!(input.is_incomplete());
    assert!(input.skipped.iter().any(
        |s| s.path.ends_with("spec.md") && matches!(s.reason, lint::SkipReason::Unreadable(_))
    ));
}

/// LED-03: each analysed file carries the version that was read, the one the editor compares with
/// the text it has open. The version is of the raw bytes: a BOM and CRLF count.
#[test]
fn each_file_read_keeps_the_fingerprint_of_its_bytes() {
    use quire_core::fingerprint::Fingerprint;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".specs").join("features").join("spec-x");
    fs::create_dir_all(&dir).unwrap();
    let crlf = b"\xef\xbb\xbf# Spec\r\n\r\nText.\r\n";
    let lf = b"# Tasks\n";
    fs::write(dir.join("spec.md"), crlf).unwrap();
    fs::write(dir.join("tasks.md"), lf).unwrap();
    fs::write(dir.join("design.md"), [0xff, 0xfe, 0x00, 0x41]).unwrap();
    let before = snapshot(root);
    let input = SpecInput::read(&dir, root);
    assert_eq!(
        input.versions,
        BTreeMap::from([
            ("spec.md".to_owned(), Fingerprint::of_bytes(crlf)),
            ("tasks.md".to_owned(), Fingerprint::of_bytes(lf)),
        ]),
        "a file left out of the lint has no version"
    );
    assert_eq!(snapshot(root), before);
}
