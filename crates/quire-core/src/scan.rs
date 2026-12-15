//! Discovery of spec folders (`<repo>/.specs/features/<folder>/`) under scan paths.
//!
//! The walk respects `.gitignore` and `.ignore` and always skips `node_modules`, `target`, `dist`
//! and `.git` (DSC-01). The `.specs` folder itself is found even when `.gitignore` lists it. It runs on the parallel walker of the `ignore` crate (spike T3: 6.6x faster on a
//! cold cache) and reports each discovery as soon as it is found (DSC-04). Problems with a scan
//! path are reported for that path only (DSC-05).

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::error::ScanError;
use crate::scope::{self, Dir, Exclusion, Item, Kind, Scope};

/// Directory names that are never walked, with or without a `.gitignore`.
pub const IGNORED_DIRS: [&str; 4] = ["node_modules", "target", "dist", ".git"];

/// A spec folder found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovery {
    /// `<repo>/.specs/features/<folder>`, canonicalized.
    pub spec_dir: PathBuf,
    /// The folder name, which is the spec identity inside a project (DUP-02).
    pub folder: String,
    /// The directory that contains `.specs` (a repository or worktree root).
    pub repo_root: PathBuf,
    /// Names of the files directly inside `spec_dir`, sorted, as in [`Listing::files`].
    pub files: Vec<String>,
}

/// Progress of a scan, delivered in order to the callback of [`scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanEvent {
    Found(Discovery),
    PathError { path: PathBuf, error: ScanError },
}

/// Summary returned when a scan finishes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub found: usize,
    pub path_errors: usize,
}

/// Decides whether a folder under `.specs/features` is a spec, from its file names (DSC-02).
pub type SpecFilter<'a> = dyn Fn(&[String]) -> bool + Sync + 'a;

/// Filter of the `generic` preset: any `.md` or `.jsonl` file (PST-01).
pub fn generic_filter(files: &[String]) -> bool {
    files
        .iter()
        .any(|f| f.ends_with(".md") || f.ends_with(".jsonl"))
}

/// Scans every path and calls `on_event` for each discovery or path error, as they happen.
///
/// Spec folders reached through more than one scan path (overlapping paths, symlinks to the
/// same place) are reported once. A folder of a project that leads out of it, or cannot be read,
/// is a path error of its own: it is never listed, and the rest goes on (ESC-01, ESC-03).
pub fn scan(
    paths: &[PathBuf],
    filter: &SpecFilter<'_>,
    on_event: impl FnMut(ScanEvent),
) -> ScanReport {
    scan_by(walk, paths, filter, on_event)
}

/// [`scan`] for the console commands: nothing a project links to for its ignore rules is looked
/// at. The walker follows a linked `.git`, `.jj`, `.gitignore` or `.ignore`, so a folder with one
/// is walked without ignore rules, its own and those above it: more is found there, never less.
pub fn scan_inside(
    paths: &[PathBuf],
    filter: &SpecFilter<'_>,
    on_event: impl FnMut(ScanEvent),
) -> ScanReport {
    scan_by(walk_inside, paths, filter, on_event)
}

type Walk = fn(&Path, &SpecFilter<'_>, &mpsc::Sender<ScanEvent>);

fn scan_by(
    walk: Walk,
    paths: &[PathBuf],
    filter: &SpecFilter<'_>,
    mut on_event: impl FnMut(ScanEvent),
) -> ScanReport {
    let mut report = ScanReport::default();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut refused: HashSet<PathBuf> = HashSet::new();
    for path in paths {
        if let Err(error) = check_scan_path(path) {
            report.path_errors += 1;
            on_event(ScanEvent::PathError {
                path: path.clone(),
                error,
            });
            continue;
        }
        let (tx, rx) = mpsc::channel::<ScanEvent>();
        std::thread::scope(|s| {
            s.spawn(move || walk(path, filter, &tx));
            for event in rx {
                match &event {
                    ScanEvent::Found(d) if !seen.insert(d.spec_dir.clone()) => continue,
                    ScanEvent::PathError { path, .. } if !refused.insert(path.clone()) => continue,
                    ScanEvent::Found(_) => report.found += 1,
                    ScanEvent::PathError { .. } => report.path_errors += 1,
                }
                on_event(event);
            }
        });
    }
    report
}

/// Like [`scan`], then also scans the worktrees of every repository found that live outside
/// the scan paths (DSC-03). Worktrees that are prunable (folder gone) are skipped.
pub fn scan_with_worktrees(
    paths: &[PathBuf],
    filter: &SpecFilter<'_>,
    git: &mut crate::git::GitResolver,
    mut on_event: impl FnMut(ScanEvent),
) -> ScanReport {
    let mut repo_roots: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut refused: HashSet<PathBuf> = HashSet::new();
    let mut report = scan(paths, filter, |e| {
        match &e {
            ScanEvent::Found(d) => {
                seen.insert(d.spec_dir.clone());
                if !repo_roots.contains(&d.repo_root) {
                    repo_roots.push(d.repo_root.clone());
                }
            }
            ScanEvent::PathError { path, .. } => {
                refused.insert(path.clone());
            }
        }
        on_event(e);
    });
    let roots: Vec<PathBuf> = paths.iter().filter_map(|p| p.canonicalize().ok()).collect();
    let mut extra: Vec<PathBuf> = Vec::new();
    for repo in &repo_roots {
        let Ok(list) = git.worktrees(repo) else {
            continue;
        };
        for wt in list {
            if wt.bare || wt.prunable {
                continue;
            }
            let Ok(path) = wt.path.canonicalize() else {
                continue;
            };
            let inside = roots.iter().any(|r| path.starts_with(r));
            if !inside && !extra.contains(&path) {
                extra.push(path);
            }
        }
    }
    if !extra.is_empty() {
        scan(&extra, filter, |e| {
            match &e {
                // What was already reported through the scan paths is dropped.
                ScanEvent::Found(d) if !seen.insert(d.spec_dir.clone()) => return,
                ScanEvent::PathError { path, .. } if !refused.insert(path.clone()) => return,
                ScanEvent::Found(_) => report.found += 1,
                ScanEvent::PathError { .. } => report.path_errors += 1,
            }
            on_event(e);
        });
    }
    report
}

/// Whether a scan path can be scanned: it exists, is a directory and is readable (DSC-05).
pub fn check_scan_path(path: &Path) -> Result<(), ScanError> {
    let meta = fs::metadata(path).map_err(|e| ScanError::from_io(path.to_path_buf(), &e))?;
    if !meta.is_dir() {
        return Err(ScanError::NotADirectory(path.to_path_buf()));
    }
    fs::read_dir(path).map_err(|e| ScanError::from_io(path.to_path_buf(), &e))?;
    Ok(())
}

fn keep_entry(entry: &DirEntry) -> bool {
    let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
    !(is_dir && IGNORED_DIRS.iter().any(|d| entry.file_name() == *d))
}

fn walk(root: &Path, filter: &SpecFilter<'_>, tx: &mpsc::Sender<ScanEvent>) {
    walk_entries(root, keep_entry, filter, tx);
}

/// What the walker looks at in each folder, through links.
const RULES: [&str; 4] = [".git", ".jj", ".gitignore", ".ignore"];

/// Whether `dir` has one of [`RULES`] as a link, unless to a plain neighbour (an `.ignore` that
/// is the `.gitignore`). Only the text of the link is read.
fn links_its_rules(dir: &Path) -> bool {
    let is_link = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
    let neighbour = |p: &Path| {
        fs::read_link(p).is_ok_and(|to| {
            let mut parts = to.components();
            let one = matches!(
                (parts.next(), parts.next()),
                (Some(Component::Normal(_)), None)
            );
            one && !is_link(&dir.join(to))
        })
    };
    RULES
        .iter()
        .map(|r| dir.join(r))
        .any(|p| is_link(&p) && !neighbour(&p))
}

/// [`walk`] that keeps the walker out of the folders with linked rules and goes through those
/// here, one level at a time.
fn walk_inside(root: &Path, filter: &SpecFilter<'_>, tx: &mpsc::Sender<ScanEvent>) {
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        if links_its_rules(&dir) {
            for event in specs_in(&dir, filter) {
                if tx.send(event).is_err() {
                    return;
                }
            }
            let skip = |n: &OsStr| n == ".specs" || IGNORED_DIRS.iter().any(|d| n == *d);
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                // The type of the entry itself: a link is not followed, as in the walker.
                if e.file_type().is_ok_and(|t| t.is_dir()) && !skip(&e.file_name()) {
                    todo.push(e.path());
                }
            }
            continue;
        }
        let (aside, later) = mpsc::channel();
        let keep = move |e: &DirEntry| {
            if !e.file_type().is_some_and(|t| t.is_dir()) {
                return false;
            }
            // `.specs` is read from its parent, so the walker has nothing to do in it.
            if !keep_entry(e) || e.file_name() == ".specs" {
                return false;
            }
            let linked = links_its_rules(e.path());
            if linked {
                let _ = aside.send(e.path().to_path_buf());
            }
            !linked
        };
        walk_entries(&dir, keep, filter, tx);
        todo.extend(later);
    }
}

fn walk_entries(
    root: &Path,
    keep: impl Fn(&DirEntry) -> bool + Send + Sync + 'static,
    filter: &SpecFilter<'_>,
    tx: &mpsc::Sender<ScanEvent>,
) {
    WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_exclude(false)
        .git_global(false)
        .parents(false)
        .follow_links(false)
        .filter_entry(keep)
        .build_parallel()
        .run(|| {
            let tx = tx.clone();
            Box::new(move |entry| {
                let Ok(entry) = entry else {
                    // Unreadable subdirectories are skipped; only scan roots are reported.
                    return WalkState::Continue;
                };
                let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
                if !is_dir {
                    return WalkState::Continue;
                }
                // Found from its parent below; nothing inside `.specs` is another repository.
                if entry.file_name() == ".specs" {
                    return WalkState::Skip;
                }
                // Looked up directly so a `.specs` listed in `.gitignore` is still found: repos
                // often list it there and track it anyway, and git ignores the listing then.
                for event in specs_in(entry.path(), filter) {
                    if tx.send(event).is_err() {
                        return WalkState::Quit;
                    }
                }
                WalkState::Continue
            })
        });
}

/// The spec folders of the project at `root`, and the folders of it that were refused.
///
/// `.specs`, `features` and each spec folder are listed through [`Dir`], so one that leads out of
/// the project is refused before anything in it is seen (ESC-01). A link to a folder of the same
/// project is followed for `features`; a linked `.specs` or spec folder is not a spec here, so
/// each spec is found once, where it is.
pub(crate) fn specs_in(root: &Path, filter: &SpecFilter<'_>) -> Vec<ScanEvent> {
    let specs = root.join(".specs");
    let Ok(meta) = fs::symlink_metadata(&specs) else {
        return Vec::new();
    };
    let Ok(repo_root) = root.canonicalize() else {
        return Vec::new();
    };
    let refused = |path: PathBuf, e: &scope::ScopeError| {
        ScanError::from_scope(&path, e).map(|error| ScanEvent::PathError { path, error })
    };
    if meta.is_symlink() {
        let path = repo_root.join(".specs");
        let e = match scope::check(&repo_root, &path) {
            Scope::Outside => scope::ScopeError::Outside,
            Scope::Broken => scope::ScopeError::Broken,
            Scope::Inside(_) | Scope::Missing => return Vec::new(),
        };
        return refused(path, &e).into_iter().collect();
    }
    let asked = repo_root.join(".specs").join("features");
    let listed = Dir::open(&repo_root, &asked).and_then(|d| Ok((d.entries()?, d)));
    let (entries, features) = match listed {
        Ok(found) => found,
        Err(e) => return refused(asked, &e).into_iter().collect(),
    };
    let mut out = Vec::new();
    for (name, kind) in entries {
        let path = asked.join(&name);
        match kind {
            Kind::Folder => {}
            // Only whether it is a folder is asked of the target: a link to a file is no spec.
            Kind::Link if features.check(&name) == Scope::Outside && path.is_dir() => {
                out.extend(refused(path, &scope::ScopeError::Outside));
                continue;
            }
            Kind::File | Kind::Link | Kind::Special => continue,
        }
        let Ok(folder) = name.clone().into_string() else {
            continue;
        };
        let listed = features
            .child(&name)
            .and_then(|d| Ok((list_open(&d)?, d.path().to_path_buf())));
        match listed {
            Ok((listing, spec_dir)) if filter(&listing.files) => {
                out.push(ScanEvent::Found(Discovery {
                    spec_dir,
                    folder,
                    repo_root: repo_root.clone(),
                    files: listing.files,
                }));
            }
            Ok(_) => {}
            Err(e) => out.extend(refused(path, &e)),
        }
    }
    out
}

/// The files of one spec folder, split by where they lead (C4a).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Files inside the worktree, and links to them, sorted: the files of the spec. A named pipe,
    /// socket or device is one of them, so the spec is still found and says what was not read
    /// (MSG-04); see `special`.
    pub files: Vec<String>,
    /// Those of `files` that are no regular file, sorted. They are never opened to be read.
    pub special: Vec<String>,
    /// Entries left out, sorted by name: links out of the worktree (SCP-02) and broken links
    /// (SCP-03). Their targets are never read.
    pub excluded: Vec<(String, Exclusion)>,
    /// Set when the folder itself was refused; then nothing else is (ESC-03).
    pub refused: Option<ScanError>,
}

/// Lists `dir`, a spec folder of the worktree `worktree`. A missing folder is empty; one that
/// leads out of the worktree, or cannot be read, is refused without a look at what it holds.
pub fn list(worktree: &Path, dir: &Path) -> Listing {
    Dir::open(worktree, dir)
        .and_then(|d| Ok(list_open(&d)?))
        .unwrap_or_else(|e| Listing {
            refused: ScanError::from_scope(dir, &e),
            ..Listing::default()
        })
}

/// [`list`] of a folder already open and proven to be inside its worktree.
fn list_open(dir: &Dir) -> std::io::Result<Listing> {
    let mut out = Listing::default();
    for (name, kind) in dir.entries()? {
        let item = dir.item(&name, kind);
        let Ok(name) = name.into_string() else {
            continue;
        };
        // Temporary files of the write pipeline are not files of the spec (SAV-10).
        if crate::write::is_quire_temp(&name) {
            continue;
        }
        // Files, and links to files (a save writes the target and keeps the link, SAV-05).
        match item {
            Item::File => out.files.push(name),
            Item::Outside => out.excluded.push((name, Exclusion::Outside)),
            Item::Broken => out.excluded.push((name, Exclusion::Broken)),
            Item::Special => {
                out.special.push(name.clone());
                out.files.push(name);
            }
            Item::Folder | Item::Missing => {}
        }
    }
    out.files.sort();
    out.special.sort();
    out.excluded.sort();
    Ok(out)
}

/// Names of the files of the spec folder `dir` that lead inside `worktree`, sorted, as in
/// [`Listing::files`].
pub fn list_files(worktree: &Path, dir: &Path) -> Vec<String> {
    list(worktree, dir).files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "# x\n").unwrap();
    }

    fn run(paths: &[PathBuf]) -> (Vec<Discovery>, Vec<(PathBuf, ScanError)>) {
        let (mut found, mut errors) = (vec![], vec![]);
        scan(paths, &generic_filter, |e| match e {
            ScanEvent::Found(d) => found.push(d),
            ScanEvent::PathError { path, error } => errors.push((path, error)),
        });
        found.sort_by(|a, b| a.spec_dir.cmp(&b.spec_dir));
        (found, errors)
    }

    #[test]
    fn finds_spec_folders_with_primary_files_only() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        touch(&repo.join(".specs/features/a-1-one/spec.md"));
        touch(&repo.join(".specs/features/a-2-two/gates.jsonl"));
        touch(&repo.join(".specs/features/a-3-empty/image.png"));
        fs::create_dir_all(repo.join(".specs/features/a-4-nothing")).unwrap();
        touch(&repo.join(".specs/STATE.md"));
        let (found, errors) = run(&[tmp.path().to_path_buf()]);
        assert!(errors.is_empty());
        let names: Vec<&str> = found.iter().map(|d| d.folder.as_str()).collect();
        assert_eq!(names, ["a-1-one", "a-2-two"]);
        assert_eq!(found[0].repo_root, repo.canonicalize().unwrap());
        assert_eq!(found[0].files, ["spec.md"]);
    }

    #[test]
    fn skips_ignored_dirs_even_without_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        for d in IGNORED_DIRS {
            touch(
                &tmp.path()
                    .join(format!("r/{d}/x/.specs/features/decoy/spec.md")),
            );
        }
        touch(&tmp.path().join("r/.specs/features/real/spec.md"));
        let (found, _) = run(&[tmp.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].folder, "real");
    }

    #[test]
    fn finds_specs_listed_in_gitignore_but_not_inside_ignored_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join(".gitignore"), ".specs\nbuild/\n").unwrap();
        touch(&repo.join(".specs/features/real/spec.md"));
        touch(&repo.join("build/x/.specs/features/decoy/spec.md"));
        let (found, _) = run(&[tmp.path().to_path_buf()]);
        let names: Vec<&str> = found.iter().map(|d| d.folder.as_str()).collect();
        assert_eq!(names, ["real"]);
    }

    #[test]
    fn ignore_file_excludes_copies_of_repositories() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(".ignore"), ".copies/\n").unwrap();
        touch(&tmp.path().join(".copies/r/.specs/features/decoy/spec.md"));
        touch(&tmp.path().join("r/.specs/features/real/spec.md"));
        let (found, _) = run(&[tmp.path().to_path_buf()]);
        let names: Vec<&str> = found.iter().map(|d| d.folder.as_str()).collect();
        assert_eq!(names, ["real"]);
    }

    #[test]
    fn missing_path_is_reported_and_other_paths_continue() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("r/.specs/features/real/spec.md"));
        let missing = tmp.path().join("nope");
        let file = tmp.path().join("r/.specs/features/real/spec.md");
        let (found, errors) = run(&[missing.clone(), file.clone(), tmp.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(
            errors,
            vec![
                (missing.clone(), ScanError::NotFound(missing)),
                (file.clone(), ScanError::NotADirectory(file))
            ]
        );
    }

    #[test]
    fn overlapping_paths_report_each_folder_once() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("a/r/.specs/features/s/spec.md"));
        let (found, _) = run(&[
            tmp.path().to_path_buf(),
            tmp.path().join("a"),
            tmp.path().join("a/r"),
        ]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn handles_spaces_and_accents_in_paths() {
        let tmp = tempfile::tempdir().unwrap();
        touch(
            &tmp.path()
                .join("projetos com espaço/ação/.specs/features/acme-1-teste/spec.md"),
        );
        let (found, errors) = run(&[tmp.path().to_path_buf()]);
        assert!(errors.is_empty());
        assert_eq!(found.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_path_is_reported() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let locked = tmp.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // Root ignores permissions; nothing to assert in that case.
        let readable = fs::read_dir(&locked).is_ok();
        let (_, errors) = run(std::slice::from_ref(&locked));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        if !readable {
            assert_eq!(
                errors,
                vec![(locked.clone(), ScanError::PermissionDenied(locked))]
            );
        }
    }

    /// C4a: a link out of the worktree and a broken link are listed apart, never as files of
    /// the spec; a link that stays inside is a file as today (SCP-01 to SCP-03).
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_worktree_and_broken_links_are_left_out_with_a_reason() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let dir = repo.join(".specs/features/a-1");
        touch(&dir.join("spec.md"));
        touch(&repo.join("docs/shared.md"));
        touch(&tmp.path().join("away/secret.md"));
        touch(&tmp.path().join("away/shot.png"));
        symlink(repo.join("docs/shared.md"), dir.join("shared.md")).unwrap();
        symlink(tmp.path().join("away/secret.md"), dir.join("design.md")).unwrap();
        symlink(tmp.path().join("away/shot.png"), dir.join("shot.png")).unwrap();
        symlink(dir.join("gone.md"), dir.join("tasks.md")).unwrap();

        let l = list(&repo, &dir);
        assert_eq!(l.files, vec!["shared.md", "spec.md"]);
        assert_eq!(
            l.excluded,
            vec![
                ("design.md".to_owned(), Exclusion::Outside),
                ("shot.png".to_owned(), Exclusion::Outside),
                ("tasks.md".to_owned(), Exclusion::Broken),
            ]
        );
        let (found, _) = run(std::slice::from_ref(&repo));
        assert_eq!(found[0].files, vec!["shared.md", "spec.md"]);
    }

    /// The walker would read the rules there, and look at the folder `.git` leads to.
    #[test]
    fn linked_rules_are_not_looked_at_by_the_console_commands() {
        use crate::scope::folder_link;
        let tmp = tempfile::tempdir().unwrap();
        let (ws, out) = (tmp.path().join("ws"), tmp.path().join("out"));
        touch(&ws.join("r/.specs/features/a-1/spec.md"));
        touch(&ws.join("r/hidden/s/.specs/features/a-2/spec.md"));
        touch(&ws.join("r/target/.specs/features/no/spec.md"));
        touch(&ws.join("t/hidden/.specs/features/no/spec.md"));
        fs::write(ws.join("t/.ignore"), "hidden/\n").unwrap();
        // Rules hold only in a repository: that this `.git` is one is known from its target.
        fs::write(ws.join("r/.gitignore"), "hidden/\n").unwrap();
        fs::create_dir_all(out.join("git")).unwrap();
        folder_link::make(&out.join("git"), &ws.join("r/.git"));
        let names = |scan: &dyn Fn(&mut Vec<String>)| {
            let mut out = Vec::new();
            scan(&mut out);
            out.sort();
            out
        };
        let event = |out: &mut Vec<String>, e| match e {
            ScanEvent::Found(d) => out.push(d.folder),
            ScanEvent::PathError { path, .. } => panic!("{}", path.display()),
        };
        for root in [ws.clone(), ws.join("r")] {
            let paths = [root];
            let app = names(&|out| {
                scan(&paths, &generic_filter, |e| event(out, e));
            });
            let console = names(&|out| {
                scan_inside(&paths, &generic_filter, |e| event(out, e));
            });
            assert_eq!(
                (app, console),
                (vec!["a-1".into()], vec!["a-1".into(), "a-2".into()])
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_rules_file_out_of_the_project_is_not_read_by_the_console_commands() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let (ws, out) = (tmp.path().join("ws"), tmp.path().join("out"));
        touch(&ws.join("hidden/.specs/features/a-1/spec.md"));
        fs::create_dir_all(&out).unwrap();
        fs::write(out.join("rules"), "hidden/\n").unwrap();
        symlink(out.join("rules"), ws.join(".ignore")).unwrap();
        let count = || scan_inside(std::slice::from_ref(&ws), &generic_filter, |_| {}).found;
        assert_eq!(count(), 1);
        // One that is the neighbour is the same file under another name.
        fs::write(ws.join("rules"), "hidden/\n").unwrap();
        fs::remove_file(ws.join(".ignore")).unwrap();
        symlink("rules", ws.join(".ignore")).unwrap();
        assert_eq!(count(), 0);
    }
}
