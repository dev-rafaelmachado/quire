#![allow(clippy::unwrap_used)] // test-only crate

//! The integrated triage scenario of §7.2, level A (CI on Linux and Windows):
//!
//! - item 2: three repositories, the same spec key in two projects, two divergent worktrees of
//!   one spec plus a third identical to one of them. The test declares the queue (order, kinds,
//!   origins, the tie and what has no evidence), then moves an origin line, removes a copy and
//!   takes a read away; after each change it reconciles and checks the whole queue and where
//!   each reason opens (R4: the same copy, the right place).
//! - item 3 (TEC-07): the cache deleted and rebuilt. What comes from disk is the same, what is
//!   personal (seen, resume) starts over, and the specs on disk differ from the fixture only by
//!   what the fixture itself wrote.
//!
//! The scenario lives in `tests/scenario`, shared with the IPC test of the desktop app.

mod scenario;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, InstanceInfo};
use quire_core::lint::Rule;
use quire_core::triage::{
    ChangedInput, CopyIdentity, CopySource, DivergenceAction, Origin, PairCheck, PairResolution,
    Queue, Resolution, Signal, SignalKind, Triage, UnknownCause, check_pair, sources_from_index,
};
use quire_core::userstate::reading::{self, SeenKey};
use quire_core::userstate::resume::{self, Whereabouts};
use quire_core::userstate::{ChangeTracker, Limits, NavigationStore, SeenStore, ensure_dir};
use scenario::*;

fn reconcile(index: &mut Index, ws: &Path, config: &Config) {
    index
        .reconcile(&[ws.to_path_buf()], config, &mut GitResolver::new(), |_| {})
        .unwrap();
}

fn sources(index: &Index, config: &Config) -> Vec<CopySource> {
    sources_from_index(index, config).unwrap()
}

// ------------------------------------------------------------------ the declared queue

/// One group of the queue with paths replaced by labels, so it can be written by hand.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    project: String,
    spec: String,
    weight: u8,
    /// Copy label and its reasons (kind and origin), in queue order.
    copies: Vec<(String, Vec<(SignalKind, Origin)>)>,
    divergence: Option<Div>,
}

/// The divergence of a group: the versions (copy labels) and what it opens.
#[derive(Debug, PartialEq, Eq)]
struct Div {
    versions: Vec<Vec<String>>,
    /// `Some` for two versions (the pair opened directly), `None` for "choose".
    pair: Option<(String, String)>,
}

fn row(project: &str, spec: &str, weight: u8, copies: &[(&str, Vec<(SignalKind, Origin)>)]) -> Row {
    Row {
        project: project.to_owned(),
        spec: spec.to_owned(),
        weight,
        copies: copies
            .iter()
            .map(|(c, s)| ((*c).to_owned(), s.clone()))
            .collect(),
        divergence: None,
    }
}

impl Row {
    fn diverged(mut self, versions: &[&[&str]], pair: Option<(&str, &str)>) -> Self {
        self.divergence = Some(Div {
            versions: versions
                .iter()
                .map(|v| v.iter().map(|c| (*c).to_owned()).collect())
                .collect(),
            pair: pair.map(|(a, b)| (a.to_owned(), b.to_owned())),
        });
        self
    }
}

fn rows(q: &Queue) -> Vec<Row> {
    q.groups
        .iter()
        .map(|g| {
            // Every reason of a copy belongs to that copy (R3), whatever the label says.
            for c in &g.copies {
                assert!(c.signals.iter().all(|s| s.copy == c.copy), "{c:?}");
                assert_eq!((&c.copy.project, &c.copy.spec), (&g.project, &g.spec));
            }
            Row {
                project: project_label(&g.project),
                spec: g.spec.clone(),
                weight: g.weight,
                copies: g
                    .copies
                    .iter()
                    .map(|c| {
                        (
                            copy_label(&c.copy.copy),
                            c.signals
                                .iter()
                                .map(|s| (s.kind, s.origin.clone()))
                                .collect(),
                        )
                    })
                    .collect(),
                divergence: g.divergence.as_ref().map(|d| Div {
                    versions: d
                        .versions
                        .iter()
                        .map(|v| v.copies.iter().map(|c| copy_label(&c.copy)).collect())
                        .collect(),
                    pair: match &d.action {
                        DivergenceAction::Pair { a, b } => {
                            Some((copy_label(&a.copy), copy_label(&b.copy)))
                        }
                        DivergenceAction::Choose => None,
                    },
                }),
            }
        })
        .collect()
}

fn gate_origin(line: u32, ts: &str, head: &str) -> Origin {
    Origin::Gate {
        line,
        ts: Some(ts.to_owned()),
        level: Some("fase".to_owned()),
        cmd: Some("make check".to_owned()),
        head: Some(head.to_owned()),
    }
}

fn task(id: &str, line: u32) -> Origin {
    Origin::Task {
        id: id.to_owned(),
        line,
        requirements: vec![],
    }
}

fn gate_failed(line: u32, ts: &str, head: &str) -> Vec<(SignalKind, Origin)> {
    vec![(SignalKind::GateFailed, gate_origin(line, ts, head))]
}

fn awaiting(line: u32) -> Vec<(SignalKind, Origin)> {
    vec![(SignalKind::AwaitingReview, task("T2", line))]
}

/// The queue as declared before any change, with `led-102-reconcile` passed in (it is what
/// the changes touch). Order: weight, then the newest date of that weight, then identity.
fn declared(reconcile_row: Row, portal_gate: bool) -> Vec<Row> {
    let mut out = vec![
        // Weight 1, newest gate first.
        row(
            NOTES,
            GATES,
            1,
            &[(NOTES, gate_failed(1, NEWER_TS, HEAD_NOTES))],
        ),
        // The tie: same key, same weight, same date. Two groups (R3), ordered by project key.
        row(
            LEDGER,
            BILLING,
            1,
            &[(LEDGER, gate_failed(1, TIE_TS, HEAD_LEDGER))],
        ),
    ];
    if portal_gate {
        out.push(row(
            PORTAL,
            BILLING,
            1,
            &[(PORTAL, gate_failed(1, TIE_TS, HEAD_PORTAL))],
        ));
    }
    out.extend([
        row(
            PORTAL,
            DEPS,
            2,
            &[(
                PORTAL,
                vec![(
                    SignalKind::LintError,
                    Origin::Lint {
                        file: "tasks.md".into(),
                        line: 7,
                        rule: Rule::UnknownDependency,
                        params: BTreeMap::from([
                            ("dependency".to_owned(), "T99".to_owned()),
                            ("task".to_owned(), "T1".to_owned()),
                        ]),
                    },
                )],
            )],
        ),
        row(
            NOTES,
            BLOCKED,
            3,
            &[(
                NOTES,
                vec![(
                    SignalKind::Blocked,
                    Origin::Blockers {
                        line: 5,
                        text: BLOCKER.to_owned(),
                    },
                )],
            )],
        ),
        reconcile_row,
    ]);
    out
}

/// `led-102-reconcile` before any change: T2 awaits review on line 3 of every copy; three
/// versions (main, A twice, B), so the author chooses the pair.
fn reconcile_initial() -> Row {
    row(
        LEDGER,
        RECONCILE,
        4,
        &[
            (LEDGER, awaiting(3)),
            (LEDGER_A, awaiting(3)),
            (LEDGER_B, awaiting(3)),
            (LEDGER_C, awaiting(3)),
        ],
    )
    .diverged(&[&[LEDGER], &[LEDGER_A, LEDGER_C], &[LEDGER_B]], None)
}

/// The signal of `kind` of the copy `label` in the group `(project, spec)`.
fn signal_of(q: &Queue, project: &str, spec: &str, label: &str, kind: SignalKind) -> Signal {
    q.groups
        .iter()
        .filter(|g| project_label(&g.project) == project && g.spec == spec)
        .flat_map(|g| &g.copies)
        .filter(|c| copy_label(&c.copy.copy) == label)
        .flat_map(|c| &c.signals)
        .find(|s| s.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} of {project}/{spec} in {label}"))
        .clone()
}

/// R4 for every reason of the queue: each one opens where it says, in its own copy.
fn every_reason_opens_in_place(triage: &mut Triage, src: &[CopySource], q: &Queue) {
    for g in &q.groups {
        for c in &g.copies {
            for s in &c.signals {
                assert_eq!(
                    triage.resolve(src, s),
                    Resolution::Found {
                        origin: s.origin.clone()
                    },
                    "{s:?}"
                );
            }
        }
    }
}

/// The unknown results of the copy `label` of `(project, spec)`.
fn unknown_of(q: &Queue, project: &str, spec: &str) -> Vec<(SignalKind, UnknownCause)> {
    q.unknown
        .iter()
        .filter(|u| project_label(&u.copy.project) == project && u.copy.spec == spec)
        .map(|u| (u.kind, u.cause))
        .collect()
}

/// The identity of the copy `label` of `spec`.
fn copy_of(src: &[CopySource], spec: &str, label: &str) -> CopyIdentity {
    src.iter()
        .find(|s| s.identity.spec == spec && copy_label(&s.identity.copy) == label)
        .unwrap_or_else(|| panic!("no copy {label} of {spec}"))
        .identity
        .clone()
}

struct Indexed {
    _tmp: tempfile::TempDir,
    scenario: Scenario,
    config: Config,
    index_path: PathBuf,
}

fn indexed() -> Indexed {
    let tmp = tempfile::tempdir().unwrap();
    // Git works on the path as given (no verbatim `\\?\` prefix on Windows); the test compares
    // copies by label, never by absolute path.
    let root = tmp.path().to_path_buf();
    let scenario = build(&root);
    let config_path = root.join("config").join("quire.toml");
    write(&config_path, CONFIG);
    Indexed {
        config: Config::load(&config_path).unwrap(),
        index_path: root.join("cache").join("index.sqlite"),
        scenario,
        _tmp: tmp,
    }
}

/// §7.2 item 2: the declared queue, and after each change the whole queue and where each
/// reason opens.
#[test]
fn the_declared_queue_follows_each_change_and_opens_in_the_same_copy() {
    let Indexed {
        _tmp,
        scenario: s,
        config,
        index_path,
    } = indexed();
    let mut index = Index::open(&index_path).unwrap();
    reconcile(&mut index, &s.ws, &config);
    let projects = index.list().unwrap();
    assert_eq!(projects.len(), 3);
    let src = sources(&index, &config);
    // Specs per repository: 2 + 2 + 3, with led-102-reconcile in four copies.
    assert_eq!(src.len(), 10);
    let mut triage = Triage::new();

    // ---- The declared queue.
    let q0 = triage.refresh(&src);
    assert_eq!(rows(&q0), declared(reconcile_initial(), true));
    let at: Vec<Option<i64>> = q0.groups.iter().take(3).map(|g| g.at).collect();
    assert_eq!(at, [Some(NEWER_MS), Some(TIE_MS), Some(TIE_MS)]);
    // The tie is broken by identity: the project keys, in order.
    assert!(q0.groups[1].project < q0.groups[2].project);
    // No evidence is never a row: not-107-empty is only in the unknown results.
    assert!(q0.groups.iter().all(|g| g.spec != EMPTY));
    let empty = unknown_of(&q0, NOTES, EMPTY);
    for expected in [
        (SignalKind::GateFailed, UnknownCause::NoGates),
        (SignalKind::Blocked, UnknownCause::NoSummary),
        (SignalKind::AwaitingReview, UnknownCause::NoTasks),
        (SignalKind::Changed, UnknownCause::NotTracked),
    ] {
        assert!(empty.contains(&expected), "{empty:?}");
    }
    assert!(q0.waiting.is_empty() && q0.unverifiable.is_empty());
    every_reason_opens_in_place(&mut triage, &src, &q0);

    // ---- Change 1: the origin line moves in the main checkout only.
    let main_t2 = signal_of(&q0, LEDGER, RECONCILE, LEDGER, SignalKind::AwaitingReview);
    let a_t2 = signal_of(&q0, LEDGER, RECONCILE, LEDGER_A, SignalKind::AwaitingReview);
    let b_t2 = signal_of(&q0, LEDGER, RECONCILE, LEDGER_B, SignalKind::AwaitingReview);
    s.move_origin_line();
    // Acted on before the index caught up: the same copy, the new line.
    assert_eq!(
        triage.resolve(&src, &main_t2),
        Resolution::Moved {
            from: task("T2", 3),
            to: task("T2", 5)
        }
    );
    // The other copies did not move.
    assert_eq!(
        triage.resolve(&src, &a_t2),
        Resolution::Found {
            origin: task("T2", 3)
        }
    );
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    let q1 = triage.refresh(&src);
    let reconcile_moved = row(
        LEDGER,
        RECONCILE,
        4,
        &[
            (LEDGER, awaiting(5)),
            (LEDGER_A, awaiting(3)),
            (LEDGER_B, awaiting(3)),
            (LEDGER_C, awaiting(3)),
        ],
    )
    .diverged(&[&[LEDGER], &[LEDGER_A, LEDGER_C], &[LEDGER_B]], None);
    assert_eq!(rows(&q1), declared(reconcile_moved, true));
    assert_eq!(
        q1,
        Triage::new().refresh(&src),
        "the cache agrees with a cold run"
    );
    every_reason_opens_in_place(&mut triage, &src, &q1);

    // ---- Change 2: a copy goes away. Its reason is gone, never opened in a sibling copy that
    // has the very same task on the very same line.
    s.remove_copy();
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    assert_eq!(src.len(), 9);
    assert_eq!(triage.resolve(&src, &b_t2), Resolution::Gone);
    let q2 = triage.refresh(&src);
    // Two versions left: the pair opens directly, one copy of each (the first by identity).
    let reconcile_pair = row(
        LEDGER,
        RECONCILE,
        4,
        &[
            (LEDGER, awaiting(5)),
            (LEDGER_A, awaiting(3)),
            (LEDGER_C, awaiting(3)),
        ],
    )
    .diverged(
        &[&[LEDGER], &[LEDGER_A, LEDGER_C]],
        Some((LEDGER, LEDGER_A)),
    );
    assert_eq!(rows(&q2), declared(reconcile_pair, true));
    assert_eq!(q2, Triage::new().refresh(&src));
    every_reason_opens_in_place(&mut triage, &src, &q2);

    // ---- Change 3: a read the index promised is gone before triage reads it.
    let portal_gate = signal_of(&q2, PORTAL, BILLING, PORTAL, SignalKind::GateFailed);
    let ledger_gate = signal_of(&q2, LEDGER, BILLING, LEDGER, SignalKind::GateFailed);
    s.remove_read();
    // Acting on it reads the copy again (the index has not caught up, its stamp is the same):
    // gone, and the queue shows that read.
    assert_eq!(triage.resolve(&src, &portal_gate), Resolution::Gone);
    let q3 = triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, 0);
    let reconcile_pair = || {
        row(
            LEDGER,
            RECONCILE,
            4,
            &[
                (LEDGER, awaiting(5)),
                (LEDGER_A, awaiting(3)),
                (LEDGER_C, awaiting(3)),
            ],
        )
        .diverged(
            &[&[LEDGER], &[LEDGER_A, LEDGER_C]],
            Some((LEDGER, LEDGER_A)),
        )
    };
    // The gate read failed: no conclusion, no row; the same key in the other project stays.
    assert_eq!(rows(&q3), declared(reconcile_pair(), false));
    assert!(
        unknown_of(&q3, PORTAL, BILLING).contains(&(SignalKind::GateFailed, UnknownCause::NoGates))
    );
    assert_eq!(
        triage.resolve(&src, &ledger_gate),
        Resolution::Found {
            origin: gate_origin(1, TIE_TS, HEAD_LEDGER)
        }
    );
    // Once the index catches up the queue is the same.
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    let q3b = triage.refresh(&src);
    assert_eq!(rows(&q3b), declared(reconcile_pair(), false));
    assert_eq!(q3b, Triage::new().refresh(&src));
    every_reason_opens_in_place(&mut triage, &src, &q3b);

    // ---- Change 3b (Unix): a file that cannot be read is a reason of its own, with its date.
    #[cfg(unix)]
    unreadable_file_is_a_reason(&s, &mut index, &config, &mut triage, reconcile_pair);
}

/// A file of `pay-101-billing` in acme-ledger without read permission: an `unreadable` reason
/// (weight 1) dated by the file, so the group moves to the top, and it opens in place.
#[cfg(unix)]
fn unreadable_file_is_a_reason(
    s: &Scenario,
    index: &mut Index,
    config: &Config,
    triage: &mut Triage,
    reconcile_pair: impl Fn() -> Row,
) {
    use std::time::{Duration, SystemTime};

    const LOCKED_MS: i64 = 1_772_524_800_000; // 2026-03-03T08:00:00Z, newer than every gate
    let design = s.dir(LEDGER, BILLING).join("design.md");
    let when = SystemTime::UNIX_EPOCH + Duration::from_millis(LOCKED_MS as u64);
    fs::File::options()
        .write(true)
        .open(&design)
        .unwrap()
        .set_modified(when)
        .unwrap();
    if !lock(&design) {
        return;
    }
    reconcile(index, &s.ws, config);
    let src = sources(index, config);
    let q = triage.refresh(&src);

    let mut expected = declared(reconcile_pair(), false);
    let mut ledger = expected.remove(1);
    let (kind, reason) = match &q.groups[0].copies[0].signals[..] {
        [_, s] => match &s.origin {
            Origin::File { reason, .. } => (s.kind, reason.clone()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(kind, SignalKind::Unreadable);
    assert!(reason.to_lowercase().contains("permission"), "{reason}");
    ledger.copies[0].1.push((
        SignalKind::Unreadable,
        Origin::File {
            file: "design.md".into(),
            reason,
        },
    ));
    expected.insert(0, ledger);
    assert_eq!(rows(&q), expected);
    assert_eq!(q.groups[0].at, Some(LOCKED_MS));
    assert_eq!(q, Triage::new().refresh(&src));
    every_reason_opens_in_place(triage, &src, &q);
    unlock(&design);
}

/// Takes read permission away from `file`; `false` (and the file untouched) when this process
/// can read it anyway (root), so the caller skips.
#[cfg(unix)]
fn lock(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(file).is_ok() {
        eprintln!("skipped: running with permission to read mode 000 files (root?)");
        unlock(file);
        return false;
    }
    true
}

#[cfg(unix)]
fn unlock(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap();
}

/// A file that could not be read and is readable again, with the same size and mtime (only its
/// permission changed): the next reconcile must read it again (TEC-07: what the cache says is
/// what a rebuilt cache says). Name, size and mtime alone would keep the instance as unchanged,
/// with the content hash taken with the "unreadable" marker, and the triage cache (same stamp)
/// would keep the reason.
#[cfg(unix)]
#[test]
fn a_file_readable_again_is_read_again() {
    let Indexed {
        _tmp,
        scenario: s,
        config,
        index_path,
    } = indexed();
    let mut index = Index::open(&index_path).unwrap();
    reconcile(&mut index, &s.ws, &config);
    let mut triage = Triage::new();
    let q0 = triage.refresh(&sources(&index, &config));
    assert_eq!(rows(&q0), declared(reconcile_initial(), true));

    // ledger-c has the same content as ledger-a. One of its files is rewritten without read
    // permission (a new mtime, so the index sees it), then given its permission back (chmod
    // only: same size, same mtime).
    let spec_c = s.dir(LEDGER_C, RECONCILE).join("spec.md");
    let when =
        std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_772_524_800_000);
    fs::File::options()
        .write(true)
        .open(&spec_c)
        .unwrap()
        .set_modified(when)
        .unwrap();
    if !lock(&spec_c) {
        return;
    }
    reconcile(&mut index, &s.ws, &config);
    let locked = triage.refresh(&sources(&index, &config));
    unlock(&spec_c);
    let c = signal_of(&locked, LEDGER, RECONCILE, LEDGER_C, SignalKind::Unreadable);
    assert!(
        matches!(&c.origin, Origin::File { file, .. } if file == "spec.md"),
        "{c:?}"
    );

    // Readable again, nothing else changed.
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    let hash = |label: &str| {
        src.iter()
            .find(|c| c.identity.spec == RECONCILE && copy_label(&c.identity.copy) == label)
            .unwrap()
            .content_hash
            .clone()
    };
    assert_eq!(
        hash(LEDGER_C),
        hash(LEDGER_A),
        "same bytes, same content hash"
    );
    let q = triage.refresh(&src);
    assert_eq!(rows(&q), declared(reconcile_initial(), true));

    // And what a rebuilt cache says is the same.
    drop(index);
    fs::remove_dir_all(index_path.parent().unwrap()).unwrap();
    let mut fresh = Index::open(&index_path).unwrap();
    reconcile(&mut fresh, &s.ws, &config);
    assert_eq!(q, Triage::new().refresh(&sources(&fresh, &config)));
}

// ------------------------------------------------------------------ cache (TEC-07)

/// Every file under `roots` but git's own (`.git` folders and files), by path relative to the
/// parent of the first root, with its bytes: names, contents and any temporary file count.
fn tree(roots: &[&Path]) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() == ".git" {
                continue;
            }
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            assert!(!kind.is_symlink(), "{}", path.display());
            if kind.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path.strip_prefix(base).unwrap();
                let key = rel.to_string_lossy().replace('\\', "/");
                out.insert(key, fs::read(&path).unwrap());
            }
        }
    }
    let base = roots[0].parent().unwrap();
    let mut out = BTreeMap::new();
    for root in roots {
        if root.is_dir() {
            walk(base, root, &mut out);
        } else {
            let key = root
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(key, fs::read(root).unwrap());
        }
    }
    out
}

/// Paths whose bytes differ between two trees (added, removed or changed).
fn delta(a: &BTreeMap<String, Vec<u8>>, b: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| a.get(*k) != b.get(*k))
        .cloned()
        .collect()
}

fn infos(index: &Index) -> Vec<InstanceInfo> {
    index
        .list()
        .unwrap()
        .iter()
        .flat_map(|p| &p.specs)
        .flat_map(|s| &s.instances)
        .filter_map(|i| index.instance_info(i.id).unwrap())
        .collect()
}

/// The sources with "changed since seen" fed from the personal store, as the app does: every
/// copy gets an input, empty when nothing changed.
fn personal_sources(index: &Index, config: &Config, store: &SeenStore) -> Vec<CopySource> {
    let infos = infos(index);
    let changes = ChangeTracker::new().scan(store, &infos).unwrap();
    let by_id: HashMap<i64, Vec<String>> =
        changes.iter().map(|c| (c.instance_id, c.names())).collect();
    let by_dir: HashMap<PathBuf, ChangedInput> = infos
        .iter()
        .map(|i| {
            let files = by_id.get(&i.id).cloned().unwrap_or_default();
            (i.path.clone(), ChangedInput { files })
        })
        .collect();
    let mut src = sources(index, config);
    for s in &mut src {
        s.changed = Some(by_dir.get(&s.dir).cloned().unwrap_or_default());
    }
    src
}

/// Every reason of kind `changed`, as (project, spec, copy, origin).
fn changed_reasons(q: &Queue) -> Vec<(String, String, String, Origin)> {
    q.groups
        .iter()
        .flat_map(|g| &g.copies)
        .flat_map(|c| &c.signals)
        .filter(|s| s.kind == SignalKind::Changed)
        .map(|s| {
            (
                project_label(&s.copy.project),
                s.copy.spec.clone(),
                copy_label(&s.copy.copy),
                s.origin.clone(),
            )
        })
        .collect()
}

/// The queue without its `changed` reasons (and the groups left with none).
fn without_changed(q: &Queue) -> Vec<Row> {
    let mut q = q.clone();
    for g in &mut q.groups {
        for c in &mut g.copies {
            c.signals.retain(|s| s.kind != SignalKind::Changed);
        }
        g.copies.retain(|c| !c.signals.is_empty());
    }
    q.groups
        .retain(|g| !g.copies.is_empty() || g.divergence.is_some());
    rows(&q)
}

/// The seen marks of every Markdown file of the copy `info`, as `(identity, mark present)`.
fn marks_of(store: &SeenStore, info: &InstanceInfo) -> Vec<(String, bool)> {
    info.files
        .iter()
        .filter(|f| reading::eligible(&f.0))
        .map(|(name, _, _)| {
            let id = SeenKey::new(&info.repo_root, &info.path, name).identity();
            let present = store.get(&id).unwrap().is_some();
            (id, present)
        })
        .collect()
}

/// §7.2 item 3, TEC-07: deleting the cache and reindexing brings back every signal read from
/// disk, starts the personal ones over, and leaves the specs as the fixture wrote them.
#[test]
fn deleting_the_cache_rebuilds_disk_signals_and_starts_personal_state_over() {
    let Indexed {
        _tmp,
        scenario: s,
        config,
        index_path,
    } = indexed();
    let config_file = index_path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("config")
        .join("quire.toml");
    let roots = [s.ws.as_path(), config_file.as_path()];
    let fixture = tree(&roots);
    let user_dir = quire_core::userstate::dir_for(&index_path);
    let label_a = |info: &&InstanceInfo| {
        info.path
            .ends_with(Path::new("worktrees/ledger-a/.specs/features").join(RECONCILE))
    };

    // The reader at work: indexes, opens a copy from the queue (seen) and leaves it (resume).
    let mut index = Index::open(&index_path).unwrap();
    reconcile(&mut index, &s.ws, &config);
    let state = ensure_dir(&user_dir).unwrap();
    let (mut store, _) = SeenStore::open(&state, Limits::default()).unwrap();
    let all = infos(&index);
    let a = all.iter().find(label_a).unwrap().clone();
    for (name, _, _) in a.files.iter().filter(|f| reading::eligible(&f.0)) {
        let bytes = fs::read(a.path.join(name)).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let id = SeenKey::new(&a.repo_root, &a.path, name).identity();
        store
            .mark(&id, &reading::fingerprint(&bytes), Some(&text), 1_000)
            .unwrap();
    }
    let (nav_store, mut nav, _) = NavigationStore::open(&state);
    let list = index.list().unwrap();
    let recent = resume::recent_for(&list, a.id, Some("tasks.md".into()), 2_000).unwrap();
    assert!(resume::visit(&mut nav.recents, recent.clone()));
    nav_store.save(&nav).unwrap();

    // The fixture's agent writes: a task in ledger-a, and a passing gate (the external writer).
    let tasks_a = s.dir(LEDGER_A, RECONCILE).join("tasks.md");
    append(&tasks_a, "- [ ] T3: c\n");
    let gates_notes = s.dir(NOTES, GATES).join("gates.jsonl");
    append(&gates_notes, &gate(PASS_TS, "pass", HEAD_NOTES));
    reconcile(&mut index, &s.ws, &config);

    let disk_before = Triage::new().refresh(&sources(&index, &config));
    let personal_before = Triage::new().refresh(&personal_sources(&index, &config, &store));
    // The gate passed: not-103 left the queue. The edit is "changed since seen" in ledger-a.
    assert!(disk_before.groups.iter().all(|g| g.spec != GATES));
    assert_eq!(
        changed_reasons(&personal_before),
        [(
            LEDGER.to_owned(),
            RECONCILE.to_owned(),
            LEDGER_A.to_owned(),
            Origin::Changed {
                file: "tasks.md".into()
            }
        )]
    );
    assert_eq!(without_changed(&personal_before), rows(&disk_before));
    assert!(marks_of(&store, &a).iter().all(|(_, present)| *present));
    let written = tree(&roots);

    // ---- The cache deleted: index and personal state, the whole folder.
    drop(store);
    drop(nav_store);
    drop(state);
    drop(index);
    fs::remove_dir_all(index_path.parent().unwrap()).unwrap();
    assert!(!user_dir.exists());

    let mut index = Index::open(&index_path).unwrap();
    reconcile(&mut index, &s.ws, &config);
    let mut triage = Triage::new();
    let src = sources(&index, &config);
    let disk_after = triage.refresh(&src);
    assert_eq!(triage.stats().copies_recomputed, src.len());
    // Disk signals: the same queue, reasons, dates, unknown results and all.
    assert_eq!(disk_after, disk_before);
    every_reason_opens_in_place(&mut triage, &src, &disk_after);

    // Personal signals start over: no mark, no "changed", no recent.
    let state = ensure_dir(&user_dir).unwrap();
    let (store, recreated) = SeenStore::open(&state, Limits::default()).unwrap();
    assert!(recreated.is_none());
    let all = infos(&index);
    let a_now = all.iter().find(label_a).unwrap();
    assert!(marks_of(&store, a_now).iter().all(|(_, present)| !*present));
    let personal_after = Triage::new().refresh(&personal_sources(&index, &config, &store));
    assert!(changed_reasons(&personal_after).is_empty());
    assert_eq!(rows(&personal_after), rows(&disk_after));
    let (_, nav, _) = NavigationStore::open(&state);
    assert!(nav.recents.is_empty());
    // The copy itself is still there for a recent made now (resume works, it just starts over).
    let list = index.list().unwrap();
    assert!(matches!(
        resume::locate(&recent, &list, &[s.ws.canonicalize().unwrap()]),
        Whereabouts::Available(_)
    ));

    // The specs on disk: nothing moved since the agent wrote, and from the fixture only the two
    // files it wrote differ, with exactly its bytes. The config survives too.
    let after = tree(&roots);
    assert_eq!(delta(&written, &after), Vec::<String>::new());
    assert_eq!(
        delta(&fixture, &after),
        [
            "ws/acme-notes/.specs/features/not-103-gates/gates.jsonl",
            "ws/worktrees/ledger-a/.specs/features/led-102-reconcile/tasks.md",
        ]
    );
    assert_eq!(
        after["ws/worktrees/ledger-a/.specs/features/led-102-reconcile/tasks.md"],
        format!("{RECONCILE_TASKS}- [ ] T3: c\n").into_bytes()
    );
    assert_eq!(
        after["ws/acme-notes/.specs/features/not-103-gates/gates.jsonl"],
        format!(
            "{}{}",
            gate(NEWER_TS, "fail", HEAD_NOTES),
            gate(PASS_TS, "pass", HEAD_NOTES)
        )
        .into_bytes()
    );
    assert_eq!(after["config/quire.toml"], CONFIG.as_bytes());
}

/// R4 for a divergence (A2a, A2b): two of the versions of `led-102-reconcile`, checked against
/// the disk at the moment of opening, by identity, with the queue built before the change.
#[test]
fn a_divergence_is_checked_again_before_comparing() {
    let Indexed {
        _tmp,
        scenario: s,
        config,
        index_path,
    } = indexed();
    let mut index = Index::open(&index_path).unwrap();
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    let (main, a, b) = (
        copy_of(&src, RECONCILE, LEDGER),
        copy_of(&src, RECONCILE, LEDGER_A),
        copy_of(&src, RECONCILE, LEDGER_B),
    );
    let diverged = |x: &CopyIdentity, y: &CopyIdentity| PairCheck {
        resolution: PairResolution::Diverged {
            a: x.clone(),
            b: y.clone(),
        },
        index_behind: false,
    };

    // Any two of the three versions, as the queue shows them.
    assert_eq!(check_pair(&src, &main, &b), diverged(&main, &b));
    assert_eq!(check_pair(&src, &a, &b), diverged(&a, &b));
    assert_eq!(check_pair(&src, &b, &main), diverged(&b, &main));
    // Two copies of the same version: nothing to compare.
    let c = copy_of(&src, RECONCILE, LEDGER_C);
    assert_eq!(
        check_pair(&src, &a, &c).resolution,
        PairResolution::Converged
    );
    // Never the same copy twice, never two specs.
    assert_eq!(
        check_pair(&src, &a, &a).resolution,
        PairResolution::OtherSpec
    );
    let other = copy_of(&src, BILLING, PORTAL);
    assert_eq!(
        check_pair(&src, &main, &other).resolution,
        PairResolution::OtherSpec
    );

    // ledger-b takes the content of the main checkout after the queue was built.
    let main_dir = s.dir(LEDGER, RECONCILE);
    let b_dir = s.dir(LEDGER_B, RECONCILE);
    fs::write(
        b_dir.join("spec.md"),
        fs::read(main_dir.join("spec.md")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        check_pair(&src, &main, &b),
        PairCheck {
            resolution: PairResolution::Converged,
            index_behind: true,
        }
    );
    // The other pairs still differ.
    assert_eq!(
        check_pair(&src, &a, &b).resolution,
        PairResolution::Diverged {
            a: a.clone(),
            b: b.clone()
        }
    );

    // ledger-b goes away: gone, whatever it was paired with; nothing else is picked instead.
    s.remove_copy();
    for other in [&main, &a] {
        assert_eq!(
            check_pair(&src, other, &b),
            PairCheck {
                resolution: PairResolution::Gone,
                index_behind: true,
            }
        );
    }
    // After the scan, the index no longer knows it.
    reconcile(&mut index, &s.ws, &config);
    let src = sources(&index, &config);
    assert_eq!(
        check_pair(&src, &main, &b),
        PairCheck {
            resolution: PairResolution::Gone,
            index_behind: false,
        }
    );
    assert_eq!(check_pair(&src, &main, &a), diverged(&main, &a));
}
