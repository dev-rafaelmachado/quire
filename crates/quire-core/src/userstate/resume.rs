//! "Retomar de onde parei" (A2c): the recent specs of `navigation.json` kept by identity (R3)
//! and found again in the index, whatever its row numbers are now (RES-03).
//!
//! A recent is found in one of three ways: its copy is in the index (`Available`); its copy is
//! gone but it was in scope (`Gone`, RES-04), with the other copies of the same spec in the same
//! project as alternatives the reader may choose, never opened for them; or it lies outside
//! every scan path now (`Hidden`, RES-05), not shown until its root comes back.

use std::path::{Path, PathBuf};

use crate::index::{InstanceSummary, ProjectSummary, SpecSummary};

use super::navigation::Recent;

/// Most recents kept in the file; the home screen shows the first `recents` of the config.
pub const RECENTS_KEPT: usize = 20;

/// Puts `next` first, keeping one entry per spec (the copy and tab last opened). Whether the
/// list changed: the same copy and tab already first is not written again.
pub fn visit(recents: &mut Vec<Recent>, next: Recent) -> bool {
    if recents
        .first()
        .is_some_and(|r| same_spec(r, &next) && r.copy == next.copy && r.file == next.file)
    {
        return false;
    }
    recents.retain(|r| !same_spec(r, &next));
    recents.insert(0, next);
    recents.truncate(RECENTS_KEPT);
    true
}

/// Removes the recent of a spec ("Remover dos recentes"); whether one was there.
pub fn remove(recents: &mut Vec<Recent>, project: &str, spec: &str) -> bool {
    let before = recents.len();
    recents.retain(|r| !(r.project == project && r.spec == spec));
    recents.len() != before
}

fn same_spec(a: &Recent, b: &Recent) -> bool {
    a.project == b.project && a.spec == b.spec
}

/// The recent for the instance `instance_id` of the index, with its identity (R3).
pub fn recent_for(
    list: &[ProjectSummary],
    instance_id: i64,
    file: Option<String>,
    at: i64,
) -> Option<Recent> {
    list.iter().find_map(|p| {
        p.specs.iter().find_map(|s| {
            s.instances
                .iter()
                .find(|i| i.id == instance_id)
                .map(|i| Recent {
                    project: p.key.to_string_lossy().into_owned(),
                    spec: s.folder.clone(),
                    copy: i.path.to_string_lossy().into_owned(),
                    file: file.clone(),
                    at,
                })
        })
    })
}

/// A copy of the index, with its spec and project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found<'a> {
    pub project: &'a ProjectSummary,
    pub spec: &'a SpecSummary,
    pub instance: &'a InstanceSummary,
}

/// Where a recent is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whereabouts<'a> {
    /// Its copy is in the index.
    Available(Found<'a>),
    /// Its copy is no longer there (RES-04). `alternatives` are the other copies of the same
    /// spec in the same project, offered to the reader and never opened for them; `project` is
    /// the project when it is still indexed.
    Gone {
        project: Option<&'a ProjectSummary>,
        alternatives: Vec<Found<'a>>,
    },
    /// Outside every scan path (its root was removed, RES-05): not shown.
    Hidden,
}

/// Finds `recent` in `list`. `roots` are the scan paths, canonical when they exist.
pub fn locate<'a>(
    recent: &Recent,
    list: &'a [ProjectSummary],
    roots: &[PathBuf],
) -> Whereabouts<'a> {
    let project = list
        .iter()
        .find(|p| p.key.to_string_lossy() == recent.project);
    let in_scope = |path: &Path| roots.iter().any(|r| path.starts_with(r));
    let project_in_scope = project.is_some_and(|p| {
        p.specs
            .iter()
            .flat_map(|s| &s.instances)
            .any(|i| in_scope(&i.path))
    });
    if !in_scope(Path::new(&recent.copy)) && !project_in_scope {
        return Whereabouts::Hidden;
    }
    let Some(project) = project else {
        return Whereabouts::Gone {
            project: None,
            alternatives: Vec::new(),
        };
    };
    let Some(spec) = project.specs.iter().find(|s| s.folder == recent.spec) else {
        return Whereabouts::Gone {
            project: Some(project),
            alternatives: Vec::new(),
        };
    };
    let found = |instance| Found {
        project,
        spec,
        instance,
    };
    match spec
        .instances
        .iter()
        .find(|i| i.path.to_string_lossy() == recent.copy)
    {
        Some(i) => Whereabouts::Available(found(i)),
        None => Whereabouts::Gone {
            project: Some(project),
            alternatives: spec.instances.iter().map(found).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::InstanceKind;

    const ROOT: &str = "/home/dev/acme";

    fn instance(id: i64, path: &str, branch: &str) -> InstanceSummary {
        InstanceSummary {
            id,
            path: PathBuf::from(path),
            repo_root: PathBuf::from(ROOT),
            branch: Some(branch.into()),
            kind: InstanceKind::Worktree,
            mtime_ms: None,
            same_as_default: false,
            content_hash: String::new(),
            title: None,
            status: None,
            issue_url: None,
            progress: None,
        }
    }

    /// acme_billing with one spec in `main` and in a worktree; `base` shifts every row id, as a
    /// rebuilt index would.
    fn list(base: i64) -> Vec<ProjectSummary> {
        vec![ProjectSummary {
            id: base + 1,
            key: PathBuf::from(format!("{ROOT}/acme_billing/.git")),
            name: "acme_billing".into(),
            alias: None,
            preset: "generic".into(),
            suggested_preset: None,
            git_warning: None,
            specs: vec![SpecSummary {
                id: base + 10,
                folder: "acme-101-invoice-retry".into(),
                issue_key: None,
                instances: vec![
                    instance(
                        base + 100,
                        &format!("{ROOT}/acme_billing/.specs/features/acme-101-invoice-retry"),
                        "main",
                    ),
                    instance(
                        base + 101,
                        &format!(
                            "{ROOT}/acme_billing-wt/retry/.specs/features/acme-101-invoice-retry"
                        ),
                        "feat/retry",
                    ),
                ],
                default_index: 0,
                versions_badge: None,
            }],
        }]
    }

    fn roots() -> Vec<PathBuf> {
        vec![PathBuf::from(ROOT)]
    }

    fn recent(spec: &str, copy: &str, at: i64) -> Recent {
        Recent {
            project: format!("{ROOT}/acme_billing/.git"),
            spec: spec.into(),
            copy: copy.into(),
            file: None,
            at,
        }
    }

    #[test]
    fn a_visit_goes_first_once_per_spec_and_the_list_is_bounded() {
        let mut r = Vec::new();
        assert!(visit(&mut r, recent("a", "/x/a", 1)));
        assert!(visit(&mut r, recent("b", "/x/b", 2)));
        // The same spec in another copy replaces its entry and goes first.
        assert!(visit(&mut r, recent("a", "/y/a", 3)));
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].copy.as_str(), r[1].spec.as_str()), ("/y/a", "b"));
        // Nothing moved: nothing to write.
        assert!(!visit(&mut r, recent("a", "/y/a", 4)));
        let mut tab = recent("a", "/y/a", 5);
        tab.file = Some("tasks.md".into());
        assert!(visit(&mut r, tab));
        for n in 0..30 {
            visit(&mut r, recent(&format!("s{n}"), "/x", n));
        }
        assert_eq!(r.len(), RECENTS_KEPT);
        assert_eq!(r[0].spec, "s29");
        assert!(remove(&mut r, &format!("{ROOT}/acme_billing/.git"), "s29"));
        assert!(!remove(&mut r, "acme_nowhere", "s29"));
        assert_eq!(r[0].spec, "s28");
    }

    #[test]
    fn res_03_a_recent_is_found_by_identity_after_the_rows_change() {
        let before = list(0);
        let worktree = recent_for(&before, 101, Some("tasks.md".into()), 7).unwrap();
        assert_eq!(worktree.spec, "acme-101-invoice-retry");
        assert_eq!(worktree.file.as_deref(), Some("tasks.md"));
        assert!(worktree.copy.contains("acme_billing-wt/retry"));
        // Rebuilt: every id moved; the identity finds the same copy under its new id.
        let after = list(5000);
        match locate(&worktree, &after, &roots()) {
            Whereabouts::Available(f) => {
                assert_eq!(f.instance.id, 5101);
                assert_eq!(f.spec.id, 5010);
                assert_eq!(f.instance.branch.as_deref(), Some("feat/retry"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(recent_for(&after, 101, None, 0), None);
    }

    #[test]
    fn res_04_a_gone_copy_offers_the_other_copies_of_the_same_spec_only() {
        let mut gone = recent_for(&list(0), 101, None, 7).unwrap();
        gone.copy = format!("{ROOT}/acme_billing-wt/old/.specs/features/acme-101-invoice-retry");
        let list = list(0);
        match locate(&gone, &list, &roots()) {
            Whereabouts::Gone {
                project,
                alternatives,
            } => {
                assert_eq!(project.map(|p| p.name.as_str()), Some("acme_billing"));
                let ids: Vec<i64> = alternatives.iter().map(|f| f.instance.id).collect();
                assert_eq!(ids, [100, 101]);
                assert!(
                    alternatives
                        .iter()
                        .all(|f| f.spec.folder == "acme-101-invoice-retry")
                );
            }
            other => panic!("{other:?}"),
        }
        // A spec folder no longer there: not available, and nothing else is offered.
        let renamed = recent("acme-999-gone", &format!("{ROOT}/acme_billing/x"), 1);
        assert_eq!(
            locate(&renamed, &list, &roots()),
            Whereabouts::Gone {
                project: Some(&list[0]),
                alternatives: vec![]
            }
        );
        // A project no longer indexed, still in scope: not available, no alternative.
        let mut other = renamed.clone();
        other.project = format!("{ROOT}/acme_portal/.git");
        assert_eq!(
            locate(&other, &list, &roots()),
            Whereabouts::Gone {
                project: None,
                alternatives: vec![]
            }
        );
    }

    #[test]
    fn res_05_a_recent_outside_every_scan_path_is_hidden() {
        let list = list(0);
        let r = recent_for(&list, 100, None, 7).unwrap();
        // Root removed, index not yet rescanned: hidden all the same.
        assert_eq!(locate(&r, &list, &[]), Whereabouts::Hidden);
        assert_eq!(
            locate(&r, &list, &[PathBuf::from("/home/dev/other")]),
            Whereabouts::Hidden
        );
        // Root removed and rescanned: the project is gone too.
        assert_eq!(
            locate(&r, &[], &[PathBuf::from("/home/dev/other")]),
            Whereabouts::Hidden
        );
        // A worktree outside the scan paths of a project still in scope stays shown.
        let narrow = [PathBuf::from(format!("{ROOT}/acme_billing"))];
        let wt = recent_for(&list, 101, None, 7).unwrap();
        assert!(matches!(
            locate(&wt, &list, &narrow),
            Whereabouts::Available(_)
        ));
    }
}
