//! "database is locked" (T30): another connection holding the index or the local state for a
//! moment must make the app wait, not fail the scan or throw the cache away.

#![allow(clippy::unwrap_used)] // test-only crate

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use quire_core::git::GitResolver;
use quire_core::index::Index;
use quire_core::userstate::{self, Limits, SeenStore};
use quire_core::{Config, IndexError};
use rusqlite::Connection;

/// How long the other connection keeps its lock: far below the busy timeout.
const HOLD: Duration = Duration::from_millis(400);

/// Another connection (another Quire process, an external tool) takes `begin` on `db` and
/// keeps it for [`HOLD`]. Returns once the lock is held; join the handle to wait for its end.
fn hold_lock(db: &Path, pragmas: &'static str, begin: &'static str) -> thread::JoinHandle<()> {
    let db = db.to_path_buf();
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(pragmas).unwrap();
        conn.execute_batch(begin).unwrap();
        tx.send(()).unwrap();
        thread::sleep(HOLD);
        conn.execute_batch("COMMIT").unwrap();
    });
    rx.recv().unwrap();
    handle
}

fn reconcile(index: &mut Index, paths: &[PathBuf], config: &Config) -> Result<(), IndexError> {
    index
        .reconcile(paths, config, &mut GitResolver::new(), |_| {})
        .map(|_| ())
}

/// The scan used to fail at once here, with a 5 s busy timeout set: its transaction read
/// before it asked for the write lock.
#[test]
fn a_scan_waits_for_another_writer_instead_of_failing() {
    let fx = common::Fixtures::new();
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("index.sqlite");
    let config = Config::default();
    let paths = [fx.projects()];
    reconcile(&mut Index::open(&db).unwrap(), &paths, &config).unwrap();

    let mut index = Index::open(&db).unwrap();
    let other = hold_lock(&db, "", "BEGIN IMMEDIATE");
    let result = reconcile(&mut index, &paths, &config);
    other.join().unwrap();
    assert_eq!(result, Ok(()));
    assert!(!index.list().unwrap().is_empty());
}

/// Two Quire processes scanning one cache (failed in 4 of 5 runs before the fix).
#[test]
fn two_scans_on_one_cache_both_finish() {
    let fx = common::Fixtures::new();
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("index.sqlite");
    let paths = vec![fx.projects()];
    reconcile(&mut Index::open(&db).unwrap(), &paths, &Config::default()).unwrap();

    let workers: Vec<_> = (0..2)
        .map(|_| {
            let (db, paths) = (db.clone(), paths.clone());
            thread::spawn(move || {
                let mut index = Index::open(&db).unwrap();
                (0..8)
                    .map(|_| reconcile(&mut index, &paths, &Config::default()))
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for worker in workers {
        for result in worker.join().unwrap() {
            assert_eq!(result, Ok(()));
        }
    }
}

/// Guard: opening waits for the lock (rusqlite already sets a busy timeout on open).
#[test]
fn opening_a_cache_held_by_another_connection_keeps_it() {
    let fx = common::Fixtures::new();
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("index.sqlite");
    reconcile(
        &mut Index::open(&db).unwrap(),
        &[fx.projects()],
        &Config::default(),
    )
    .unwrap();

    // A connection in exclusive locking mode keeps readers out until it commits.
    let other = hold_lock(
        &db,
        "PRAGMA locking_mode = EXCLUSIVE;",
        "BEGIN EXCLUSIVE; UPDATE projects SET name = name;",
    );
    let opened = Index::open(&db);
    other.join().unwrap();
    assert!(!opened.unwrap().list().unwrap().is_empty());
    assert!(!Index::open(&db).unwrap().list().unwrap().is_empty());
}

/// Past the timeout the cache is reported busy, with its own code, and left as it was (it
/// used to be deleted and rebuilt empty under the connection holding it).
#[test]
fn a_cache_locked_past_the_timeout_is_busy_and_kept() {
    let fx = common::Fixtures::new();
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("index.sqlite");
    reconcile(
        &mut Index::open(&db).unwrap(),
        &[fx.projects()],
        &Config::default(),
    )
    .unwrap();
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; UPDATE projects SET name = name;",
    )
    .unwrap();
    let busy = Index::open_with_timeout(&db, Duration::from_millis(50)).unwrap_err();
    assert!(matches!(busy, IndexError::Busy(_)), "{busy:?}");
    assert_eq!(busy.code(), "index_busy");
    assert_eq!(busy.to_string(), "index busy: database is locked");
    conn.execute_batch("COMMIT").unwrap();
    drop(conn);
    assert!(!Index::open(&db).unwrap().list().unwrap().is_empty());
    assert_eq!(IndexError::Sqlite("disk I/O error".into()).code(), "index");
}

/// Guard: the local state store (A3a) waits too, so a lock is not taken for damage and the
/// marks are not started over.
#[test]
fn opening_the_local_state_while_it_is_written_keeps_the_marks() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("user-state");
    let dir = userstate::ensure_dir(&dir).unwrap();
    {
        let (mut store, _) = SeenStore::open(&dir, Limits::default()).unwrap();
        store.mark("acme/a/spec.md", "h1", Some("# A"), 1).unwrap();
    }
    // Another Quire process (a second launch, before it hands over) writing a mark.
    let other = hold_lock(&dir.join("seen.sqlite"), "", "BEGIN EXCLUSIVE");
    let (store, recreated) = SeenStore::open(&dir, Limits::default()).unwrap();
    other.join().unwrap();
    assert_eq!(recreated, None);
    assert_eq!(store.get("acme/a/spec.md").unwrap().unwrap().hash, "h1");
}

/// A database that stays locked is not a damaged one: the state is off, and everything the store
/// holds is there at the next start (WIN-03).
#[test]
fn a_local_state_locked_for_too_long_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = userstate::ensure_dir(&tmp.path().join("user-state")).unwrap();
    let (mut store, _) = SeenStore::open(&dir, Limits::default()).unwrap();
    store.mark("acme/a/spec.md", "h1", Some("# A"), 1).unwrap();
    drop(store);
    let other = rusqlite::Connection::open(dir.join("seen.sqlite")).unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let err = SeenStore::open(&dir, Limits::default())
        .map(|_| ())
        .unwrap_err();
    assert_eq!(err.code(), "user_state_failed");
    drop(other);
    let (store, recreated) = SeenStore::open(&dir, Limits::default()).unwrap();
    assert_eq!(recreated, None);
    assert_eq!(store.get("acme/a/spec.md").unwrap().unwrap().hash, "h1");
}
