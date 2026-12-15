//! Every route that lists a folder of a project, against a folder that leads out of it (SKI-51,
//! ESC-01 to ESC-04). On Unix the link is a symbolic one; on Windows, a junction.

use super::{Refusal, ScopeError, folder_link, swap_hook};
use crate::config::Config;
use crate::context::{self, ContextOptions, ContextSource, ContextTarget, Locale};
use crate::error::ScanError;
use crate::git::GitResolver;
use crate::index::{Index, IndexEvent};
use crate::lint::{SkipReason, SpecInput};
use crate::preset::Preset;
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
fn esc_04_the_scan_follows_features_to_a_folder_of_the_same_project() {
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

// ---------------------------------------------------------------- special files

/// MSG-04: a named pipe in the place of `spec.md`, `tasks.md` and `gates.jsonl`. The folder is
/// still a spec, its files are known, the status and the queue say the pipes were not read, and
/// nothing waits for a writer. Windows has no named pipe in a folder.
#[cfg(unix)]
#[test]
fn msg_04_a_spec_made_of_pipes_is_still_shown_and_says_it_was_not_read() {
    use super::pipe;
    use crate::{status, triage};
    use std::collections::BTreeMap;

    const PIPES: [&str; 3] = ["gates.jsonl", "spec.md", "tasks.md"];
    const CODE: &str = "special_file";
    let t = Tree::new();
    let spec = t.spec("acme-1");
    fs::remove_file(spec.join("spec.md")).unwrap();
    PIPES.iter().for_each(|f| pipe::make(&spec.join(f)));
    let listing = scan::list(&t.work, &spec);
    assert_eq!(listing.files, PIPES);
    assert_eq!(listing.special, PIPES);

    let work = t.work.clone();
    let (known, status, read) = pipe::within(move || {
        let config = Config::default();
        let mut index = Index::open_in_memory().unwrap();
        for _ in 0..2 {
            let (paths, git) = (std::slice::from_ref(&work), &mut GitResolver::new());
            index.reconcile(paths, &config, git, |_| {}).unwrap();
        }
        let sources = triage::sources_from_index(&index, &config).unwrap();
        let source = sources.iter().find(|s| s.identity.spec == "acme-1");
        let source = source.expect("a folder whose spec.md is a pipe is still a spec");
        let known: Vec<String> = source.files.iter().map(|f| f.0.clone()).collect();
        let status = status::read(&status::StatusSource {
            dir: &source.dir,
            repo_root: &source.repo_root,
            preset: config.preset("sdd").unwrap(),
            has_tasks: true,
            has_gates: true,
        });
        (known, status, triage::load(source, vec![]).0)
    });
    assert_eq!(known, PIPES);
    let status = format!("{status:?}");
    assert_eq!(status.matches(CODE).count(), 2, "{status}");
    let queued: BTreeMap<&str, &str> = read
        .unreadable
        .iter()
        .map(|u| (u.file.as_str(), u.reason.as_str()))
        .collect();
    assert_eq!(queued, BTreeMap::from([("spec.md", CODE)]));
    for input in [format!("{:?}", read.tasks), format!("{:?}", read.gates)] {
        assert!(input.contains(CODE), "{input}");
    }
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

/// What the watcher would watch of the worktree, recursively, and what it refuses.
fn planned(t: &Tree) -> (Vec<PathBuf>, Vec<(PathBuf, Refusal)>) {
    let plan = watch::plan(std::slice::from_ref(&t.work), &Config::default());
    let recursive = plan.targets.into_iter().filter(|w| w.recursive);
    (recursive.map(|w| w.path).collect(), plan.refused)
}

#[test]
fn esc_01_esc_03_what_leads_outside_is_not_watched_and_the_plan_says_so() {
    let t = Tree::new();
    let (specs, features) = (t.work.join(".specs"), t.features());
    assert_eq!(planned(&t), (vec![specs.clone()], vec![]));
    fs::rename(&features, t.work.join("before")).unwrap();
    folder_link::make(&t.away, &features);
    assert_eq!(
        planned(&t),
        (
            vec![specs.clone()],
            vec![(features.clone(), Refusal::Outside)]
        ),
        "links not followed"
    );
    let state = watch::snapshot(&t.work);
    assert!(state.specs.is_empty() && state.refused.contains(""));

    // The whole `.specs` outside: only the root of the project is watched.
    fs::rename(&specs, t.work.join("specs-before")).unwrap();
    folder_link::make(&t.away, &specs);
    assert_eq!(planned(&t), (vec![], vec![(specs, Refusal::Outside)]));
}

/// ESC-04: `features` as a link inside the project is watched where it is.
#[test]
fn esc_04_features_linked_inside_the_project_are_watched() {
    let t = Tree::new();
    let elsewhere = t.work.join("elsewhere");
    fs::rename(t.features(), &elsewhere).unwrap();
    folder_link::make(&elsewhere, &t.features());
    assert_eq!(
        planned(&t),
        (vec![t.work.join(".specs"), elsewhere], vec![])
    );
}

/// The root of the project is a link to somewhere else by now: it is neither watched nor read.
#[test]
fn esc_01_a_root_swapped_after_the_scan_is_neither_watched_nor_read() {
    let t = Tree::new();
    let other = t.away.join("other");
    fs::create_dir_all(other.join(".specs/features/secret-1")).unwrap();
    fs::write(other.join(".specs/features/secret-1/spec.md"), "# S\n").unwrap();
    folder_link::swap(&other, &t.work);
    let plan = watch::plan(std::slice::from_ref(&t.work), &Config::default());
    assert!(plan.targets.is_empty(), "{plan:?}");
    assert_eq!(plan.refused, [(t.work.clone(), Refusal::Outside)]);
    let state = watch::snapshot(&t.work);
    assert!(state.specs.is_empty() && state.refused.contains(""));
}

/// The folder changes between the plan and the start, or in the moment the watch starts: the
/// watch is not kept, the refusal is said, and the next plan looks at it again.
#[test]
fn esc_01_esc_03_a_folder_swapped_after_the_plan_is_refused_by_the_start() {
    for level in ["", ".specs"] {
        for (poll, during) in [(false, false), (false, true), (true, false), (true, true)] {
            let t = Tree::new();
            let mut plan = watch::plan(std::slice::from_ref(&t.work), &Config::default());
            plan.targets.iter_mut().for_each(|w| w.poll = poll);
            let at = if level.is_empty() {
                t.work.clone()
            } else {
                t.work.join(level)
            };
            let hook = during.then(|| {
                let (at, away, done) = (at.clone(), t.away.clone(), Cell::new(false));
                swap_hook::install(move |path, _| {
                    if path == at && !done.replace(true) {
                        folder_link::swap(&away, &at);
                    }
                })
            });
            if !during {
                folder_link::swap(&t.away, &at);
            }
            let long = std::time::Duration::from_secs(60);
            let w = watch::SpecWatcher::start(&plan.targets, long, long, |_| {}).unwrap();
            drop(hook);
            let case = format!("{level:?} poll {poll} during {during}: {:?}", w.status);
            let refused = &w.status.refused;
            assert!(refused.contains(&(at.clone(), Refusal::Outside)), "{case}");
            assert!(
                refused.iter().all(|(p, _)| p.starts_with(&t.work)),
                "{case}"
            );
            assert!(!case.contains("away"), "{case}");
            // A swapped root takes its `.specs` along; a swapped `.specs` leaves the root.
            let left = usize::from(!level.is_empty());
            assert_eq!(w.status.native + w.status.polled, left, "{case}");
            assert_eq!(w.status.repos, left, "{case}");

            // Put back, the next plan has nothing to refuse.
            drop(w);
            remove_link(&at);
            let mut aside = at.clone().into_os_string();
            aside.push("-before");
            fs::rename(aside, &at).unwrap();
            let (again, refused) = planned(&t);
            assert_eq!(again, [t.work.join(".specs")], "{case}");
            assert!(refused.is_empty(), "{case}");
        }
    }
}

/// Removes a link to a folder, not what it leads to.
fn remove_link(at: &Path) {
    #[cfg(unix)]
    fs::remove_file(at).unwrap();
    #[cfg(windows)]
    fs::remove_dir(at).unwrap();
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

/// ESC-02: the folder is swapped after the listing the user looked at.
#[test]
fn esc_02_a_folder_swapped_after_the_listing_refuses_the_removal() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    t.swap_spec();
    let r = write::remove_orphan_temp(
        &t.work,
        &spec,
        &listed.name,
        listed.token.as_deref().unwrap(),
    );
    assert!(matches!(r, Err(WriteError::Outside)), "{r:?}");
    outside_kept(&t);
    assert!(t.work.join("before").join(TMP).exists());

    // Another folder of the same project in its place: not the one that was listed either.
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    fs::rename(&spec, t.work.join("before")).unwrap();
    folder_link::make(&t.spec("acme-2"), &spec);
    let r = write::remove_orphan_temp(
        &t.work,
        &spec,
        &listed.name,
        listed.token.as_deref().unwrap(),
    );
    assert!(matches!(r, Err(WriteError::Replaced)), "{r:?}");
    assert!(t.spec("acme-2").join(TMP).exists());
}

/// ESC-02: swapped while the removal validates the folder, and right before it removes.
#[test]
fn esc_02_a_folder_swapped_during_the_removal_leaves_the_outside_alone() {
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
        let r = write::remove_orphan_temp(
            &t.work,
            &spec,
            &listed.name,
            listed.token.as_deref().unwrap(),
        );
        drop(hook);
        assert!(t.work.join("before").exists(), "the hook ran");
        outside_kept(&t);
        if !at_the_removal {
            assert!(matches!(r, Err(WriteError::Outside)), "{r:?}");
        }
    }
}

/// ESC-02: the folder is the same and the file is another one of the same name.
#[test]
fn esc_02_a_temporary_replaced_after_the_listing_is_kept() {
    let t = Tree::new();
    let spec = t.spec("acme-1");
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    fs::rename(spec.join(TMP), spec.join("kept")).unwrap();
    fs::write(spec.join(TMP), "rest").unwrap();
    let r = write::remove_orphan_temp(
        &t.work,
        &spec,
        &listed.name,
        listed.token.as_deref().unwrap(),
    );
    assert!(matches!(r, Err(WriteError::Replaced)), "{r:?}");
    assert!(spec.join(TMP).exists());
    // Listed again, it can be removed, and only it.
    let listed = write::orphan_temps(&t.work, &spec).unwrap().remove(0);
    write::remove_orphan_temp(
        &t.work,
        &spec,
        &listed.name,
        listed.token.as_deref().unwrap(),
    )
    .unwrap();
    assert!(!spec.join(TMP).exists());
    assert!(spec.join("spec.md").exists() && spec.join("kept").exists());
    outside_kept(&t);
}

// ---------------------------------------------------------------- context (SKI-44)

/// The specs ACME-101 and ACME-102, whose only task refers to ACME-101; outside, ACME-101 has
/// another name.
fn context_tree() -> Tree {
    let t = Tree::new();
    fs::rename(t.spec("acme-1"), t.spec("acme-101-one")).unwrap();
    fs::rename(t.spec("acme-2"), t.spec("acme-102-two")).unwrap();
    fs::rename(t.away.join("acme-1"), t.away.join("acme-101-secret")).unwrap();
    let tasks = "- [ ] T1: Swap\n\n### T1: Swap\n\n**Pronto quando**: ver ACME-101\n";
    fs::write(t.spec("acme-102-two").join("tasks.md"), tasks).unwrap();
    t
}

/// The copied text of that task.
fn context_of(t: &Tree) -> String {
    context::build(
        &ContextSource {
            worktree: &t.work,
            dir: &t.spec("acme-102-two"),
            files: &["spec.md".into(), "tasks.md".into()],
            preset: &Preset::sdd(),
            repository: "acme",
            branch: Some("main"),
            places: &[],
        },
        &ContextTarget::Task { id: "T1".into() },
        &ContextOptions {
            locale: Locale::PtBr,
            absolute_path: false,
        },
    )
    .unwrap()
    .text
}

fn names_nothing_outside(text: &str) {
    assert!(text.contains("- ACME-101: não encontrada\n"), "{text}");
    assert!(!text.contains("secret") && !text.contains("away"), "{text}");
}

/// The spec a task refers to is found by the name of its folder. `features` leads outside from
/// the middle of that listing on: no name of the destination gets into the text.
#[test]
fn esc_01_ctx_07_features_swapped_during_the_context_gives_no_name() {
    let t = context_tree();
    let got = context_of(&t);
    assert!(got.contains(".specs/features/acme-101-one/\n"), "{got}");

    let (at, away) = (t.features(), t.away.clone());
    let (before, done) = (t.work.join("before"), Cell::new(false));
    let hook = swap_hook::install(move |path, _| {
        if path == at && !done.replace(true) {
            fs::rename(&at, &before).unwrap();
            folder_link::make(&away, &at);
        }
    });
    names_nothing_outside(&context_of(&t));
    drop(hook);
}

/// A spec folder that leads out of the project is not given as the place of that spec.
#[test]
fn esc_01_ctx_07_the_context_does_not_point_to_a_spec_folder_outside() {
    let t = context_tree();
    let one = t.spec("acme-101-one");
    fs::remove_dir_all(&one).unwrap();
    folder_link::make(&t.away.join("acme-101-secret"), &one);
    names_nothing_outside(&context_of(&t));
}
