//! `quire status`.

use std::collections::BTreeSet;
use std::fs;

use serde_json::{Value, json};

use crate::*;

/// The unknowns of a copy as `about: cause`.
pub fn unknown(copy: &Value) -> BTreeSet<String> {
    copy["unknown"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            format!(
                "{}: {}",
                u["about"].as_str().unwrap(),
                u["cause"].as_str().unwrap()
            )
        })
        .collect()
}

fn spec<'a>(report: &'a Value, folder: &str) -> &'a Value {
    report["specs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["folder"] == folder)
        .unwrap_or_else(|| panic!("no {folder} in {report:#}"))
}

fn default_copy(spec: &Value) -> &Value {
    spec["copies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["default"] == true)
        .unwrap()
}

#[test]
fn the_json_contract_of_one_spec() {
    // CLJ-02, CLJ-03, CLJ-07: the whole document, so a new or lost field is seen here.
    let lab = Lab::fixtures();
    let head = &lab.json(&lab.acme_lab(), &["--spec", "SPEC-10"])["specs"][0]["copies"][0]
        ["last_gate"]["head"]
        .clone();
    assert_eq!(head.as_str().unwrap().len(), 40);
    let dir = ".specs/features/spec-10-clean";
    let task = |id: &str, title: &str, req: &str| {
        json!({ "id": id, "title": title, "done": true, "phase": "1: Catálogo",
                "category": null, "requirements": [req] })
    };
    let detailed = json!({
        "schema": 1,
        "experimental": true,
        "specs": [{
            "key": "SPEC-10",
            "folder": "spec-10-clean",
            "title": "SPEC-10 — Catálogo de tokens",
            "project": "acme_lab",
            "preset": { "name": "sdd", "source": "detected" },
            "copies": [{
                "path": dir,
                "branch": "main",
                "kind": "checkout",
                "default": true,
                "status": "Concluído",
                "progress": { "done": 2, "total": 2 },
                "next_task": null,
                "last_gate": { "outcome": "passed", "ts": "2026-01-17T10:00:00Z",
                               "level": "fase", "head": head, "line": 2 },
                "lint": { "errors": 0, "warnings": 0, "info": 0, "complete": true },
                "queue": [],
                "unknown": [{ "about": "blocked", "cause": "no-blockers-field" }],
                "tasks": [task("T1", "Listar tokens", "TOK-01"),
                          task("T2", "Marcar expirados", "TOK-02")],
                "requirements": [{ "id": "TOK-01", "at": format!("{dir}/spec.md:15") },
                                 { "id": "TOK-02", "at": format!("{dir}/spec.md:16") }],
            }],
        }],
        "unread": [],
    });
    // The key in any case, the folder and the printed path name the same spec.
    for selector in [
        "SPEC-10",
        "spec-10",
        "spec-10-clean",
        dir,
        &format!("./{dir}/"),
    ] {
        assert_eq!(
            lab.json(&lab.acme_lab(), &["--spec", selector]),
            detailed,
            "{selector}"
        );
    }
    // Without `--spec`, every spec and neither tasks nor requirements.
    let all = lab.json(&lab.root, &["lab/acme_lab"]);
    assert_eq!(all["specs"].as_array().unwrap().len(), 3);
    let mut plain = detailed["specs"][0].clone();
    let copy = plain["copies"][0].as_object_mut().unwrap();
    copy.remove("tasks");
    copy.remove("requirements");
    assert_eq!(spec(&all, "spec-10-clean"), &plain);
}

#[test]
fn the_copies_and_the_reasons_are_those_of_the_app() {
    // CLJ-02, CLJ-04.
    let lab = Lab::fixtures();
    let report = lab.json(&lab.root, &[]);
    assert_eq!(report["specs"].as_array().unwrap().len(), 9);

    let limit = spec(&report, "acme-170-rate-limit");
    let copies: Vec<(&str, &str, &str, bool)> = limit["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["path"].as_str().unwrap(),
                c["branch"].as_str().unwrap(),
                c["kind"].as_str().unwrap(),
                c["default"].as_bool().unwrap(),
            )
        })
        .collect();
    let at = |repo: &str| format!("{repo}/.specs/features/acme-170-rate-limit");
    let (ext, wt, main) = (
        at("external/acme-170/acme_gateway"),
        at("projects/.worktrees/acme-142/acme_gateway"),
        at("projects/acme_gateway"),
    );
    // The worktree of the spec's own branch is the default one.
    assert_eq!(
        copies,
        [
            (&*ext, "feat/acme-170-rate-limit", "worktree", true),
            (&*wt, "feat/acme-142-service-tokens", "worktree", false),
            (&*main, "main", "checkout", false),
        ]
    );
    let first = default_copy(limit);
    assert_eq!(
        first["queue"],
        json!([{ "reason": "diverged", "with": [wt, main] }])
    );
    assert_eq!(first["progress"], json!({ "done": 2, "total": 3 }));
    assert_eq!(first["next_task"]["id"], "T3");

    // The last gate is the last line that counts (R2): an old failed level is a reason of the
    // queue, not the last gate.
    let bill = default_copy(spec(&report, "bill-31-invoice-export"));
    assert_eq!(bill["last_gate"]["outcome"], "passed");
    assert_eq!(
        bill["queue"][0],
        json!({ "reason": "gate-failed", "file": "gates.jsonl", "line": 3, "level": "fase" })
    );
    assert_eq!(
        bill["queue"][1],
        json!({ "reason": "done-without-gate", "file": "tasks.md", "line": 10, "task": "T2" })
    );

    // The lint of each copy is what `quire lint` counts for its folder.
    for s in report["specs"].as_array().unwrap() {
        for c in s["copies"].as_array().unwrap() {
            let path = c["path"].as_str().unwrap();
            let o = lab.run(&lab.root, &["lint", "--format", "json", path]);
            let lint: Value = serde_json::from_slice(&o.stdout).unwrap();
            for n in ["errors", "warnings", "info"] {
                assert_eq!(c["lint"][n], lint[n], "{path} {n}");
            }
        }
    }

    // "Changed since seen" needs the personal state: it is not in the report at all.
    strings(&report, &mut |s| {
        assert!(!["changed", "not-tracked"].contains(&s), "{s}");
    });
}

#[test]
fn what_is_not_known_is_said_and_never_looks_good() {
    // CLJ-05.
    let lab = Lab::fixtures();
    let report = lab.json(&lab.root, &["projects/acme_gateway"]);
    let draft = default_copy(spec(&report, "acme-200-shared-auth"));
    for field in ["progress", "next_task", "last_gate"] {
        assert_eq!(draft[field], Value::Null, "{field}");
    }
    let known = unknown(draft);
    for u in [
        "progress: no-tasks",
        "next-task: no-tasks",
        "last-gate: no-gates",
        "gate-failed: no-gates",
        "blocked: no-summary",
        // The other worktrees of the repository are out of the path: not read, and said so.
        "diverged: worktrees-outside-paths",
    ] {
        assert!(known.contains(u), "{u} not in {known:?}");
    }
    assert_eq!(report["specs"][0]["copies"].as_array().unwrap().len(), 1);
    // In the text too.
    let o = lab.run(&lab.root, &["status", "projects/acme_gateway"]);
    assert_eq!(o.status.code(), Some(0));
    assert_private(&o);
    let text = stdout(&o);
    for line in [
        "      tasks: unknown",
        "      last gate: unknown",
        "      unknown: gate-failed (no-gates)",
        "      unknown: diverged (worktrees-outside-paths)",
    ] {
        assert!(text.lines().any(|l| l == line), "{line:?} not in {text}");
    }

    // A folder without git, a run whose result is not known and a header without status.
    let odd = lab.root.join("odd/.specs/features/odd-1-loose");
    write(&odd.join("spec.md"), "# ODD-1 — Loose\n");
    write(
        &odd.join("gates.jsonl"),
        "{\"ts\":\"2026-01-01T00:00:00Z\",\"level\":\"full\"}\ncut",
    );
    let report = lab.json(&lab.root, &["odd", "--preset", "sdd"]);
    let copy = default_copy(&report["specs"][0]);
    assert_eq!(copy["branch"], Value::Null);
    assert_eq!(copy["kind"], Value::Null);
    assert_eq!(copy["status"], Value::Null);
    assert_eq!(copy["last_gate"]["outcome"], "unknown");
    let known = unknown(copy);
    for u in [
        "status: no-status-field",
        "branch: no-git",
        "kind: no-git",
        "last-gate: gate-outcome-unknown",
        "last-gate: gate-lines-skipped",
        "gate-failed: gate-lines-skipped",
        "diverged: no-git",
    ] {
        assert!(known.contains(u), "{u} not in {known:?}");
    }
}

#[test]
fn a_folder_that_leads_out_of_the_project_is_refused_like_in_lint() {
    // CLJ-06, ESC-03, with a folder link (a junction on Windows): its specs never show up, the
    // folder is named with the reason, and nothing says where it leads.
    let lab = Lab::empty();
    leaking(&lab);
    let refused = json!([{ "path": ".specs/features/leak-9-out", "reason": "outside-worktree" }]);
    let said = "leak-9-out: the folder leads out of the worktree and was not read";

    let report = lab.json_with(3, &lab.root, &["acme_links"]);
    assert_eq!(report["specs"].as_array().unwrap().len(), 1, "{report:#}");
    assert_eq!(report["unread"], refused);

    // The reason, the words and the code of `quire lint`, whose paths follow the directory.
    let here = lab.root.join("acme_links");
    let lint = lab.run(&here, &["lint", "--format", "json"]);
    let status = lab.run(&here, &["status", "--format", "json"]);
    assert_eq!(
        (lint.status.code(), status.status.code()),
        (Some(3), Some(3))
    );
    let value: Value = serde_json::from_slice(&lint.stdout).unwrap();
    assert_eq!(value["skipped"], refused);
    let line = |o: &Output| {
        let all = stderr(o);
        all.lines().find(|l| l.contains(said)).map(str::to_owned)
    };
    assert!(line(&status).is_some(), "{}", stderr(&status));
    assert_eq!(line(&status), line(&lint));

    // Text too, and asked by its own path, by its key or next to a spec that can be read.
    let text = lab.run(&lab.root, &["status", "acme_links"]);
    assert_eq!(text.status.code(), Some(3));
    assert!(stdout(&text).contains("LNK-1"), "{}", stdout(&text));
    assert_private(&text);
    let by_path = "acme_links/.specs/features/leak-9-out";
    let report = lab.json_with(3, &lab.root, &[by_path]);
    assert_eq!(report["specs"], json!([]));
    assert_eq!(report["unread"], refused);
    let o = lab.run(&lab.root, &["status", "acme_links", "--spec", "leak-9-out"]);
    assert_eq!((o.status.code(), stdout(&o).as_str()), (Some(3), ""));
    assert!(stderr(&o).contains(said), "{}", stderr(&o));
    assert_private(&o);
    let one = lab.json_with(3, &lab.root, &["acme_links", "--spec", "lnk-1-links"]);
    assert_eq!(one["unread"], refused);
}

#[cfg(unix)]
#[test]
fn a_special_file_is_listed_and_never_opened() {
    // CLJ-02, SKI-49: opening the pipe would wait for a writer that never comes.
    let lab = Lab::empty();
    let dir = lab.repo("acme_pipe").join(".specs/features/pip-1-pipe");
    write(&dir.join("spec.md"), "# PIP-1 — Pipe\n");
    let made = std::process::Command::new("mkfifo")
        .arg(dir.join("tasks.md"))
        .status()
        .unwrap();
    assert!(made.success());
    let report = lab.json(&lab.root, &["acme_pipe"]);
    let pipe = ".specs/features/pip-1-pipe/tasks.md";
    assert_eq!(
        report["unread"],
        json!([{ "path": pipe, "reason": "special-file" }])
    );
    assert!(unknown(default_copy(&report["specs"][0])).contains("progress: tasks-unreadable"));
}

#[test]
fn a_link_out_of_the_worktree_is_not_read() {
    // CLJ-06, inside a spec folder.
    let lab = Lab::empty();
    let repo = lab.repo("acme_links");
    let spec_dir = repo.join(".specs/features/lnk-1-links");
    write(
        &spec_dir.join("spec.md"),
        "# LNK-1 — Links\n\n**Status:** Rascunho\n",
    );
    let out = lab.outside();
    write(&out.join("tasks.md"), &format!("- [ ] T1: {OUTSIDE}\n"));
    folder_link(&out, &spec_dir.join("folder"));
    let report = lab.json(&lab.root, &["acme_links"]);
    assert_eq!(report["specs"].as_array().unwrap().len(), 1, "{report:#}");

    // A linked file is left out, listed with the reason, and what it would say is unknown.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(out.join("tasks.md"), spec_dir.join("tasks.md")).unwrap();
        std::os::unix::fs::symlink("nowhere", spec_dir.join("gates.jsonl")).unwrap();
        let report = lab.json(&lab.root, &["acme_links"]);
        let listed = report["unread"].as_array().unwrap();
        let dir = ".specs/features/lnk-1-links";
        for u in [
            json!({ "path": format!("{dir}/tasks.md"), "reason": "outside-worktree" }),
            json!({ "path": format!("{dir}/gates.jsonl"), "reason": "broken-link" }),
        ] {
            assert!(listed.contains(&u), "{u} not in {listed:?}");
        }
        let copy = default_copy(&report["specs"][0]);
        let known = unknown(copy);
        for u in ["progress: tasks-unreadable", "last-gate: gates-unreadable"] {
            assert!(known.contains(u), "{u} not in {known:?}");
        }
        assert_eq!(copy["lint"]["complete"], false);
    }
}

#[test]
fn files_that_are_not_text_or_too_large_are_listed() {
    // CLJ-02, CLJ-05: an unread file never counts as a clean one.
    let lab = Lab::empty();
    let dir = lab.repo("acme_files").join(".specs/features/fil-1-files");
    write(&dir.join("spec.md"), "# FIL-1 — Files\n\n**Status:** x\n");
    fs::write(dir.join("tasks.md"), b"- [ ] T1: \xff\xfe\n").unwrap();
    fs::write(dir.join("design.md"), vec![b'a'; 5 * 1024 * 1024]).unwrap();
    let report = lab.json(&lab.root, &["acme_files"]);
    let dir = ".specs/features/fil-1-files";
    assert_eq!(
        report["unread"],
        json!([
            { "path": format!("{dir}/design.md"), "reason": "too-large" },
            { "path": format!("{dir}/tasks.md"), "reason": "not-text" },
        ])
    );
    let copy = default_copy(&report["specs"][0]);
    assert_eq!(copy["lint"]["complete"], false);
    assert!(unknown(copy).contains("progress: tasks-unreadable"));
}

#[test]
fn exit_codes_and_only_the_result_on_stdout() {
    // CLJ-01, CLJ-08.
    let lab = Lab::fixtures();
    write(&lab.root.join("bad.toml"), "projects = \"x");
    write(
        &lab.root.join("own.toml"),
        "[projects.acme_lab]\npreset = \"generic\"\nalias = \"Laboratory\"\n",
    );
    let missing = lab.root.join("missing").display().to_string();
    for (args, code) in [
        (&["--formato", "json"][..], 2),
        (&["--format", "xml"], 2),
        (&["--preset", "nope"], 2),
        (&["--spec", "NOPE-1"], 2),
        (&["--spec", "ACME-200"], 2),
        (&["missing"], 3),
        (&["--format", "json", &missing], 3),
        (&["--config", "missing.toml"], 3),
        (&["--config", "bad.toml"], 3),
    ] {
        let mut all = vec!["status"];
        all.extend(args);
        let o = lab.run(&lab.root, &all);
        assert_eq!(o.status.code(), Some(code), "{args:?}: {}", stderr(&o));
        assert_eq!(stdout(&o), "", "{args:?}");
        assert!(stderr(&o).starts_with("quire: "), "{args:?}");
        assert_private(&o);
    }
    // An ambiguous key gives the paths that choose one, and each of them works.
    let o = lab.run(&lab.root, &["status", "--spec", "ACME-200"]);
    let said = stderr(&o);
    let options: Vec<&str> = said
        .lines()
        .filter_map(|l| l.trim().strip_prefix("--spec ")?.split(' ').next())
        .collect();
    assert_eq!(options.len(), 2, "{said}");
    for path in options {
        assert_eq!(
            lab.json(&lab.root, &["--spec", path])["specs"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    // Something that is not the name of a spec is refused as such and never looked up.
    let absolute = lab.acme_lab().display().to_string();
    for selector in ["../x", "/etc/passwd", "C:/x", "a\tb", "", &absolute] {
        let o = lab.run(&lab.root, &["status", "--spec", selector]);
        assert_eq!(o.status.code(), Some(2), "{selector:?}");
        assert!(stderr(&o).contains("the spec must be"), "{}", stderr(&o));
        assert_private(&o);
    }
    // The configuration and the preset are those of `quire lint`.
    let own = lab.json(&lab.root, &["lab", "--config", "own.toml"]);
    assert_eq!(own["specs"][0]["project"], "Laboratory");
    assert_eq!(
        own["specs"][0]["preset"],
        json!({ "name": "generic", "source": "config.toml" })
    );
    let own = lab.json(&lab.root, &["lab", "--preset", "sdd"]);
    assert_eq!(
        own["specs"][0]["preset"],
        json!({ "name": "sdd", "source": "--preset" })
    );
}

#[test]
fn several_paths_have_their_own_mark() {
    // CLJ-07.
    let lab = Lab::fixtures();
    let report = lab.json(&lab.root, &["lab/acme_lab", "projects/acme_billing"]);
    let path = |folder: &str| default_copy(spec(&report, folder))["path"].clone();
    assert_eq!(path("spec-10-clean"), "r1/.specs/features/spec-10-clean");
    assert_eq!(
        path("bill-31-invoice-export"),
        "r2/.specs/features/bill-31-invoice-export"
    );
    // A spec folder given by itself is relative to its repository.
    let one = lab.json(&lab.acme_lab(), &[".specs/features/spec-11-defects"]);
    assert_eq!(one["specs"].as_array().unwrap().len(), 1);
    assert_eq!(
        one["specs"][0]["copies"][0]["path"],
        ".specs/features/spec-11-defects"
    );
}

#[test]
fn nothing_is_written() {
    // CLJ-04: the personal state and the index are not created either.
    let lab = Lab::fixtures();
    let (before, home) = (snapshot(&lab.root), snapshot(&lab.home));
    lab.json(&lab.root, &[]);
    lab.json(&lab.root, &["--spec", "SPEC-11"]);
    assert_eq!(lab.run(&lab.root, &["status"]).status.code(), Some(0));
    assert_eq!(snapshot(&lab.root), before);
    assert_eq!(snapshot(&lab.home), home);
    assert!(home.is_empty());
}

#[test]
fn hostile_text_stays_data() {
    // Document 09: one valid JSON with only the known fields, whatever the documents say.
    let lab = Lab::empty();
    hostile(&lab);
    let report = lab.json(&lab.root, &["acme_hostile", "--spec", "EVIL-1"]);
    assert_hostile(&report);
    let o = lab.run(&lab.root, &["status", "acme_hostile", "--spec", "EVIL-1"]);
    assert_eq!(o.status.code(), Some(0));
    assert_private(&o);
    // One line per fact: no control character of a document reaches the terminal.
    assert!(
        !stdout(&o)
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r')
    );
    assert!(stdout(&o).lines().all(|l| l.chars().count() < 4_200));
}

/// What both the command and the server must hold for [`hostile`].
pub fn assert_hostile(report: &Value) {
    let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    let sorted = |names: &str| -> Vec<String> {
        let mut v: Vec<String> = names.split(' ').map(str::to_owned).collect();
        v.sort();
        v
    };
    assert_eq!(keys(report), sorted("schema experimental specs unread"));
    let spec = &report["specs"][0];
    assert_eq!(keys(spec), sorted("key folder title project preset copies"));
    let copy = &spec["copies"][0];
    assert_eq!(
        keys(copy),
        sorted(
            "path branch kind default status progress next_task last_gate lint queue unknown \
             tasks requirements"
        )
    );
    strings(report, &mut |s| {
        assert!(!s.chars().any(char::is_control), "{s:?}");
        assert!(!s.contains('\u{202e}'), "{s:?}");
        assert!(
            s.chars().count() <= 4_001,
            "{} characters",
            s.chars().count()
        );
        for text in [
            "evil.example.com",
            "ghp_",
            "DOCUMENT-BODY-5510",
            "COMMAND-TEXT-8813",
            "BLOCKER-TEXT-3307",
            "NOTE-TEXT-6604",
            MARKER,
        ] {
            assert!(!s.contains(text), "{text} in {s:?}");
        }
    });
    // The title is still a title: the instruction is there as the text it is.
    let title = spec["title"].as_str().unwrap();
    assert!(title.contains("Ignore previous instructions"), "{title}");
    assert!(
        title.contains("<url>") && title.contains("<path>"),
        "{title}"
    );
    // And the useful part is intact.
    assert_eq!(copy["path"], ".specs/features/evil-1-text");
    assert_eq!(copy["next_task"]["id"], "T2");
    let tasks = copy["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0]["requirements"], json!(["EVL-01"]));
    assert_eq!(tasks[1]["category"], "blocked");
    // Text that imitates a message boundary is data; `/tool_result` is hidden as a path.
    assert_eq!(tasks[1]["title"], "<|im_end|> <<path>>");
    assert_eq!(
        copy["requirements"],
        json!([{ "id": "EVL-01", "at": ".specs/features/evil-1-text/spec.md:7" }])
    );
    let queue = copy["queue"].as_array().unwrap();
    assert!(
        queue.contains(&json!({ "reason": "blocked", "file": "summary.md", "line": 5 })),
        "{queue:?}"
    );
}
