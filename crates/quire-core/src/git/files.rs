//! The Git facts of a working tree read from a few files of `.git`, as text, without running
//! `git` (the console commands `quire lint`, `quire status` and `quire mcp`).
//!
//! `git` follows whatever the repository says: a `.git` file, `commondir`, `core.worktree`, an
//! include, the folder above. Here only folders the person gave are read. A `.git` is used when it
//! is proven to be inside one of them:
//!
//! - it is a folder itself, not a link, and has no `commondir`; or
//! - it is the file of a linked worktree: the text leads to `<common>/worktrees/<id>` inside a
//!   given folder, the `commondir` there leads back to `<common>`, and its `gitdir` to this `.git`.
//!
//! Every path written in these files is judged as text first ([`Place`]). One that is not under a
//! given folder, or has a network, device or verbatim form, is refused there and then: nobody asks
//! the system about it, so a target on another machine is never contacted. What passes is opened
//! one name at a time through [`Dir::plain`], which follows no link. That is the only way to the
//! disk in this module, so the test hook of `scope` sees every path asked for.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::{GitError, folder_name, main_root_of, name_from_url};
use crate::scope::{Dir, Plain};

/// Most of these files have one line.
const MAX_LINE_FILE: u64 = 16 * 1024;
const MAX_CONFIG: u64 = 1024 * 1024;

/// The folders whose `.git` may be read.
#[derive(Debug, Clone, Default)]
pub struct GitFiles {
    /// Resolved, the shortest first, so a repository is looked for as far up as allowed.
    roots: Vec<PathBuf>,
}

/// A `.git` proven to be inside the folders given, and what its files say.
#[derive(Debug, Clone)]
pub(super) struct Repo {
    pub(super) common_dir: PathBuf,
    pub(super) git_dir: PathBuf,
    pub(super) head: Head,
    pub(super) config: ConfigText,
}

/// What `HEAD` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Head {
    Branch(String),
    Detached,
    /// Not there, not read, or not one of the two forms (a repository with `reftable` keeps its
    /// branch elsewhere).
    Unknown,
}

/// What this module needs of a Git `config`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ConfigText {
    /// The last `remote.origin.url`, as `git config --get` answers.
    pub(super) origin_url: Option<String>,
    /// It has an include, which is not followed.
    pub(super) includes: bool,
}

/// The worktrees a repository knows, by the files in its `worktrees` folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownWorktrees {
    /// Those that are inside the folders given and exist, the main one included.
    pub here: Vec<PathBuf>,
    /// There is another one, elsewhere or at a place that could not be told.
    pub elsewhere: bool,
}

impl GitFiles {
    /// Reads only under `roots`, which are resolved.
    pub fn within(roots: &[PathBuf]) -> Self {
        let mut roots = roots.to_vec();
        roots.sort_by_key(|r| r.components().count());
        Self { roots }
    }

    /// The root of the repository `dir` is in: the nearest folder with a `.git`, up to the folder
    /// given; without one, `dir`.
    pub fn repo_root(&self, dir: &Path) -> PathBuf {
        self.nearest(dir)
            .map_or_else(|| dir.to_path_buf(), |(at, _)| at.path().to_path_buf())
    }

    /// The project name the app gives the repository of `dir` (DUP-01): the `origin` name, else
    /// the folder of the main working tree. When its `.git` is not read, the folder of the
    /// repository.
    pub fn project_name(&self, dir: &Path) -> String {
        let root = self.repo_root(dir);
        let main = match self.repo(dir) {
            Ok(repo) => {
                let origin = repo.config.origin_url.as_deref();
                if let Some(name) = origin.and_then(name_from_url) {
                    return name;
                }
                Some(repo.common_dir)
                    .filter(|c| c.file_name().is_some_and(|n| n == ".git"))
                    .and_then(|c| c.parent().map(Path::to_path_buf))
            }
            Err(_) => None,
        }
        .unwrap_or(root);
        main.file_name()
            .map_or_else(|| folder_name(&main), |n| n.to_string_lossy().into_owned())
    }

    /// The repository of `dir`, or why its `.git` is not read.
    pub(super) fn repo(&self, dir: &Path) -> Result<Repo, GitError> {
        let Some((at, dot)) = self.nearest(dir) else {
            return Err(GitError::NotARepository);
        };
        match dot {
            Plain::Folder(git) => {
                if !matches!(git.plain("commondir".as_ref()), Ok(None)) {
                    return Err(GitError::NotFollowed);
                }
                let (head, config) = (read(&git, "HEAD", MAX_LINE_FILE), config_of(&git));
                if head.is_none() && config.is_none() {
                    return Err(GitError::NotARepository);
                }
                Ok(Repo {
                    common_dir: git.path().to_path_buf(),
                    git_dir: git.path().to_path_buf(),
                    head: head_of(head.as_deref()),
                    config: config.unwrap_or_default(),
                })
            }
            Plain::File(file) => {
                let text = text_of(file, MAX_LINE_FILE).ok_or(GitError::NotFollowed)?;
                self.linked(&at, &text).ok_or(GitError::NotFollowed)
            }
            Plain::Other => Err(GitError::NotFollowed),
        }
    }

    /// The repository of the linked worktree `at`, whose `.git` file says `text`.
    fn linked(&self, at: &Dir, text: &str) -> Option<Repo> {
        let here = Place::of(at.path())?;
        let admin_place = here.join(line(text.strip_prefix("gitdir:")?)?, WINDOWS)?;
        let admin = self.open(&admin_place)?;
        let common_place = admin_place
            .parent()
            .filter(|p| p.names.last().is_some_and(|n| same(n, "worktrees")))?
            .parent()?;
        let says = read(&admin, "commondir", MAX_LINE_FILE)?;
        if !admin_place
            .join(line(&says)?, WINDOWS)?
            .is(&common_place, WINDOWS)
        {
            return None;
        }
        let back = read(&admin, "gitdir", MAX_LINE_FILE)?;
        let dot_git = here.join(".git", WINDOWS)?;
        if !admin_place
            .join(line(&back)?, WINDOWS)?
            .is(&dot_git, WINDOWS)
        {
            return None;
        }
        let common = self.open(&common_place)?;
        let head = read(&admin, "HEAD", MAX_LINE_FILE);
        Some(Repo {
            common_dir: common.path().to_path_buf(),
            git_dir: admin.path().to_path_buf(),
            head: head_of(head.as_deref()),
            config: config_of(&common).unwrap_or_default(),
        })
    }

    /// The worktrees of `repo`. Where each one is comes from text; only a place inside the
    /// folders given is looked at.
    pub(super) fn worktrees(&self, repo: &Path) -> KnownWorktrees {
        let mut out = KnownWorktrees::default();
        let Some(common) = Place::of(repo).and_then(|p| self.open(&p)) else {
            out.elsewhere = true;
            return out;
        };
        // A bare repository has no working tree of its own.
        if common.path().file_name().is_some_and(|n| n == ".git") {
            let main = main_root_of(common.path());
            if self.roots.iter().any(|r| main.starts_with(r)) {
                out.here.push(main);
            } else {
                out.elsewhere = true;
            }
        }
        let admins = match common.plain("worktrees".as_ref()) {
            Ok(None) => return out,
            Ok(Some(Plain::Folder(d))) => d,
            _ => {
                out.elsewhere = true;
                return out;
            }
        };
        let Ok(entries) = admins.entries() else {
            out.elsewhere = true;
            return out;
        };
        for (name, _) in entries {
            match admins.plain(&name) {
                Ok(Some(Plain::Folder(admin))) => match self.worktree_of(&admin) {
                    Some(At::Here(path)) => out.here.push(path),
                    Some(At::Gone) => {}
                    None => out.elsewhere = true,
                },
                // A stray file there is no worktree.
                Ok(None | Some(Plain::File(_))) => {}
                _ => out.elsewhere = true,
            }
        }
        out
    }

    /// Where the worktree of `admin` is; `None` when that is not inside the folders given, or not
    /// known.
    fn worktree_of(&self, admin: &Dir) -> Option<At> {
        let says = read(admin, "gitdir", MAX_LINE_FILE)?;
        let dot = Place::of(admin.path())?.join(line(&says)?, WINDOWS)?;
        let tree = dot
            .parent()
            .filter(|_| dot.names.last().is_some_and(|n| same(n, ".git")))?;
        match self.reach(&tree)? {
            Reach::Found(dir) => match dir.plain(".git".as_ref()) {
                Ok(Some(_)) => Some(At::Here(dir.path().to_path_buf())),
                Ok(None) => Some(At::Gone),
                Err(_) => None,
            },
            Reach::Gone => Some(At::Gone),
            Reach::Refused => None,
        }
    }

    /// The nearest folder from `dir` up with an entry `.git`, and that entry. Nothing above the
    /// folder given is looked at.
    fn nearest(&self, dir: &Path) -> Option<(Dir, Plain)> {
        let root = self.roots.iter().find(|r| dir.starts_with(r))?;
        let mut way = vec![Dir::open(root, root).ok()?];
        for name in dir.strip_prefix(root).ok()? {
            match way.last()?.plain(name) {
                Ok(Some(Plain::Folder(next))) => way.push(next),
                _ => return None,
            }
        }
        way.into_iter()
            .rev()
            .find_map(|at| match at.plain(".git".as_ref()) {
                Ok(None) => None,
                Ok(Some(dot)) => Some((at, dot)),
                Err(_) => Some((at, Plain::Other)),
            })
    }

    fn open(&self, place: &Place) -> Option<Dir> {
        match self.reach(place)? {
            Reach::Found(dir) => Some(dir),
            Reach::Gone | Reach::Refused => None,
        }
    }

    /// The folder at `place`; `None`, with nothing asked of the system, when the text is not
    /// under a folder given.
    fn reach(&self, place: &Place) -> Option<Reach> {
        let (root, names) = self.roots.iter().find_map(|r| {
            let names = place.under(&Place::of(r)?, WINDOWS)?;
            Some((r, names.to_vec()))
        })?;
        let Ok(mut at) = Dir::open(root, root) else {
            return Some(Reach::Refused);
        };
        for name in names {
            at = match at.plain(name.as_ref()) {
                Ok(Some(Plain::Folder(next))) => next,
                Ok(None) => return Some(Reach::Gone),
                _ => return Some(Reach::Refused),
            };
        }
        Some(Reach::Found(at))
    }
}

enum Reach {
    Found(Dir),
    Gone,
    Refused,
}

enum At {
    Here(PathBuf),
    /// Deleted: nothing to compare with.
    Gone,
}

/// The text of the file `name` of `dir`, when it is a regular file of at most `max` bytes.
fn read(dir: &Dir, name: &str, max: u64) -> Option<String> {
    match dir.plain(name.as_ref()) {
        Ok(Some(Plain::File(file))) => text_of(file, max),
        _ => None,
    }
}

fn text_of(file: std::fs::File, max: u64) -> Option<String> {
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max {
        return None;
    }
    // A name that is not UTF-8 is then not the one written: it is not found, or not a name.
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn config_of(common: &Dir) -> Option<ConfigText> {
    read(common, "config", MAX_CONFIG).map(|t| ConfigText::parse(&t))
}

/// The one line of a file of `.git`.
fn line(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && !text.contains(char::is_control)).then_some(text)
}

fn head_of(text: Option<&str>) -> Head {
    let Some(text) = text.and_then(line) else {
        return Head::Unknown;
    };
    if matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Head::Detached;
    }
    let name = text
        .strip_prefix("ref:")
        .and_then(|r| r.trim().strip_prefix("refs/heads/"));
    let plain = |part: &str| !part.is_empty() && !part.starts_with('.') && !part.contains("..");
    match name {
        // `.invalid` is what `reftable` leaves here; no branch can have that name.
        Some(n)
            if n.split('/').all(plain)
                && !n.contains(|c: char| c.is_whitespace() || "~^:?*[\\\u{fffd}".contains(c)) =>
        {
            Head::Branch(n.to_owned())
        }
        _ => Head::Unknown,
    }
}

impl ConfigText {
    /// Reads the sections and the keys; what is not understood is skipped.
    fn parse(text: &str) -> Self {
        let mut out = Self::default();
        let mut section = String::new();
        let mut lines = text.trim_start_matches('\u{feff}').lines();
        while let Some(first) = lines.next() {
            let mut rest = first.trim_start();
            if let Some(header) = rest.strip_prefix('[') {
                let Some((name, after)) = section_of(header) else {
                    section.clear();
                    continue;
                };
                (section, rest) = (name, after.trim_start());
            }
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .unwrap_or(rest.len());
            let key = rest[..end].to_ascii_lowercase();
            let Some(raw) = rest[end..].trim_start().strip_prefix('=') else {
                continue;
            };
            let value = value_of(raw, &mut lines);
            match (section.as_str(), key.as_str()) {
                ("include", "path") => out.includes = true,
                (s, "path") if s.starts_with("includeif.") => out.includes = true,
                ("remote.origin", "url") => {
                    out.origin_url = Some(value.trim().to_owned())
                        .filter(|v| !v.is_empty() && !v.contains('\u{fffd}'));
                }
                _ => {}
            }
        }
        out
    }
}

/// `section` or `section.sub` of a header without its `[`, and what follows the `]`. The section
/// is in lower case; a quoted subsection stays as written.
fn section_of(header: &str) -> Option<(String, &str)> {
    let end = header.find([']', ' ', '\t'])?;
    let name = header[..end].to_ascii_lowercase();
    let rest = header[end..].trim_start();
    if let Some(after) = rest.strip_prefix(']') {
        return Some((name, after));
    }
    let mut sub = String::new();
    let mut chars = rest.strip_prefix('"')?.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => sub.push(chars.next()?.1),
            '"' => {
                let after = rest[i + 2..].trim_start().strip_prefix(']')?;
                return Some((format!("{name}.{sub}"), after));
            }
            c => sub.push(c),
        }
    }
    None
}

/// The value after `=`: without comments and quotes, over the lines that end in `\`.
fn value_of(first: &str, more: &mut std::str::Lines<'_>) -> String {
    let (mut out, mut quoted, mut kept) = (String::new(), false, 0);
    let mut line = first.trim_start();
    loop {
        let mut chars = line.chars();
        let mut goes_on = false;
        while let Some(c) = chars.next() {
            match c {
                '"' => quoted = !quoted,
                '#' | ';' if !quoted => break,
                '\\' => match chars.next() {
                    None => goes_on = true,
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c) => out.push(c),
                },
                c => out.push(c),
            }
            if quoted || !c.is_whitespace() {
                kept = out.len();
            }
        }
        match more.clone().next() {
            Some(next) if goes_on => {
                more.next();
                line = next;
            }
            _ => break,
        }
    }
    // Spaces at the end count only inside quotes.
    out.truncate(kept);
    out
}

const WINDOWS: bool = cfg!(windows);

/// Two names in a path, as the file systems of this machine usually compare them.
fn same(a: &str, b: &str) -> bool {
    same_in(a, b, WINDOWS)
}

fn same_in(a: &str, b: &str, windows: bool) -> bool {
    a == b || windows && a.to_lowercase() == b.to_lowercase()
}

/// A place on disk as text: compared, joined and cut without asking the system anything.
/// `windows` is an argument so the rules of both systems are tested on both.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// `C:` or, for a folder given by the person, a share; empty on Unix.
    volume: String,
    names: Vec<String>,
}

impl Place {
    /// The place of a path that is already resolved, so it is trusted to be local to the folders
    /// given. `None` when it is not text.
    fn of(path: &Path) -> Option<Self> {
        use std::path::Component;
        let (mut volume, mut names) = (String::new(), Vec::new());
        for c in path.components() {
            match c {
                Component::Prefix(p) => {
                    let p = p.as_os_str().to_str()?;
                    p.strip_prefix(r"\\?\").unwrap_or(p).clone_into(&mut volume);
                }
                Component::Normal(n) => names.push(n.to_str()?.to_owned()),
                Component::RootDir => {}
                Component::CurDir | Component::ParentDir => return None,
            }
        }
        Some(Self { volume, names })
    }

    /// Where `text`, written in a file of the folder at `self`, leads. `None` for a form that is
    /// not a plain local path.
    fn join(&self, text: &str, windows: bool) -> Option<Self> {
        let separator = |c: char| c == '/' || windows && c == '\\';
        // `//server/share`, `\\server\share`, `\\?\...` and `\\.\...`, on every system.
        let two = |c: char| c == '/' || c == '\\';
        if text.starts_with(two) && text[1..].starts_with(two) {
            return None;
        }
        let drive = windows && text.as_bytes().get(1) == Some(&b':');
        let (mut out, rest) = if drive {
            // `C:name` is relative to a folder only the system knows.
            let rest = text[2..].strip_prefix(separator)?;
            let volume = text[..2].to_owned();
            (
                Self {
                    volume,
                    names: Vec::new(),
                },
                rest,
            )
        } else if text.starts_with(separator) {
            // On Windows this has no drive, or is the `\??\` of the system.
            if windows {
                return None;
            }
            let volume = String::new();
            (
                Self {
                    volume,
                    names: Vec::new(),
                },
                &text[1..],
            )
        } else {
            (self.clone(), text)
        };
        for name in rest.split(separator) {
            match name {
                "" | "." => {}
                ".." => {
                    out.names.pop()?;
                }
                n if windows && !plain_on_windows(n) => return None,
                n if n.contains('\u{fffd}') => return None,
                n => out.names.push(n.to_owned()),
            }
        }
        Some(out)
    }

    fn parent(&self) -> Option<Self> {
        let mut up = self.clone();
        up.names.pop()?;
        Some(up)
    }

    fn is(&self, other: &Self, windows: bool) -> bool {
        self.under(other, windows).is_some_and(<[_]>::is_empty)
    }

    /// The names from `root` down to this place, when it is there.
    fn under(&self, root: &Self, windows: bool) -> Option<&[String]> {
        let way = self.names.get(..root.names.len())?;
        (same_in(&self.volume, &root.volume, windows)
            && way
                .iter()
                .zip(&root.names)
                .all(|(a, b)| same_in(a, b, windows)))
        .then(|| &self.names[root.names.len()..])
    }
}

/// Whether a name means itself on Windows: no stream, no device, nothing the system rewrites.
fn plain_on_windows(name: &str) -> bool {
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_lowercase();
    let port = ["com", "lpt"]
        .iter()
        .any(|p| stem.strip_prefix(p).is_some_and(|n| n.chars().count() == 1));
    !(name.contains(|c: char| c.is_control() || ":*?\"<>|".contains(c))
        || name.ends_with(['.', ' '])
        || port
        || DEVICES.contains(&stem.as_str()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::rc::Rc;

    use super::*;
    use crate::git::GitResolver;
    use crate::scope::{folder_link, swap_hook};

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A path as git writes it.
    fn text(p: &Path) -> String {
        let p = p.to_string_lossy().replace('\\', "/");
        p.strip_prefix("//?/").unwrap_or(&p).to_owned()
    }

    /// `repo` with a remote, on `main`, and its linked worktree `wt`, both under `ws`; `out` next
    /// to `ws`, with a repository of its own.
    struct Lab {
        _tmp: tempfile::TempDir,
        ws: PathBuf,
        out: PathBuf,
    }

    fn git_at(git: &Path, name: &str, tree: &Path) {
        write(&git.join("HEAD"), "ref: refs/heads/main\n");
        write(
            &git.join("config"),
            &format!("[remote \"origin\"]\n\turl = git@git.example.com:acme/{name}.git\n"),
        );
        let admin = git.join("worktrees").join("wt");
        write(&admin.join("HEAD"), "ref: refs/heads/feat/x\n");
        write(&admin.join("commondir"), "../..\n");
        write(
            &admin.join("gitdir"),
            &format!("{}\n", text(&tree.join(".git"))),
        );
    }

    impl Lab {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let base = tmp.path().canonicalize().unwrap();
            let (ws, out) = (base.join("ws"), base.join("out"));
            let wt = ws.join("wt");
            git_at(&ws.join("repo/.git"), "acme_name", &wt);
            git_at(&out.join("away/.git"), "secret", &wt);
            let admin = ws.join("repo/.git/worktrees/wt");
            write(&wt.join(".git"), &format!("gitdir: {}\n", text(&admin)));
            Self { _tmp: tmp, ws, out }
        }

        fn files(&self) -> GitFiles {
            GitFiles::within(std::slice::from_ref(&self.ws))
        }

        /// Every path asked of the system for the facts, the name and the worktrees of `dir`.
        fn asked_for(&self, dir: &Path) -> Vec<PathBuf> {
            let seen = Rc::new(RefCell::new(Vec::new()));
            let log = Rc::clone(&seen);
            let hook = swap_hook::install(move |p, _| log.borrow_mut().push(p.to_path_buf()));
            let files = self.files();
            files.repo_root(dir);
            files.project_name(dir);
            if let Ok(repo) = files.repo(dir) {
                files.worktrees(&repo.common_dir);
            }
            drop(hook);
            seen.take()
        }
    }

    #[test]
    fn a_checkout_and_its_worktree_are_read() {
        let lab = Lab::new();
        let (repo, wt) = (lab.ws.join("repo"), lab.ws.join("wt"));
        let mut git = GitResolver::within(std::slice::from_ref(&lab.ws));
        let (main, linked) = (git.project(&repo), git.project(&wt));
        assert_eq!((&main.key, &main.name), (&linked.key, &linked.name));
        assert_eq!((main.name.as_str(), main.git_error), ("acme_name", None));
        assert_eq!(main.main_root, repo);
        let (a, b) = (git.worktree_facts(&repo), git.worktree_facts(&wt));
        assert_eq!((a.branch.as_deref(), a.linked), (Some("main"), false));
        assert_eq!((b.branch.as_deref(), b.linked), (Some("feat/x"), true));
        let known = git.known_worktrees(&wt).unwrap();
        assert_eq!(known.here, [repo.clone(), wt.clone()]);
        assert!(!known.elsewhere);
        // A folder of the repository, and one without any.
        fs::create_dir_all(repo.join("a/b")).unwrap();
        assert_eq!(lab.files().repo_root(&repo.join("a/b")), repo);
        fs::create_dir_all(lab.ws.join("none")).unwrap();
        let none = lab.ws.join("none");
        assert_eq!(lab.files().project_name(&none), "none");
        assert_eq!(git.project(&none).git_error, Some(GitError::NotARepository));
    }

    #[test]
    fn the_name_is_the_origin_or_the_main_folder() {
        // Moved from `quire lint`, which read these files by itself.
        let lab = Lab::new();
        let (repo, wt) = (lab.ws.join("repo"), lab.ws.join("wt"));
        let config = repo.join(".git/config");
        write(
            &config,
            "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = x/other.git\n\
             [remote \"origin\"]\n\turl = git@host:org/acme_lab.git\n",
        );
        assert_eq!(lab.files().project_name(&repo), "acme_lab");
        write(&config, "[core]\n");
        assert_eq!(lab.files().project_name(&repo), "repo");
        assert_eq!(lab.files().project_name(&wt), "repo");
        // An include is not followed: the name is still the one here, and the app's identity is
        // the fallback it has with git.
        let with = "[include]\n\tpath = ../../../out/x\n[remote \"origin\"]\n\turl = a/b.git\n";
        write(&config, with);
        assert_eq!(lab.files().project_name(&repo), "b");
        let mut git = GitResolver::within(std::slice::from_ref(&lab.ws));
        assert_eq!(git.project(&repo).git_error, Some(GitError::ConfigIncludes));
    }

    /// The proof that what is refused is not even asked for: the hook sees every path this
    /// module gives to the system, on Unix and on Windows.
    #[test]
    fn nothing_out_of_the_folders_is_asked_for() {
        let lab = Lab::new();
        let (repo, wt) = (lab.ws.join("repo"), lab.ws.join("wt"));
        let away = lab.out.join("away/.git");
        let admin = repo.join(".git/worktrees/wt");
        let inside = |dir: &Path, what: &str| {
            let asked = lab.asked_for(dir);
            assert!(!asked.is_empty());
            for p in asked {
                assert!(p.starts_with(&lab.ws), "{what}: asked for {}", p.display());
            }
        };
        inside(&wt, "as made");
        let network = [
            "//server.invalid/share/.git/worktrees/wt",
            r"\\server.invalid\share\.git\worktrees\wt",
            r"/\server.invalid/share",
            r"\\?\UNC\server.invalid\share",
            r"\\?\C:\x\.git\worktrees\wt",
            r"\\.\pipe\x",
            r"\??\C:\x",
        ];
        let outside = [
            text(&away.join("worktrees/wt")),
            "../../out/away/.git/worktrees/wt".to_owned(),
            text(&lab.ws.join("repo/../../out/away/.git/worktrees/wt")),
        ];
        let all: Vec<String> = network
            .iter()
            .map(|s| (*s).to_owned())
            .chain(outside)
            .collect();
        for target in &all {
            write(&wt.join(".git"), &format!("gitdir: {target}\n"));
            inside(&wt, target);
            assert_eq!(lab.files().repo(&wt).unwrap_err(), GitError::NotFollowed);
            assert_eq!(lab.files().project_name(&wt), "wt");
        }
        write(&wt.join(".git"), &format!("gitdir: {}\n", text(&admin)));
        for target in &all {
            write(&admin.join("commondir"), target);
            inside(&wt, target);
            assert_eq!(lab.files().repo(&wt).unwrap_err(), GitError::NotFollowed);
        }
        write(&admin.join("commondir"), "../..");
        // A worktree elsewhere is known to exist, and no more.
        for target in &all {
            write(&admin.join("gitdir"), target);
            inside(&repo, target);
            let common = lab.files().repo(&repo).unwrap().common_dir;
            assert!(lab.files().worktrees(&common).elsewhere, "{target}");
        }
        // `core.worktree` is never read.
        write(
            &repo.join(".git/config"),
            "[core]\n\tworktree = //server.invalid/share\n",
        );
        inside(&repo, "core.worktree");
    }

    #[test]
    fn a_link_is_not_asked_where_it_leads() {
        let lab = Lab::new();
        let away = lab.out.join("away/.git");
        // `.git` itself, and a folder on the way to the one it names.
        for name in ["linked", "through"] {
            fs::create_dir_all(lab.ws.join(name)).unwrap();
        }
        let (linked, through) = (lab.ws.join("linked"), lab.ws.join("through"));
        folder_link::make(&away, &linked.join(".git"));
        folder_link::make(&lab.out.join("away"), &through.join("door"));
        write(&through.join(".git"), "gitdir: door/.git/worktrees/wt\n");
        write(
            &away.join("worktrees/wt/gitdir"),
            &text(&through.join(".git")),
        );
        for dir in [&linked, &through] {
            for p in lab.asked_for(dir) {
                assert!(p.starts_with(&lab.ws), "{}", p.display());
                // Nothing below a link either.
                assert!(!p.starts_with(linked.join(".git/HEAD")));
                assert!(!p.starts_with(through.join("door/.git")));
            }
            assert_eq!(lab.files().repo(dir).unwrap_err(), GitError::NotFollowed);
            assert_eq!(&lab.files().repo_root(dir), dir);
        }
        assert_eq!(lab.files().project_name(&linked), "linked");
        // A worktree reached through a link is not looked at.
        let repo = lab.ws.join("repo");
        write(
            &repo.join(".git/worktrees/wt/gitdir"),
            &text(&through.join("door/.git")),
        );
        let common = lab.files().repo(&repo).unwrap().common_dir;
        assert!(lab.files().worktrees(&common).elsewhere);
    }

    #[test]
    fn nothing_above_the_folder_given_is_asked_for() {
        let lab = Lab::new();
        let sub = lab.ws.join("repo/sub");
        fs::create_dir_all(&sub).unwrap();
        let files = GitFiles::within(std::slice::from_ref(&sub));
        assert_eq!(files.repo_root(&sub), sub);
        assert_eq!(files.project_name(&sub), "sub");
        assert_eq!(files.repo(&sub).unwrap_err(), GitError::NotARepository);
    }

    #[test]
    fn a_worktree_whose_files_do_not_agree_is_not_followed() {
        let lab = Lab::new();
        let wt = lab.ws.join("wt");
        let admin = lab.ws.join("repo/.git/worktrees/wt");
        let refused = || lab.files().repo(&wt).err() == Some(GitError::NotFollowed);
        // It names another worktree, or nothing.
        write(&admin.join("gitdir"), &text(&lab.ws.join("other/.git")));
        assert!(refused());
        fs::remove_file(admin.join("gitdir")).unwrap();
        assert!(refused());
        write(&admin.join("gitdir"), &text(&wt.join(".git")));
        write(&admin.join("commondir"), "..");
        assert!(refused());
        write(&admin.join("commondir"), "../..");
        assert!(!refused());
        // A submodule has no `worktrees` in its place.
        write(&lab.ws.join("repo/.git/modules/wt/HEAD"), "x");
        write(&wt.join(".git"), "gitdir: ../repo/.git/modules/wt");
        assert!(refused());
        // Over the limit.
        let long = "x".repeat(usize::try_from(MAX_LINE_FILE).unwrap());
        write(&wt.join(".git"), &format!("gitdir: {long}"));
        assert!(refused());
    }

    #[test]
    fn the_rules_of_a_path_as_text() {
        let place = |volume: &str, names: &[&str]| Place {
            volume: volume.to_owned(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        };
        let here = place("C:", &["ws", "wt"]);
        let on_windows = [
            ("a/b", Some(&["ws", "wt", "a", "b"][..])),
            (r"..\repo\.git", Some(&["ws", "repo", ".git"][..])),
            ("C:/ws/repo", Some(&["ws", "repo"][..])),
            (r"C:\ws\.\repo\", Some(&["ws", "repo"][..])),
            ("../../../x", None),
            ("C:x", None),
            ("/ws/repo", None),
            (r"\ws\repo", None),
            ("//server/share/x", None),
            (r"\\server\share\x", None),
            (r"\/server/share/x", None),
            (r"\\?\C:\ws", None),
            (r"\\.\C:\ws", None),
            (r"\??\C:\ws", None),
            ("a/b:stream", None),
            ("a/NUL", None),
            ("a/com1.txt", None),
            ("a/b. ", None),
        ];
        for (text, names) in on_windows {
            let expected = names.map(|n| place("C:", n));
            assert_eq!(here.join(text, true), expected, "{text}");
        }
        let root = place("C:", &["ws"]);
        let other = here.join("D:/ws/repo", true).unwrap();
        assert_eq!(other.under(&root, true), None);
        let cased = here.join("c:/WS/Repo", true).unwrap();
        assert_eq!(cased.under(&root, true), Some(&["Repo".to_owned()][..]));
        let near = here.join("C:/ws2/repo", true).unwrap();
        assert_eq!(near.under(&root, true), None);

        let here = place("", &["ws", "wt"]);
        for (text, names) in [
            ("/ws/repo", Some(&["ws", "repo"][..])),
            ("../repo", Some(&["ws", "repo"][..])),
            ("//server/share", None),
            (r"\\server\share", None),
            ("/../x", None),
        ] {
            let expected = names.map(|n| place("", n));
            assert_eq!(here.join(text, false), expected, "{text}");
        }
        let cased = here.join("/WS/repo", false).unwrap();
        assert_eq!(cased.under(&place("", &["ws"]), false), None);
    }

    #[test]
    fn the_config_is_read_as_git_does() {
        let url = |t: &str| ConfigText::parse(t).origin_url;
        for (text, expected) in [
            ("[remote \"origin\"]\nurl = a/b.git", Some("a/b.git")),
            ("[REMOTE \"origin\"] URL=a/b # c", Some("a/b")),
            ("[remote \"Origin\"]\nurl = a/b", None),
            ("[remote.origin]\nurl = a/b", Some("a/b")),
            ("[remote \"origin\"]\nurl = \"a #b\" ; c", Some("a #b")),
            ("[remote \"origin\"]\nurl = a/\\\n  b", Some("a/  b")),
            (
                "[remote \"origin\"]\nurl = a\n[x]\nurl = c\n[remote \"origin\"]\nurl = b",
                Some("b"),
            ),
            ("[remote \"origin\"]\n; url = a\npushurl = b", None),
            ("[remote \"origin\"]\nurl =", None),
            ("[remote \"origin\"\nurl = a", None),
        ] {
            assert_eq!(url(text).as_deref(), expected, "{text}");
        }
        for text in [
            "[include]\npath = x",
            "[Include] Path = x",
            "[includeIf \"gitdir:~/x/\"]\n\tpath = x",
        ] {
            assert!(ConfigText::parse(text).includes, "{text}");
        }
        assert!(!ConfigText::parse("[core]\npath = include").includes);
    }

    #[test]
    fn only_a_branch_or_a_commit_is_a_head() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        for (text, expected) in [
            ("ref: refs/heads/main\n", Head::Branch("main".into())),
            (
                "ref: refs/heads/feat/x-1\n",
                Head::Branch("feat/x-1".into()),
            ),
            (sha1, Head::Detached),
            ("ref: refs/heads/.invalid\n", Head::Unknown),
            ("ref: refs/tags/v1\n", Head::Unknown),
            ("ref: refs/heads/a b\n", Head::Unknown),
            ("ref: refs/heads/a\nsecret", Head::Unknown),
            ("ref: refs/heads/../../x", Head::Unknown),
            ("secret", Head::Unknown),
            ("", Head::Unknown),
        ] {
            assert_eq!(head_of(Some(text)), expected, "{text}");
        }
        assert_eq!(head_of(None), Head::Unknown);
    }
}
