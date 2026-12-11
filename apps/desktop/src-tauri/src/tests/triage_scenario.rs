//! §7.2 item 2 over IPC: the scenario of `crates/quire-core/tests/scenario` (three repositories,
//! the same key in two projects, divergent worktrees) through `triage_queue` and
//! `triage_resolve`, as the interface gets it: for every reason, the copy it opens (instance and
//! spec ids), and after each change, the same copy or nothing. `triage_compare` does the same
//! for the copies of a divergence.

use serde_json::{Value, json};

use super::{app_with_state, instance_at, invoke, scan_and_wait};

#[path = "../../../../../crates/quire-core/tests/scenario/mod.rs"]
mod scenario;

use scenario::*;

type App = tauri::App<tauri::test::MockRuntime>;
type Webview = tauri::WebviewWindow<tauri::test::MockRuntime>;

/// The scenario indexed by the app. The watcher polls once an hour, so only the test's own
/// scans reconcile: "before the rescan" is deterministic.
fn app() -> (App, Webview, tempfile::TempDir, Scenario) {
    let tmp = tempfile::tempdir().unwrap();
    let s = build(tmp.path());
    let cfg = tmp.path().join("quire.toml");
    let text = format!(
        "scan_paths = [\"ws\"]\npoll_interval_ms = 3600000\n\n[watch]\nmode = \"poll\"\n\n{CONFIG}"
    );
    std::fs::write(&cfg, text).unwrap();
    let config = quire_core::Config::load(&cfg).unwrap();
    let state =
        crate::state::AppState::new(config, Some(cfg), None, tmp.path().join("scenario.sqlite"))
            .unwrap();
    let (app, webview) = app_with_state(state);
    scan_and_wait(&app, &webview);
    // The first scan pinned every file as seen (USR-02); the scenario starts with nothing seen,
    // so its own edits raise no "changed" reason.
    invoke(&webview, "forget_seen", json!({})).unwrap();
    (app, webview, tmp, s)
}

fn queue(webview: &Webview) -> Value {
    let all = json!({ "filter": { "projects": [], "kinds": [] } });
    invoke(webview, "triage_queue", all).unwrap()
}

fn groups(q: &Value) -> Vec<Value> {
    q["groups"].as_array().unwrap().clone()
}

fn label(copy: &Value) -> String {
    copy_label(copy["identity"]["copy"].as_str().unwrap())
}

/// A group by label: project, spec, and each copy with the kinds of its reasons.
type Shape = (String, String, Vec<(String, Vec<String>)>);

/// Each group of the queue, by label.
fn shape(q: &Value) -> Vec<Shape> {
    groups(q)
        .iter()
        .map(|g| {
            let copies = g["copies"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| {
                    let kinds = c["reasons"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| r["signal"]["kind"].as_str().unwrap().to_owned())
                        .collect();
                    (label(&c["copy"]), kinds)
                })
                .collect();
            (
                project_label(g["project"].as_str().unwrap()),
                g["spec"].as_str().unwrap().to_owned(),
                copies,
            )
        })
        .collect()
}

/// A declared group: project, spec, and each copy with its one reason kind.
type Declared<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

fn expected(rows: &[Declared]) -> Vec<Shape> {
    rows.iter()
        .map(|(p, s, copies)| {
            (
                (*p).to_owned(),
                (*s).to_owned(),
                copies
                    .iter()
                    .map(|(c, k)| ((*c).to_owned(), vec![(*k).to_owned()]))
                    .collect(),
            )
        })
        .collect()
}

/// The group, copy and reason of `kind` in the copy `copy` of `(project, spec)`.
fn find(q: &Value, project: &str, spec: &str, copy: &str, kind: &str) -> (Value, Value, Value) {
    for g in groups(q) {
        if project_label(g["project"].as_str().unwrap()) != project || g["spec"] != spec {
            continue;
        }
        for c in g["copies"].as_array().unwrap() {
            if label(&c["copy"]) != copy {
                continue;
            }
            for r in c["reasons"].as_array().unwrap() {
                if r["signal"]["kind"] == kind {
                    return (g.clone(), c["copy"].clone(), r.clone());
                }
            }
        }
    }
    panic!("no {kind} of {project}/{spec} in {copy}");
}

fn resolve(webview: &Webview, copy: &Value, reason: &Value) -> Value {
    let target = json!({
        "project": copy["identity"]["project"],
        "spec": copy["identity"]["spec"],
        "copy": copy["identity"]["copy"],
        "key": reason["key"],
    });
    invoke(webview, "triage_resolve", json!({ "target": target })).unwrap()
}

/// The instance id of the copy `label` of `spec`, from the project list.
fn instance(webview: &Webview, label: &str, spec: &str) -> u64 {
    let list = invoke(webview, "list_projects", json!({})).unwrap();
    let root = if label.starts_with("ledger-") {
        format!("worktrees/{label}")
    } else {
        label.to_owned()
    };
    instance_at(&list, &format!("{root}/.specs/features/{spec}"))
}

#[test]
fn every_reason_of_the_scenario_opens_its_own_copy_and_follows_the_changes() {
    let (app, webview, _tmp, s) = app();

    // The declared queue, as the interface lists it (order, kinds, copies).
    let q = queue(&webview);
    let initial = expected(&[
        (NOTES, GATES, &[(NOTES, "gate-failed")]),
        (LEDGER, BILLING, &[(LEDGER, "gate-failed")]),
        (PORTAL, BILLING, &[(PORTAL, "gate-failed")]),
        (PORTAL, DEPS, &[(PORTAL, "lint-error")]),
        (NOTES, BLOCKED, &[(NOTES, "blocked")]),
        (
            LEDGER,
            RECONCILE,
            &[
                (LEDGER, "awaiting-review"),
                (LEDGER_A, "awaiting-review"),
                (LEDGER_B, "awaiting-review"),
                (LEDGER_C, "awaiting-review"),
            ],
        ),
    ]);
    assert_eq!(shape(&q), initial);
    assert_eq!(q["total"].as_u64(), Some(6));
    let reconcile = &groups(&q)[5];
    let versions: Vec<Vec<String>> = reconcile["divergence"]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_array().unwrap().iter().map(label).collect())
        .collect();
    assert_eq!(
        versions,
        [vec![LEDGER], vec![LEDGER_A, LEDGER_C], vec![LEDGER_B]]
    );
    assert!(
        reconcile["divergence"]["pair"].is_null(),
        "three versions: the author picks"
    );

    // Every reason opens its own copy: the instance the list has at that path, and its spec.
    for g in groups(&q) {
        let spec = g["spec"].as_str().unwrap();
        for c in g["copies"].as_array().unwrap() {
            let copy = &c["copy"];
            let id = instance(&webview, &label(copy), spec);
            assert_eq!(copy["instanceId"].as_u64(), Some(id));
            for r in c["reasons"].as_array().unwrap() {
                let out = resolve(&webview, copy, r);
                assert_eq!(out["resolution"]["kind"], "found", "{out}");
                assert_eq!(out["resolution"]["origin"], r["signal"]["origin"]);
                assert_eq!(out["instanceId"].as_u64(), Some(id), "{out}");
                assert_eq!(out["specId"], g["specId"]);
            }
        }
    }

    // Change 1: the origin line moves in the main checkout. Before the rescan, the reason opens
    // the same copy at the new line; after it, the queue lists the new line.
    scan_and_wait(&app, &webview);
    let q = queue(&webview);
    let (_, main, t2) = find(&q, LEDGER, RECONCILE, LEDGER, "awaiting-review");
    s.move_origin_line();
    let out = resolve(&webview, &main, &t2);
    assert_eq!(out["resolution"]["kind"], "moved", "{out}");
    assert_eq!(out["resolution"]["from"]["line"], 3);
    assert_eq!(out["resolution"]["to"]["line"], 5);
    assert_eq!(out["instanceId"], main["instanceId"]);
    scan_and_wait(&app, &webview);
    let q = queue(&webview);
    assert_eq!(shape(&q), initial);
    let (_, _, t2) = find(&q, LEDGER, RECONCILE, LEDGER, "awaiting-review");
    assert_eq!(t2["signal"]["origin"]["line"], 5);

    // Change 2: a copy goes away. Its reason is gone and opens nothing, although the very same
    // task is on the very same line in the other worktrees.
    let (_, b, b_t2) = find(&q, LEDGER, RECONCILE, LEDGER_B, "awaiting-review");
    s.remove_copy();
    scan_and_wait(&app, &webview);
    let out = resolve(&webview, &b, &b_t2);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["instanceId"].is_null() && out["specId"].is_null());
    let q = queue(&webview);
    let mut without_b = initial.clone();
    without_b[5].2.retain(|(c, _)| c != LEDGER_B);
    assert_eq!(shape(&q), without_b);
    let pair = &groups(&q)[5]["divergence"]["pair"];
    assert_eq!(
        (label(&pair[0]), label(&pair[1])),
        (LEDGER.to_owned(), LEDGER_A.to_owned())
    );

    // Change 3: a read the index promised is gone. Acting on it opens nothing and refreshes the
    // queue at once; the same key in the other project stays.
    let (_, portal, gate) = find(&q, PORTAL, BILLING, PORTAL, "gate-failed");
    s.remove_read();
    let out = resolve(&webview, &portal, &gate);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["instanceId"].is_null());
    let mut without_portal = without_b.clone();
    without_portal.remove(2);
    assert_eq!(shape(&queue(&webview)), without_portal);
    scan_and_wait(&app, &webview);
    let q = queue(&webview);
    assert_eq!(shape(&q), without_portal);
    let (_, ledger, gate) = find(&q, LEDGER, BILLING, LEDGER, "gate-failed");
    let out = resolve(&webview, &ledger, &gate);
    assert_eq!(out["resolution"]["kind"], "found", "{out}");
    assert_eq!(
        out["instanceId"].as_u64(),
        Some(instance(&webview, LEDGER, BILLING))
    );
}

/// Acting twice on a reason opens the same copy twice, with no recompute in between: the
/// action keeps the copy's report (the one of its own read), so the key is still there. After
/// `moved` the queue is refreshed with the new place, and acting on it opens the same copy.
#[test]
fn acting_twice_on_the_same_reason_opens_the_same_copy_twice() {
    let (_app, webview, _tmp, s) = app();
    let q = queue(&webview);
    // A gate reason opens gates.jsonl, which is never marked as seen, so nothing recomputes.
    let (_, copy, gate) = find(&q, NOTES, GATES, NOTES, "gate-failed");
    let first = resolve(&webview, &copy, &gate);
    assert_eq!(first["resolution"]["kind"], "found", "{first}");
    let second = resolve(&webview, &copy, &gate);
    assert_eq!(second["resolution"]["kind"], "found", "{second}");
    assert_eq!(second["instanceId"], first["instanceId"]);

    // The blocker moves two lines down before the index sees it (the watcher polls hourly).
    let summary = s.dir(NOTES, BLOCKED).join("summary.md");
    let text = std::fs::read_to_string(&summary).unwrap();
    std::fs::write(&summary, format!("<!-- a -->\n<!-- b -->\n{text}")).unwrap();
    let (_, copy, blocked) = find(&q, NOTES, BLOCKED, NOTES, "blocked");
    let moved = resolve(&webview, &copy, &blocked);
    assert_eq!(moved["resolution"]["kind"], "moved", "{moved}");
    let (_, copy, blocked) = find(&queue(&webview), NOTES, BLOCKED, NOTES, "blocked");
    let again = resolve(&webview, &copy, &blocked);
    assert_eq!(again["resolution"]["kind"], "found", "{again}");
    assert_eq!(again["instanceId"], moved["instanceId"]);
    assert_eq!(
        moved["instanceId"].as_u64(),
        Some(instance(&webview, NOTES, BLOCKED))
    );
}

/// R4 at click time: the record keeps its key but the cause went away before the click (a gate
/// edited from failed to passed, a task that no longer waits for review). Nothing opens, and
/// the queue is refreshed at once, before any scan.
#[test]
fn a_reason_whose_cause_went_away_opens_nothing() {
    let (_app, webview, _tmp, s) = app();
    let q = queue(&webview);
    let (_, notes, failed) = find(&q, NOTES, GATES, NOTES, "gate-failed");
    let (_, main, t2) = find(&q, LEDGER, RECONCILE, LEDGER, "awaiting-review");

    // Same date, level, command and head: only the result changed.
    std::fs::write(
        s.dir(NOTES, GATES).join("gates.jsonl"),
        gate(NEWER_TS, "pass", HEAD_NOTES),
    )
    .unwrap();
    let out = resolve(&webview, &notes, &failed);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["instanceId"].is_null() && out["specId"].is_null());
    let q = queue(&webview);
    assert!(
        !shape(&q).iter().any(|(_, spec, _)| spec == GATES),
        "{:?}",
        shape(&q)
    );

    // T2 is still on line 3; it just stopped waiting for review.
    std::fs::write(
        s.dir(LEDGER, RECONCILE).join("tasks.md"),
        "### Fase 1: Base\n- [ ] T1: a\n- [ ] T2: b\n",
    )
    .unwrap();
    let out = resolve(&webview, &main, &t2);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["instanceId"].is_null());
    let q = queue(&webview);
    let (_, _, copies) = shape(&q)
        .into_iter()
        .find(|(_, spec, _)| spec == RECONCILE)
        .unwrap();
    assert!(!copies.iter().any(|(c, _)| c == LEDGER), "{copies:?}");
}

/// Two copies of a divergence to compare, from their paths.
fn compare(webview: &Webview, a: &Value, b: &Value) -> Value {
    let target = json!({
        "project": a["identity"]["project"],
        "spec": a["identity"]["spec"],
        "a": a["identity"]["copy"],
        "b": b["identity"]["copy"],
    });
    invoke(webview, "triage_compare", json!({ "target": target })).unwrap()
}

/// The first copy of each version of the divergence of `led-102-reconcile`, by label.
fn versions(q: &Value) -> Vec<(String, Value)> {
    groups(q)
        .into_iter()
        .find(|g| g["spec"] == RECONCILE)
        .unwrap()["divergence"]["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (label(&v[0]), v[0].clone()))
        .collect()
}

/// A2a, A2b: picking two of three versions compares those two once they are checked again;
/// a copy that took the other's content, or went away, between the queue and the click opens
/// nothing; the queue follows after the scan it asks for.
#[test]
fn comparing_two_versions_checks_them_again_first() {
    let (app, webview, _tmp, s) = app();
    let v = versions(&queue(&webview));
    let labels: Vec<&str> = v.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, [LEDGER, LEDGER_A, LEDGER_B]);
    let (main, a, b) = (&v[0].1, &v[1].1, &v[2].1);

    // Any two of the three: the pair to open, as the index has it.
    for (x, y) in [(main, b), (a, b), (main, a)] {
        let out = compare(&webview, x, y);
        assert_eq!(out["resolution"]["kind"], "diverged", "{out}");
        assert_eq!(out["pair"][0]["instanceId"], x["instanceId"]);
        assert_eq!(out["pair"][1]["instanceId"], y["instanceId"]);
        assert_eq!(out["pair"][0]["specId"], x["specId"]);
    }
    // Two different copies of this spec only: a path of another spec is not one of its copies.
    let out = compare(&webview, a, a);
    assert_eq!(out["resolution"]["kind"], "otherSpec", "{out}");
    assert!(out["pair"].is_null());
    let (_, portal, _) = find(&queue(&webview), PORTAL, BILLING, PORTAL, "gate-failed");
    let out = compare(&webview, main, &portal);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["pair"].is_null());

    // ledger-b takes the content of the main checkout after the queue was built.
    let spec_md = std::fs::read(s.dir(LEDGER, RECONCILE).join("spec.md")).unwrap();
    std::fs::write(s.dir(LEDGER_B, RECONCILE).join("spec.md"), spec_md).unwrap();
    let out = compare(&webview, main, b);
    assert_eq!(out["resolution"]["kind"], "converged", "{out}");
    assert!(out["pair"].is_null());
    // The other pair with ledger-b still differs.
    assert_eq!(compare(&webview, a, b)["resolution"]["kind"], "diverged");
    // The scan the command asked for brings the queue up to date: two versions left.
    scan_and_wait(&app, &webview);
    let v = versions(&queue(&webview));
    assert_eq!(v.len(), 2, "{v:?}");

    // ledger-b goes away before the click: gone, and nothing else is opened instead.
    s.remove_copy();
    let out = compare(&webview, main, b);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["pair"].is_null());
    scan_and_wait(&app, &webview);
    let out = compare(&webview, main, b);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert_eq!(compare(&webview, main, a)["resolution"]["kind"], "diverged");
}

/// The tasks of "Esperando outra coisa" of `spec`, as the interface lists them.
fn waiting(q: &Value, spec: &str) -> Vec<Value> {
    q["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["spec"] == spec)
        .cloned()
        .collect()
}

/// R4 for "Esperando outra coisa": opening a waiting task finds it again by its id in the same
/// copy, at its line now; a task that stopped waiting, or whose id is now in two waiting tasks,
/// opens nothing and the queue is refreshed at once, before any scan.
#[test]
fn a_waiting_task_opens_its_line_now_or_nothing() {
    let (app, webview, _tmp, s) = app();
    let tasks = s.dir(NOTES, BLOCKED).join("tasks.md");
    let ci = "- [ ] T2 (aguardando pipeline de CI): b\n";
    std::fs::write(&tasks, format!("### Fase 1: Base\n- [ ] T1: a\n{ci}")).unwrap();
    scan_and_wait(&app, &webview);
    let q = queue(&webview);
    let [w] = waiting(&q, BLOCKED).try_into().unwrap();
    assert_eq!(
        (w["task"].as_str(), w["line"].as_u64()),
        (Some("T2"), Some(3))
    );
    let copy = &w["copy"];
    let id = instance(&webview, NOTES, BLOCKED);
    let out = resolve(&webview, copy, &w);
    assert_eq!(out["resolution"]["kind"], "found", "{out}");
    assert_eq!(out["resolution"]["origin"]["line"], 3);
    assert_eq!(out["instanceId"].as_u64(), Some(id));
    assert_eq!(out["specId"], copy["specId"]);

    // Two lines go above it before the index sees it: the same copy, at the new line; the
    // refreshed queue lists that line.
    std::fs::write(
        &tasks,
        format!("# Tarefas\n\n### Fase 1: Base\n- [ ] T1: a\n{ci}"),
    )
    .unwrap();
    let out = resolve(&webview, copy, &w);
    assert_eq!(out["resolution"]["kind"], "moved", "{out}");
    assert_eq!(out["resolution"]["to"]["line"], 5);
    assert_eq!(out["instanceId"].as_u64(), Some(id));
    let [w] = waiting(&queue(&webview), BLOCKED).try_into().unwrap();
    assert_eq!(w["line"], 5);

    // The id now in two waiting tasks, neither where it was: nothing opens.
    std::fs::write(
        &tasks,
        format!("### Fase 1: Base\n- [ ] T1: a\n{ci}- [ ] T2 (aguardando deploy em CI): c\n"),
    )
    .unwrap();
    let out = resolve(&webview, copy, &w);
    assert_eq!(out["resolution"]["kind"], "ambiguous", "{out}");
    assert!(out["instanceId"].is_null() && out["specId"].is_null());
    assert_eq!(waiting(&queue(&webview), BLOCKED).len(), 2);

    // Still on its line, no longer waiting: gone, and the queue no longer lists it.
    let [w, _] = waiting(&queue(&webview), BLOCKED).try_into().unwrap();
    std::fs::write(&tasks, "### Fase 1: Base\n- [ ] T1: a\n- [ ] T2: b\n").unwrap();
    let out = resolve(&webview, copy, &w);
    assert_eq!(out["resolution"]["kind"], "gone", "{out}");
    assert!(out["instanceId"].is_null() && out["specId"].is_null());
    assert!(waiting(&queue(&webview), BLOCKED).is_empty());
}
