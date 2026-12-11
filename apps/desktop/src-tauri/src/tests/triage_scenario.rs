//! §7.2 item 2 over IPC: the scenario of `crates/quire-core/tests/scenario` (three repositories,
//! the same key in two projects, divergent worktrees) through `triage_queue` and
//! `triage_resolve`, as the interface gets it: for every reason, the copy it opens (instance and
//! spec ids), and after each change, the same copy or nothing.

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
