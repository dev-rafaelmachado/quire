//! A3c over a real index of 300 synthetic specs (TEC-10, CHG-07): the incrementality counters
//! run in CI; the latencies are measured by the ignored test and only printed.
//!
//! ```sh
//! cargo test -p quire-core --release --test changes -- --ignored --nocapture
//! ```
#![allow(clippy::unwrap_used)] // test-only crate

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use quire_core::Config;
use quire_core::git::GitResolver;
use quire_core::index::{Index, InstanceInfo};
use quire_core::userstate::reading::{self, Disk};
use quire_core::userstate::{
    ChangeTracker, DiffSource, Limits, Reading, SeenKey, SeenStore, ensure_dir,
};

/// 10 repositories × 30 specs, each with three Markdown files and a JSONL (excluded).
fn synthetic_workspace(root: &Path) {
    for r in 0..10 {
        for s in 0..30 {
            let dir = root.join(format!(
                "repo-{r:02}/.specs/features/syn-{r}{s:02}-spec-{s}"
            ));
            fs::create_dir_all(&dir).unwrap();
            let body = "Parágrafo sintético de requisitos.\n".repeat(40);
            fs::write(
                dir.join("spec.md"),
                format!("# SYN-{r}{s:02} — Spec {s}\n\n**Status:** Em andamento\n\n{body}"),
            )
            .unwrap();
            fs::write(
                dir.join("tasks.md"),
                "### Fase 1: A\n- [x] T1: a\n- [ ] T2: b\n",
            )
            .unwrap();
            fs::write(dir.join("summary.md"), "# Resumo\n").unwrap();
            fs::write(dir.join("gates.jsonl"), "{\"status\":\"pass\"}\n").unwrap();
        }
    }
}

struct Bench {
    _tmp: tempfile::TempDir,
    ws: PathBuf,
    db: PathBuf,
    store: SeenStore,
}

fn reconcile(db: &Path, ws: &Path) {
    let mut index = Index::open(db).unwrap();
    index
        .reconcile(
            &[ws.to_path_buf()],
            &Config::default(),
            &mut GitResolver::new(),
            |_| {},
        )
        .unwrap();
}

/// Every instance as the app reads it: the index opened, its list, then each instance.
fn instances(db: &Path) -> Vec<InstanceInfo> {
    let index = Index::open(db).unwrap();
    let ids: Vec<i64> = index
        .list()
        .unwrap()
        .iter()
        .flat_map(|p| &p.specs)
        .flat_map(|s| &s.instances)
        .map(|i| i.id)
        .collect();
    ids.iter()
        .filter_map(|id| index.instance_info(*id).unwrap())
        .collect()
}

/// The workspace indexed, every Markdown file marked as seen at its version on disk.
fn bench() -> Bench {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let ws = root.join("ws");
    synthetic_workspace(&ws);
    let db = root.join("cache/index.sqlite");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    reconcile(&db, &ws);
    let dir = root.join("cache/user-state");
    let dir = ensure_dir(&dir).unwrap();
    let (mut store, _) = SeenStore::open(&dir, Limits::default()).unwrap();
    let infos = instances(&db);
    assert_eq!(infos.len(), 300);
    let mut marks = vec![];
    for i in &infos {
        for (name, _, _) in i.files.iter().filter(|f| reading::eligible(&f.0)) {
            let bytes = fs::read(i.path.join(name)).unwrap();
            marks.push((
                SeenKey::new(&i.repo_root, &i.path, name).identity(),
                reading::fingerprint(&bytes),
            ));
        }
    }
    let refs: Vec<(&str, &str)> = marks
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    store.mark_first_seen(&refs, 1).unwrap();
    Bench {
        _tmp: tmp,
        ws,
        db,
        store,
    }
}

fn first_spec(ws: &Path) -> PathBuf {
    ws.join("repo-03/.specs/features/syn-307-spec-7")
}

#[test]
fn chg_07_three_hundred_specs_recompute_only_what_moved() {
    let b = bench();
    let mut t = ChangeTracker::new();
    let first = t.scan(&b.store, &instances(&b.db)).unwrap();
    assert!(first.iter().all(|c| !c.changed()));
    let cold = t.take_stats();
    assert_eq!(
        (cold.copies, cold.files_checked, cold.files_hashed),
        (300, 900, 900)
    );

    // The index reopened, nothing moved: no file is read again.
    t.scan(&b.store, &instances(&b.db)).unwrap();
    let warm = t.take_stats();
    assert_eq!((warm.files_checked, warm.files_hashed), (900, 0));

    // One file written (not committed: there is no git here) and the index reconciled.
    let dir = first_spec(&b.ws);
    let path = dir.join("tasks.md");
    fs::write(
        &path,
        "### Fase 1: A\n- [x] T1: a\n- [x] T2: b\n- [ ] T3: c\n",
    )
    .unwrap();
    reconcile(&b.db, &b.ws);
    let after = t.scan(&b.store, &instances(&b.db)).unwrap();
    assert_eq!(t.take_stats().files_hashed, 1);
    let changed: Vec<_> = after.iter().filter(|c| c.changed()).collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].names(), ["tasks.md"]);
    assert!(changed[0].changed_at().is_some());
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Median and p95 of `n` runs after one warm-up run that is discarded.
fn measure(n: usize, mut run: impl FnMut() -> Duration) -> (f64, f64) {
    run();
    let mut v: Vec<f64> = (0..n).map(|_| ms(run())).collect();
    v.sort_by(f64::total_cmp);
    let p95 = v[((n as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1)];
    (v[n / 2], p95)
}

#[test]
#[ignore = "latency of A3c, printed only (TEC-10); run with --release --ignored --nocapture"]
fn tec_10_latency_of_changed_and_of_a_large_diff() {
    let b = bench();
    const N: usize = 20;
    let mut t = ChangeTracker::new();
    t.scan(&b.store, &instances(&b.db)).unwrap();
    t.take_stats();

    // Index open → `changed` of 300 specs, tracker warm (the app keeps it), nothing moved.
    let warm = measure(N, || {
        let t0 = Instant::now();
        let out = t.scan(&b.store, &instances(&b.db)).unwrap();
        assert_eq!(out.len(), 300);
        t0.elapsed()
    });
    assert_eq!(t.take_stats().files_hashed, 0);

    // The same with nothing known (first computation of the session): every file hashed.
    let cold = measure(N, || {
        t.clear();
        let t0 = Instant::now();
        t.scan(&b.store, &instances(&b.db)).unwrap();
        t0.elapsed()
    });
    let hashed = t.take_stats().files_hashed;

    // One copy changed: the scan after the index caught up.
    let dir = first_spec(&b.ws);
    let mut k = 0;
    let one = measure(N, || {
        k += 1;
        fs::write(dir.join("summary.md"), format!("# Resumo\n\nEdição {k}.\n")).unwrap();
        reconcile(&b.db, &b.ws);
        let t0 = Instant::now();
        t.scan(&b.store, &instances(&b.db)).unwrap();
        t0.elapsed()
    });
    let one_hashed = t.take_stats().files_hashed;

    // Large spec: a 2 MB file seen, then changed; "Ver o que mudou" gets both texts.
    let mut store = b.store;
    let big_dir = dir.clone();
    let line = "Linha sintética de uma spec grande, com texto bastante para encher.\n";
    let v1 = line.repeat((2 * 1024 * 1024 - 64) / line.len());
    let v2 = format!("{v1}Uma linha nova no fim.\n");
    assert!(v1.len() <= 2 * 1024 * 1024 && v2.len() <= 2 * 1024 * 1024 + 64);
    let infos = instances(&b.db);
    let info = infos.iter().find(|i| i.path == big_dir).unwrap();
    let key = SeenKey::new(&info.repo_root, &info.path, "spec.md");
    store
        .mark(
            &key.identity(),
            &reading::fingerprint(v1.as_bytes()),
            Some(&v1),
            2,
        )
        .unwrap();
    fs::write(big_dir.join("spec.md"), &v2).unwrap();
    let reading = Reading::new();
    let large = measure(N, || {
        let t0 = Instant::now();
        let bytes = quire_core::scope::read(&info.repo_root, &big_dir.join("spec.md")).unwrap();
        let src = quire_core::userstate::changes::diff_source(
            &reading,
            &store,
            &key,
            &Disk::Bytes(bytes),
        )
        .unwrap();
        assert!(matches!(src, DiffSource::Ready { .. }));
        t0.elapsed()
    });

    let runs = N + 1;
    eprintln!(
        "TEC-10 A3c, 300 specs / 900 Markdown files, {N} runs after a warm-up:\n  \
         changed, tracker warm, nothing moved: median {:.1} ms, p95 {:.1} ms (files_hashed 0)\n  \
         changed, tracker cold: median {:.1} ms, p95 {:.1} ms (files_hashed {hashed} over {runs} runs with the warm-up)\n  \
         changed after one file moved: median {:.1} ms, p95 {:.1} ms (files_hashed {one_hashed} over {runs} runs with the warm-up)\n  \
         diff source of a 2 MB spec (base from seen.sqlite + disk read): median {:.1} ms, p95 {:.1} ms",
        warm.0, warm.1, cold.0, cold.1, one.0, one.1, large.0, large.1
    );
}
