//! Every route that lists a folder of a project, against a folder that leads out of it (SKI-51,
//! ESC-01 to ESC-04). On Unix the link is a symbolic one; on Windows, a junction.

use super::{Refusal, ScopeError, folder_link, swap_hook};
use crate::config::Config;
use crate::error::ScanError;
use crate::git::GitResolver;
use crate::index::{Index, IndexEvent};
use crate::lint::{SkipReason, SpecInput};
use crate::scan::{self, ScanEvent};
use crate::watch;
use crate::write::{self, WriteError};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

/// A worktree with the spec folders `acme-1` and `acme-2`, and a folder elsewhere (`away`) laid
/// out as a `features`: `acme-1` there has files of the same names plus `secret.md`.
struct Tree {
    _tmp: tempfile::TempDir,
    work: PathBuf,
    away: PathBuf,
}

const TMP: &str = ".spec.md.quire-1-1.tmp";

impl Tree {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let t = Self {
            _tmp: tmp,
            work: base.join("work"),
            away: base.join("away"),
        };
        for dir in [t.spec("acme-1"), t.spec("acme-2"), t.away.join("acme-1")] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("spec.md"), "# ACME\n").unwrap();
            fs::write(dir.join(TMP), "rest").unwrap();
        }
        fs::write(t.away.join("acme-1/secret.md"), "# Secret\n").unwrap();
        t
    }

    fn features(&self) -> PathBuf {
        self.work.join(".specs").join("features")
    }

    fn spec(&self, name: &str) -> PathBuf {
        self.features().join(name)
    }

    /// The spec folder `acme-1` becomes a link to the one outside.
    fn swap_spec(&self) {
        // Moved out of `features`, so what it held is not found under another name.
        let spec = self.spec("acme-1");
        fs::rename(&spec, self.work.join("before")).unwrap();
        folder_link::make(&self.away.join("acme-1"), &spec);
    }

    /// Does [`Tree::swap_spec`] the first time a folder `acme-1` is about to be used.
    fn swap_spec_on_use(&self) -> swap_hook::Installed {
        let (spec, away) = (self.spec("acme-1"), self.away.join("acme-1"));
        let (before, done) = (self.work.join("before"), Cell::new(false));
        swap_hook::install(move |path, _| {
            if path.ends_with("acme-1") && !done.replace(true) {
                fs::rename(&spec, &before).unwrap();
                folder_link::make(&away, &spec);
            }
        })
    }

    /// What the scan of the worktree finds, on this thread: folders, and paths refused.
    fn scanned(&self) -> (Vec<String>, Vec<(PathBuf, ScanError)>) {
        let (mut found, mut refused) = (vec![], vec![]);
        for event in scan::specs_in(&self.work, &scan::generic_filter) {
            match event {
                ScanEvent::Found(d) => found.push(d.folder),
                ScanEvent::PathError { path, error } => refused.push((path, error)),
            }
        }
        (found, refused)
    }
}

fn refused(path: &Path, why: Refusal) -> ScanError {
    ScanError::Refused {
        path: path.to_path_buf(),
        why,
    }
}

// ---------------------------------------------------------------- scan

#[test]
fn esc_01_esc_03_the_scan_reports_a_spec_folder_that_leads_outside_by_its_own_path() {
    let t = Tree::new();
    t.swap_spec();
    let spec = t.spec("acme-1");
    let (found, errors) = t.scanned();
    assert_eq!(found, ["acme-2"]);
    assert_eq!(errors, [(spec.clone(), refused(&spec, Refusal::Outside))]);
    let text = errors[0].1.to_string();
    assert!(!text.contains("away") && !text.contains("secret"), "{text}");
}

#[test]
fn esc_01_the_scan_refuses_features_and_specs_that_lead_outside() {
    for level in [".specs/features", ".specs"] {
        let t = Tree::new();
        let at = t.work.join(level);
        fs::rename(&at, t.work.join("before")).unwrap();
        folder_link::make(&t.away, &at);
        let (found, errors) = t.scanned();
        assert!(found.is_empty(), "{level}: {found:?}");
        assert_eq!(errors.len(), 1, "{level}");
        assert!(errors[0].0.ends_with(level));
        assert_eq!(errors[0].1.code(), "folder_outside");
    }
}

#[test]
fn esc_01_the_scan_follows_features_to_a_folder_of_the_same_project() {
    let t = Tree::new();
    fs::rename(t.features(), t.work.join("elsewhere")).unwrap();
    folder_link::make(&t.work.join("elsewhere"), &t.features());
    let (found, errors) = t.scanned();
    assert_eq!(found, ["acme-1", "acme-2"]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn esc_01_a_folder_swapped_during_the_scan_is_refused() {
    let t = Tree::new();
    let hook = t.swap_spec_on_use();
    let (found, errors) = t.scanned();
    drop(hook);
    assert_eq!(found, ["acme-2"]);
    let spec = t.spec("acme-1");
    assert_eq!(errors, [(spec.clone(), refused(&spec, Refusal::Outside))]);
}

#[test]
fn esc_01_the_files_of_a_spec_folder_that_leads_outside_are_not_listed() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let outside = scan::Listing {
        refused: Some(refused(&spec, Refusal::Outside)),
        ..Default::default()
    };
    let hook = t.swap_spec_on_use();
    assert_eq!(scan::list(&t.work, &spec), outside, "swapped meanwhile");
    drop(hook);
    assert_eq!(scan::list(&t.work, &spec), outside);
    // A folder that is not there is empty, not refused.
    let missing = scan::list(&t.work, &t.spec("acme-3"));
    assert_eq!(missing, scan::Listing::default());
}

// ---------------------------------------------------------------- index

/// The folder is fine when the scan lists it and leads out of the project when the index
/// measures it: nothing of it is stored.
#[test]
fn esc_01_a_folder_swapped_before_it_is_indexed_is_not_indexed() {
    let t = Tree::new();
    // The scan walks on other threads, so the hook of this one runs only for the index.
    let hook = t.swap_spec_on_use();
    let mut index = Index::open_in_memory().unwrap();
    let mut errors = vec![];
    let report = index
        .reconcile(
            std::slice::from_ref(&t.work),
            &Config::default(),
            &mut GitResolver::new(),
            |e| {
                if let IndexEvent::PathError { path, error } = e {
                    errors.push((path, error));
                }
            },
        )
        .unwrap();
    drop(hook);
    assert_eq!((report.found, report.path_errors), (2, 1));
    let spec = t.spec("acme-1");
    assert_eq!(errors, [(spec.clone(), refused(&spec, Refusal::Outside))]);
    let specs: Vec<String> = index
        .list()
        .unwrap()
        .into_iter()
        .flat_map(|p| p.specs.into_iter().map(|s| s.folder))
        .collect();
    assert_eq!(specs, ["acme-2"]);
}

// ---------------------------------------------------------------- lint

#[test]
fn esc_01_esc_03_the_lint_of_a_folder_that_leads_outside_says_so_and_names_nothing() {
    for during in [false, true] {
        let t = Tree::new();
        let hook = during.then(|| t.swap_spec_on_use());
        if !during {
            t.swap_spec();
        }
        let spec = t.spec("acme-1");
        let input = SpecInput::read(&spec, &t.work);
        drop(hook);
        assert!(input.files.is_empty());
        assert!(input.is_incomplete(), "LNT-07: never clean");
        assert_eq!(input.skipped.len(), 1, "{:?}", input.skipped);
        assert_eq!(input.skipped[0].path, spec);
        assert_eq!(
            input.skipped[0].reason,
            SkipReason::Refused(Refusal::Outside)
        );
    }
}

// ---------------------------------------------------------------- watcher

#[test]
fn esc_01_the_watcher_knows_nothing_of_a_folder_that_leads_outside() {
    let t = Tree::new();
    let before = watch::snapshot(&t.work);
    assert_eq!(before.specs.len(), 2);

    let hook = t.swap_spec_on_use();
    let during = watch::snapshot(&t.work);
    drop(hook);
    let after = watch::snapshot(&t.work);
    for state in [&during, &after] {
        assert_eq!(state.specs.keys().collect::<Vec<_>>(), ["acme-2"]);
        assert_eq!(state.refused.iter().collect::<Vec<_>>(), ["acme-1"]);
    }
    // Reported once, as a change of the list; a change outside is no event.
    assert!(!watch::diff(&t.work, &before, &during).is_empty());
    fs::write(t.away.join("acme-1/secret.md"), "# Secret, longer\n").unwrap();
    fs::write(t.away.join("acme-1/new.md"), "# New\n").unwrap();
    assert!(watch::diff(&t.work, &after, &watch::snapshot(&t.work)).is_empty());
}

#[test]
fn esc_01_features_that_lead_outside_are_neither_watched_nor_read() {
    let t = Tree::new();
    let recursive = || -> Vec<PathBuf> {
        watch::plan(std::slice::from_ref(&t.work), &Config::default())
            .into_iter()
            .filter(|w| w.recursive)
            .map(|w| w.path)
            .collect()
    };
    assert_eq!(recursive(), [t.work.join(".specs")]);
    fs::rename(t.features(), t.work.join("before")).unwrap();
    folder_link::make(&t.away, &t.features());
    assert_eq!(recursive(), [t.work.join(".specs")], "links not followed");
    let state = watch::snapshot(&t.work);
    assert!(state.specs.is_empty() && state.refused.contains(""));

    // The whole `.specs` outside: only the root of the project is watched.
    fs::rename(t.work.join(".specs"), t.work.join("specs-before")).unwrap();
    folder_link::make(&t.away, &t.work.join(".specs"));
    assert!(recursive().is_empty());
}

// ---------------------------------------------------------------- temporaries of a save

fn outside_kept(t: &Tree) {
    for name in [TMP, "spec.md", "secret.md"] {
        assert!(t.away.join("acme-1").join(name).exists(), "{name}");
    }
}

#[test]
fn esc_02_temporaries_of_a_folder_that_leads_outside_are_not_listed() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    assert_eq!(write::orphan_temps(&t.work, &spec).unwrap()[0].name, TMP);
    let hook = t.swap_spec_on_use();
    let during = write::orphan_temps(&t.work, &spec);
    drop(hook);
    for r in [during, write::orphan_temps(&t.work, &spec)] {
        assert!(matches!(r, Err(ScopeError::Outside)), "{r:?}");
    }
}

/// ESC-04: the folder is swapped after the listing the user looked at.
#[test]
fn esc_04_a_folder_swapped_after_the_listing_refuses_the_removal() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    t.swap_spec();
    let r = write::remove_orphan_temp(&t.work, &spec, &listed.name, &listed.token);
    assert!(matches!(r, Err(WriteError::Outside)), "{r:?}");
    outside_kept(&t);
    assert!(t.work.join("before").join(TMP).exists());

    // Another folder of the same project in its place: not the one that was listed either.
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    fs::rename(&spec, t.work.join("before")).unwrap();
    folder_link::make(&t.spec("acme-2"), &spec);
    let r = write::remove_orphan_temp(&t.work, &spec, &listed.name, &listed.token);
    assert!(matches!(r, Err(WriteError::Replaced)), "{r:?}");
    assert!(t.spec("acme-2").join(TMP).exists());
}

/// ESC-04: swapped while the removal validates the folder, and right before it removes.
#[test]
fn esc_04_a_folder_swapped_during_the_removal_leaves_the_outside_alone() {
    for at_the_removal in [false, true] {
        let t = Tree::new();
        let spec = t.spec("acme-1");
        let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
        let (from, away) = (spec.clone(), t.away.join("acme-1"));
        let (before, done) = (t.work.join("before"), Cell::new(false));
        let hook = swap_hook::install(move |path, _| {
            let point = if at_the_removal { TMP } else { "acme-1" };
            if path.ends_with(point) && !done.replace(true) {
                fs::rename(&from, &before).unwrap();
                folder_link::make(&away, &from);
            }
        });
        let r = write::remove_orphan_temp(&t.work, &spec, &listed.name, &listed.token);
        drop(hook);
        assert!(t.work.join("before").exists(), "the hook ran");
        outside_kept(&t);
        if !at_the_removal {
            assert!(matches!(r, Err(WriteError::Outside)), "{r:?}");
        }
    }
}

/// ESC-04: the folder is the same and the file is another one of the same name.
#[test]
fn esc_04_a_temporary_replaced_after_the_listing_is_kept() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    fs::rename(spec.join(TMP), spec.join("kept")).unwrap();
    fs::write(spec.join(TMP), "rest").unwrap();
    let r = write::remove_orphan_temp(&t.work, &spec, &listed.name, &listed.token);
    assert!(matches!(r, Err(WriteError::Replaced)), "{r:?}");
    assert!(spec.join(TMP).exists());
    // Listed again, it can be removed, and only it.
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    write::remove_orphan_temp(&t.work, &spec, &listed.name, &listed.token).unwrap();
    assert!(!spec.join(TMP).exists());
    assert!(spec.join("spec.md").exists() && spec.join("kept").exists());
    outside_kept(&t);
}
