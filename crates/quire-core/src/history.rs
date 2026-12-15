//! History of a spec folder through the system `git`, read-only (HIS-01..HIS-06; TD-31).
//!
//! Only a closed list of reading subcommands runs, always with the hardening of TD-31 (see
//! `gitcmd`): no pager, editor, credential prompt, external diff, textconv, fsmonitor, signature
//! check or optional locks, and never a comparison against the worktree (the current version is
//! read from disk by the app), so `git` has no reason to touch `.git/index`. Nothing is
//! downloaded: a partial clone is only read with a `git` that can be told not to
//! (`History::open`). Hashes and paths are validated before `git` is called and paths always go
//! after `--`. Every call has a timeout and an output cap, and can be cancelled;
//! a log that times out returns what arrived before.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::gitcmd::{self, CloneKind};

/// The only subcommands this module runs.
const ALLOWED: [&str; 7] = [
    "log",
    "show",
    "cat-file",
    "diff-tree",
    "diff",
    "rev-parse",
    "ls-tree",
];

/// Spike T6: 5 s per call (the v0.1 default) covers the walk of 200 000 commits.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
/// Output cap per call.
pub const MAX_OUTPUT: usize = 16 * 1024 * 1024;
/// Commits per page of the log (HIS-01).
pub const PAGE: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HistoryError {
    #[error("git is not installed or not on PATH")]
    NotInstalled,
    #[error("not inside a git repository")]
    NotARepository,
    #[error("git did not answer in {secs} s")]
    Timeout { secs: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("git output passed {MAX_OUTPUT} bytes")]
    TooLarge,
    #[error("not a commit hash: {0}")]
    InvalidHash(String),
    #[error("not a path inside the repository: {0}")]
    InvalidPath(String),
    #[error("commit not found: {0}")]
    NotFound(String),
    #[error("{prefix} matches several commits: {}", candidates.join(", "))]
    Ambiguous {
        prefix: String,
        candidates: Vec<String>,
    },
    /// A partial clone without the content, which is never downloaded.
    #[error("the content is not on this machine: {0}")]
    NotLocal(String),
    #[error("the repository uses Git config includes")]
    ConfigIncludes,
    #[error("could not check the repository's Git config without following includes")]
    ConfigNotChecked,
    /// A partial clone, and a `git` that could download what it left out.
    #[error(
        "this is a partial clone: the history needs git {} or newer, {}",
        gitcmd::MIN_GIT,
        found_text(found)
    )]
    PartialCloneOldGit { found: Option<String> },
    /// The repository could be a partial clone, and this `git` could download.
    #[error(
        "could not check that this clone is complete: the history needs git {} or newer, {}",
        gitcmd::MIN_GIT,
        found_text(found)
    )]
    CloneNotChecked { found: Option<String> },
    #[error("git failed: {0}")]
    Failed(String),
}

/// The end of the message of a refusal. The interface reads the version from it.
fn found_text(found: &Option<String>) -> String {
    match found {
        Some(version) => format!("found {version}"),
        None => "the installed version could not be read".to_owned(),
    }
}

impl HistoryError {
    /// Stable code the UI translates (DEB-02).
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotInstalled => "git_missing",
            Self::NotARepository => "not_a_repository",
            Self::Timeout { .. } => "git_timeout",
            Self::Cancelled => "cancelled",
            Self::TooLarge => "git_output_too_large",
            Self::InvalidHash(_) => "invalid_hash",
            Self::InvalidPath(_) => "invalid_path",
            Self::NotFound(_) => "commit_not_found",
            Self::Ambiguous { .. } => "ambiguous_hash",
            Self::NotLocal(_) => "content_not_local",
            Self::ConfigIncludes => "git_config_includes",
            Self::ConfigNotChecked => "git_config_not_checked",
            Self::PartialCloneOldGit { .. } => "partial_clone_old_git",
            Self::CloneNotChecked { .. } => "clone_not_checked",
            Self::Failed(_) => "git_failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Commit {
    pub hash: String,
    pub short: String,
    /// Author date, seconds since the epoch.
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub time: i64,
    pub author: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LogPage {
    pub commits: Vec<Commit>,
    /// A full page came back: there may be more (HIS-01).
    pub more: bool,
    /// The timeout cut the walk: these are the commits that arrived (HIS-06).
    pub partial: bool,
    /// Shallow clone: history ends early (edge case).
    pub shallow: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ChangeStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Change {
    pub status: ChangeStatus,
    /// Path from the repository root, with `/`.
    pub path: String,
    pub old_path: Option<String>,
}

/// A file of the spec folder before and after a change; `None` when absent or binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FileVersions {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    /// The content of a side is not on this machine (partial clone): that side is `None`.
    pub not_local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CommitDetail {
    pub commit: Commit,
    pub body: String,
    /// Every file the commit changed.
    pub files: Vec<Change>,
    /// Contents before and after for the files of the spec folder (HIS-04).
    pub spec_files: Vec<FileVersions>,
}

/// Cancels a running call (HIS-06): the process is killed at the next check.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A file read from a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Content {
    Text(String),
    /// Not in the commit, or not text.
    Absent,
    /// In the commit, but its content is not on this machine.
    NotLocal,
}

impl Content {
    fn text(self) -> Option<String> {
        match self {
            Self::Text(t) => Some(t),
            Self::Absent | Self::NotLocal => None,
        }
    }
}

/// `git` stopped because an object is not in the repository: what a partial clone without its
/// files or its trees answers, with the download off or stopped by the list of transports
/// (`LC_ALL=C` keeps it stable).
fn is_not_local(stderr: &str) -> bool {
    stderr.lines().any(|l| {
        l.ends_with("from promisor remote")
            || l.starts_with("fatal: unable to read ")
            || l.starts_with("fatal: not a tree object")
            || (l.starts_with("fatal: transport '") && l.ends_with("' not allowed"))
    })
}

struct Output {
    stdout: Vec<u8>,
    timed_out: bool,
}

/// A validated commit hash or prefix: 4 to 40 hexadecimal digits.
fn check_hash(h: &str) -> Result<&str, HistoryError> {
    let ok = (4..=40).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit());
    if ok {
        Ok(h)
    } else {
        Err(HistoryError::InvalidHash(h.to_owned()))
    }
}

/// A validated relative path with `/`, without `..`, root, prefix or a leading `-`.
fn check_path(p: &str) -> Result<String, HistoryError> {
    let bad = || HistoryError::InvalidPath(p.to_owned());
    let unix = p.replace('\\', "/");
    if unix.is_empty()
        || unix.starts_with('-')
        || unix.starts_with('/')
        || unix.contains('\0')
        || unix.as_bytes().get(1) == Some(&b':')
    {
        return Err(bad());
    }
    let mut parts = Vec::new();
    for c in Path::new(&unix).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return Err(bad()),
        }
    }
    if parts.is_empty() {
        return Err(bad());
    }
    Ok(parts.join("/"))
}

/// The folder of a spec, relative to its repository root, as `git` wants it.
pub fn folder_in_repo(repo_root: &Path, folder: &Path) -> Result<String, HistoryError> {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let rel = canon(folder)
        .strip_prefix(canon(repo_root))
        .map(Path::to_path_buf)
        .map_err(|_| HistoryError::InvalidPath(folder.display().to_string()))?;
    check_path(&rel.to_string_lossy())
}

fn text_of(bytes: &[u8]) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

/// A repository [`History::open`] let through. Only that makes one, and every reading call takes
/// one, so no content is read before the check.
#[derive(Clone, Copy)]
struct Repo<'a>(&'a Path);

/// Read-only `git` for one repository at a time.
#[derive(Debug, Clone)]
pub struct History {
    binary: PathBuf,
    timeout: Duration,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub fn new() -> Self {
        Self {
            binary: "git".into(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Uses a specific binary (tests use a missing one and one that sleeps).
    pub fn with_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Lets a repository be read when nothing can be downloaded by reading it: it is not a
    /// partial clone, whatever the version of `git`, or this `git` never downloads
    /// ([`gitcmd::blocks_lazy_fetch`]). Otherwise nothing is read from it, also when the answer
    /// is not known.
    ///
    /// Every operation asks again, so a repository that became partial or a `git` that was
    /// replaced is seen. The version is only asked when the first answer is not "complete".
    fn open<'a>(&self, repo: &'a Path, cancel: &Cancel) -> Result<Repo<'a>, HistoryError> {
        let kind = self.clone_kind(repo, cancel)?;
        match kind {
            CloneKind::Full => return Ok(Repo(repo)),
            CloneKind::Includes => return Err(HistoryError::ConfigIncludes),
            CloneKind::Partial | CloneKind::Unknown => {}
        }
        let found = match self.exec(repo, &["--version"], None, cancel) {
            Ok(out) if out.timed_out => return Err(self.timeout_error()),
            Ok(out) => gitcmd::version_text(&out.stdout),
            Err(e @ (HistoryError::NotInstalled | HistoryError::Cancelled)) => return Err(e),
            Err(_) => None,
        };
        if found.as_deref().is_some_and(gitcmd::blocks_lazy_fetch) {
            return if kind == CloneKind::Partial {
                Ok(Repo(repo))
            } else {
                Err(HistoryError::ConfigNotChecked)
            };
        }
        Err(match kind {
            CloneKind::Partial => HistoryError::PartialCloneOldGit { found },
            _ => HistoryError::CloneNotChecked { found },
        })
    }

    /// What the configuration of `repo` says about its objects. A check that fails or takes too
    /// long is [`CloneKind::Unknown`]; the errors left are the ones that end any call.
    fn clone_kind(&self, repo: &Path, cancel: &Cancel) -> Result<CloneKind, HistoryError> {
        match self.exec(repo, &gitcmd::CLONE_KIND_ARGS, None, cancel) {
            Ok(out) if !out.timed_out => Ok(gitcmd::clone_kind(&out.stdout)),
            Err(
                e @ (HistoryError::NotInstalled
                | HistoryError::Cancelled
                | HistoryError::NotARepository),
            ) => Err(e),
            Ok(_) | Err(_) => Ok(CloneKind::Unknown),
        }
    }

    /// Runs one allowed subcommand in `repo`. `stdin` feeds `cat-file --batch`.
    fn run(
        &self,
        repo: Repo<'_>,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        cancel: &Cancel,
    ) -> Result<Output, HistoryError> {
        if !args.first().is_some_and(|a| ALLOWED.contains(a)) {
            return Err(HistoryError::Failed(format!(
                "subcommand not allowed: {args:?}"
            )));
        }
        self.exec(repo.0, args, stdin, cancel)
    }

    /// Runs `git` with the timeout and the output cap. Only for `run` and the check of `open`.
    fn exec(
        &self,
        repo: &Path,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        cancel: &Cancel,
    ) -> Result<Output, HistoryError> {
        let mut child = gitcmd::command(&self.binary, repo)
            .args(args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => HistoryError::NotInstalled,
                _ => HistoryError::Failed(e.to_string()),
            })?;
        if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = pipe.write_all(&bytes);
            });
        }
        let stdout = child.stdout.take().map(|mut s| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 64 * 1024];
                let mut over = false;
                loop {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) if buf.len() + n <= MAX_OUTPUT => buf.extend_from_slice(&chunk[..n]),
                        Ok(_) => over = true,
                    }
                }
                (buf, over)
            })
        });
        let stderr = child.stderr.take().map(|mut s| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let _ = s.read_to_string(&mut buf);
                buf
            })
        });
        let deadline = Instant::now() + self.timeout;
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if cancel.is_cancelled() => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(HistoryError::Cancelled);
                }
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                Err(e) => return Err(HistoryError::Failed(e.to_string())),
            }
        };
        let (out, over) = stdout.and_then(|h| h.join().ok()).unwrap_or_default();
        let err = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
        if over {
            return Err(HistoryError::TooLarge);
        }
        match status {
            None => Ok(Output {
                stdout: out,
                timed_out,
            }),
            Some(s) if s.success() => Ok(Output {
                stdout: out,
                timed_out: false,
            }),
            Some(_) if err.contains("not a git repository") => Err(HistoryError::NotARepository),
            Some(_) if is_not_local(&err) => Err(HistoryError::NotLocal(err.trim().to_owned())),
            Some(_) => Err(HistoryError::Failed(err.trim().to_owned())),
        }
    }

    /// A `--name-status` call that looks for renames. Telling a rename reads the files, so in a
    /// partial clone it can need content that is not here: then it runs again without renames (a
    /// renamed file shows as deleted and added), which needs only the trees.
    fn name_status(
        &self,
        repo: Repo<'_>,
        args: &[&str],
        cancel: &Cancel,
    ) -> Result<Vec<Change>, HistoryError> {
        let with = |renames: &'static str| {
            let mut all = vec![args[0], renames];
            all.extend_from_slice(&args[1..]);
            self.run_whole(repo, &all, None, cancel)
        };
        let out = match with("-M") {
            Err(HistoryError::NotLocal(_)) => with("--no-renames")?,
            other => other?,
        };
        Ok(parse_name_status(&out))
    }

    /// `run`, where a timeout is an error.
    fn run_whole(
        &self,
        repo: Repo<'_>,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        cancel: &Cancel,
    ) -> Result<Vec<u8>, HistoryError> {
        let out = self.run(repo, args, stdin, cancel)?;
        if out.timed_out {
            return Err(self.timeout_error());
        }
        Ok(out.stdout)
    }

    fn timeout_error(&self) -> HistoryError {
        HistoryError::Timeout {
            secs: self.timeout.as_secs(),
        }
    }

    pub fn is_shallow(&self, repo: &Path, cancel: &Cancel) -> Result<bool, HistoryError> {
        self.shallow(self.open(repo, cancel)?, cancel)
    }

    fn shallow(&self, repo: Repo<'_>, cancel: &Cancel) -> Result<bool, HistoryError> {
        let out = self.run_whole(
            repo,
            &["rev-parse", "--is-shallow-repository"],
            None,
            cancel,
        )?;
        Ok(String::from_utf8_lossy(&out).trim() == "true")
    }

    /// One page of the commits that touched `folder` (HIS-01): newest first, from `HEAD`.
    pub fn log(
        &self,
        repo: &Path,
        folder: &str,
        page: usize,
        cancel: &Cancel,
    ) -> Result<LogPage, HistoryError> {
        let folder = check_path(folder)?;
        let repo = self.open(repo, cancel)?;
        let skip = format!("--skip={}", page * PAGE);
        let max = format!("--max-count={PAGE}");
        let out = self.run(
            repo,
            &[
                "log",
                &max,
                &skip,
                "-z",
                "--format=%H%x1f%h%x1f%at%x1f%an%x1f%s",
                "--",
                &folder,
            ],
            None,
            cancel,
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut records: Vec<&str> = text.split('\0').filter(|r| !r.is_empty()).collect();
        if out.timed_out && !text.ends_with('\0') {
            // The last record may be cut in the middle.
            records.pop();
        }
        let commits: Vec<Commit> = records.iter().filter_map(|r| parse_commit(r)).collect();
        Ok(LogPage {
            more: commits.len() == PAGE,
            commits,
            partial: out.timed_out,
            shallow: self.shallow(repo, cancel).unwrap_or(false),
        })
    }

    /// Full hash of a commit given a prefix (HIS-04): not found and ambiguous are their own
    /// errors, so the UI can say which.
    pub fn resolve(
        &self,
        repo: &Path,
        prefix: &str,
        cancel: &Cancel,
    ) -> Result<String, HistoryError> {
        check_hash(prefix)?;
        self.resolve_in(self.open(repo, cancel)?, prefix, cancel)
    }

    fn resolve_in(
        &self,
        repo: Repo<'_>,
        prefix: &str,
        cancel: &Cancel,
    ) -> Result<String, HistoryError> {
        let prefix = check_hash(prefix)?.to_ascii_lowercase();
        let spec = format!("{prefix}^{{commit}}");
        match self.run_whole(
            repo,
            &["rev-parse", "--verify", "--quiet", &spec],
            None,
            cancel,
        ) {
            Ok(out) => return Ok(String::from_utf8_lossy(&out).trim().to_owned()),
            // A full hash that is not here, in a partial clone: not found, like in a full one.
            Err(HistoryError::Failed(_) | HistoryError::NotLocal(_)) => {}
            Err(e) => return Err(e),
        }
        // Not unique or missing: list every object with the prefix and keep the commits.
        let objects = match self.run_whole(
            repo,
            &["rev-parse", &format!("--disambiguate={prefix}")],
            None,
            cancel,
        ) {
            Ok(out) => String::from_utf8_lossy(&out).into_owned(),
            Err(HistoryError::Failed(_)) => String::new(),
            Err(e) => return Err(e),
        };
        let objects: Vec<&str> = objects
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if objects.is_empty() {
            return Err(HistoryError::NotFound(prefix));
        }
        let input: String = objects.iter().map(|o| format!("{o}\n")).collect();
        let types = match self.run_whole(
            repo,
            &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
            Some(input.into_bytes()),
            cancel,
        ) {
            Err(HistoryError::NotLocal(_)) => return Err(HistoryError::NotFound(prefix)),
            other => other?,
        };
        let commits: Vec<String> = String::from_utf8_lossy(&types)
            .lines()
            .filter_map(|l| l.strip_suffix(" commit").map(str::to_owned))
            .collect();
        match commits.len() {
            0 => Err(HistoryError::NotFound(prefix)),
            1 => Ok(commits[0].clone()),
            _ => Err(HistoryError::Ambiguous {
                prefix,
                candidates: commits,
            }),
        }
    }

    /// Contents of `paths` (from the repository root) in `commit`, one entry per path; `None`
    /// when the file is not in the commit or is binary (HIS-02). A file whose content is not on
    /// this machine is an error: "not there" would be a wrong answer.
    pub fn files_at(
        &self,
        repo: &Path,
        commit: &str,
        paths: &[String],
        cancel: &Cancel,
    ) -> Result<Vec<Option<String>>, HistoryError> {
        check_hash(commit)?;
        for p in paths {
            check_path(p)?;
        }
        self.files_in(self.open(repo, cancel)?, commit, paths, cancel)
    }

    fn files_in(
        &self,
        repo: Repo<'_>,
        commit: &str,
        paths: &[String],
        cancel: &Cancel,
    ) -> Result<Vec<Option<String>>, HistoryError> {
        self.contents_at(repo, commit, paths, cancel)?
            .into_iter()
            .zip(paths)
            .map(|(content, path)| match content {
                Content::NotLocal => Err(HistoryError::NotLocal(format!("{commit}:{path}"))),
                other => Ok(other.text()),
            })
            .collect()
    }

    /// `files_at`, telling apart the files whose content is not on this machine.
    fn contents_at(
        &self,
        repo: Repo<'_>,
        commit: &str,
        paths: &[String],
        cancel: &Cancel,
    ) -> Result<Vec<Content>, HistoryError> {
        let commit = check_hash(commit)?;
        let mut input = String::new();
        for p in paths {
            input.push_str(&format!("{commit}:{}\n", check_path(p)?));
        }
        let out = match self.run_whole(
            repo,
            &["cat-file", "--batch"],
            Some(input.into_bytes()),
            cancel,
        ) {
            // Some versions give up on the whole batch at the first file that is not here: ask
            // for one at a time, so the others still show.
            Err(HistoryError::NotLocal(_)) if paths.len() > 1 => {
                let mut all = Vec::with_capacity(paths.len());
                for p in paths {
                    all.extend(self.contents_at(repo, commit, std::slice::from_ref(p), cancel)?);
                }
                return Ok(all);
            }
            Err(HistoryError::NotLocal(_)) => return Ok(vec![Content::NotLocal]),
            other => other?,
        };
        // `<oid> <type> <size>\n<content>\n` or `<object> missing\n`, one per input line.
        let mut result = Vec::with_capacity(paths.len());
        let mut missing = Vec::new();
        let mut at = 0;
        for (i, _) in paths.iter().enumerate() {
            let Some(nl) = out[at..].iter().position(|b| *b == b'\n') else {
                result.push(Content::Absent);
                continue;
            };
            let header = String::from_utf8_lossy(&out[at..at + nl]).into_owned();
            at += nl + 1;
            // Before the fields: the name in the answer can have spaces.
            if header.ends_with(" missing") {
                missing.push(i);
                result.push(Content::Absent);
                continue;
            }
            let fields: Vec<&str> = header.split(' ').collect();
            match fields.as_slice() {
                [_, kind, size] => {
                    let size: usize = size.parse().unwrap_or(0);
                    let end = (at + size).min(out.len());
                    let body = &out[at..end];
                    at = (end + 1).min(out.len());
                    result.push(match text_of(body) {
                        Some(t) if *kind == "blob" => Content::Text(t),
                        _ => Content::Absent,
                    });
                }
                _ => result.push(Content::Absent),
            }
        }
        // `missing` covers both a file that is not in the commit and one whose content is not
        // here. The tree of the commit tells them apart.
        if !missing.is_empty() {
            let wanted: Vec<&String> = missing.iter().map(|i| &paths[*i]).collect();
            let listed = self.blobs_in(repo, commit, &wanted, cancel)?;
            for i in missing {
                if listed
                    .as_ref()
                    .is_none_or(|l| check_path(&paths[i]).is_ok_and(|p| l.contains(&p)))
                {
                    result[i] = Content::NotLocal;
                }
            }
        }
        Ok(result)
    }

    /// Which of `paths` (from the repository root) are files in `commit`; `None` when the trees
    /// that would tell are not on this machine either.
    fn blobs_in(
        &self,
        repo: Repo<'_>,
        commit: &str,
        paths: &[&String],
        cancel: &Cancel,
    ) -> Result<Option<Vec<String>>, HistoryError> {
        let paths: Vec<String> = paths
            .iter()
            .map(|p| check_path(p))
            .collect::<Result<_, _>>()?;
        let mut args = vec!["ls-tree", "-z", "--full-tree", commit, "--"];
        args.extend(paths.iter().map(String::as_str));
        match self.run_whole(repo, &args, None, cancel) {
            // `<mode> <type> <oid>\t<path>\0`
            Ok(out) => Ok(Some(
                String::from_utf8_lossy(&out)
                    .split('\0')
                    .filter_map(|l| l.split_once('\t'))
                    .filter(|(meta, _)| meta.split(' ').nth(1) == Some("blob"))
                    .map(|(_, path)| path.to_owned())
                    .collect(),
            )),
            Err(HistoryError::NotLocal(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Files of `folder` that differ between two commits, or between a commit and the disk
    /// when `to` is `None` (HIS-03). The disk side is read by the app, never by `git`.
    pub fn changes(
        &self,
        repo: &Path,
        from: &str,
        to: Option<&str>,
        folder: &str,
        cancel: &Cancel,
    ) -> Result<Vec<Change>, HistoryError> {
        let folder = check_path(folder)?;
        let from = check_hash(from)?;
        let to = to.map(check_hash).transpose()?;
        let root = repo;
        let repo = self.open(root, cancel)?;
        if let Some(to) = to {
            return self.name_status(
                repo,
                &[
                    "diff",
                    "--name-status",
                    "-z",
                    "--no-ext-diff",
                    "--no-textconv",
                    from,
                    to,
                    "--",
                    &folder,
                ],
                cancel,
            );
        }
        // Commit against the disk: the folder's files in the commit and on disk, compared by
        // content (line ends folded, so a CRLF checkout of an LF file is not a change).
        let listed = self.run_whole(
            repo,
            &["ls-tree", "-r", "-z", "--name-only", from, "--", &folder],
            None,
            cancel,
        )?;
        let in_commit: Vec<String> = String::from_utf8_lossy(&listed)
            .split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let old = self.files_in(repo, from, &in_commit, cancel)?;
        let fold = |s: &str| s.replace("\r\n", "\n");
        let mut out = Vec::new();
        for (path, before) in in_commit.iter().zip(old) {
            // Through the scope reader (C4a, SCP-02, SCP-05): a file that leads out of the
            // worktree is never read, and counts as gone like a file that cannot be read.
            match crate::scope::read(root, &root.join(path)) {
                Err(_) => out.push(Change {
                    status: ChangeStatus::Deleted,
                    path: path.clone(),
                    old_path: None,
                }),
                Ok(now) => {
                    let same = match (before, text_of(&now)) {
                        (Some(b), Some(n)) => fold(&b) == fold(&n),
                        _ => false,
                    };
                    if !same {
                        out.push(Change {
                            status: ChangeStatus::Modified,
                            path: path.clone(),
                            old_path: None,
                        });
                    }
                }
            }
        }
        // New files are listed the way the scan lists a spec folder (C4a): a link out of the
        // worktree, or a folder that leads out of it, contributes no name. Git does not track a
        // special file, so it is not a new one either.
        let listing = crate::scan::list(root, &root.join(&folder));
        for name in listing.files {
            if listing.special.contains(&name) {
                continue;
            }
            let path = format!("{folder}/{name}");
            if !in_commit.contains(&path) {
                out.push(Change {
                    status: ChangeStatus::Added,
                    path,
                    old_path: None,
                });
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    /// A commit by hash or prefix, with its files and, for the files of `folder`, the contents
    /// before and after (HIS-04).
    pub fn commit(
        &self,
        repo: &Path,
        prefix: &str,
        folder: &str,
        cancel: &Cancel,
    ) -> Result<CommitDetail, HistoryError> {
        let folder = check_path(folder)?;
        check_hash(prefix)?;
        let repo = self.open(repo, cancel)?;
        let hash = self.resolve_in(repo, prefix, cancel)?;
        let meta = self.run_whole(
            repo,
            &[
                "show",
                "--no-patch",
                // Without a patch `show` still looks for renames, which reads the files.
                "--no-renames",
                "--format=%H%x1f%h%x1f%at%x1f%an%x1f%s%x1f%b",
                &hash,
            ],
            None,
            cancel,
        )?;
        let meta = String::from_utf8_lossy(&meta).into_owned();
        let commit = parse_commit(meta.trim_end())
            .ok_or_else(|| HistoryError::Failed("unexpected git show output".into()))?;
        let body = meta
            .splitn(6, '\u{1f}')
            .nth(5)
            .unwrap_or("")
            .trim()
            .to_owned();
        let files = self.name_status(
            repo,
            &[
                "diff-tree",
                "-r",
                "-z",
                "--name-status",
                "--no-commit-id",
                "--root",
                &hash,
            ],
            cancel,
        )?;
        let prefix_dir = format!("{folder}/");
        let mine: Vec<&Change> = files
            .iter()
            .filter(|c| c.path.starts_with(&prefix_dir))
            .collect();
        let parent = match self.run_whole(
            repo,
            &["rev-parse", "--verify", "--quiet", &format!("{hash}^")],
            None,
            cancel,
        ) {
            Ok(p) => Some(String::from_utf8_lossy(&p).trim().to_owned()),
            Err(HistoryError::Failed(_)) => None,
            Err(e) => return Err(e),
        };
        let after_paths: Vec<String> = mine.iter().map(|c| c.path.clone()).collect();
        let before_paths: Vec<String> = mine
            .iter()
            .map(|c| c.old_path.clone().unwrap_or_else(|| c.path.clone()))
            .collect();
        let after = self.contents_at(repo, &hash, &after_paths, cancel)?;
        let before = match &parent {
            Some(p) => self.contents_at(repo, p, &before_paths, cancel)?,
            None => vec![Content::Absent; before_paths.len()],
        };
        let spec_files = mine
            .iter()
            .zip(before.into_iter().zip(after))
            .map(|(c, (before, after))| FileVersions {
                path: c.path.clone(),
                not_local: [&before, &after].contains(&&Content::NotLocal),
                before: before.text(),
                after: after.text(),
            })
            .collect();
        Ok(CommitDetail {
            commit,
            body,
            files,
            spec_files,
        })
    }
}

fn parse_commit(record: &str) -> Option<Commit> {
    let mut f = record.trim_start_matches('\n').split('\u{1f}');
    Some(Commit {
        hash: f.next()?.to_owned(),
        short: f.next()?.to_owned(),
        time: f.next()?.parse().ok()?,
        author: f.next()?.to_owned(),
        subject: f.next()?.to_owned(),
    })
}

/// `--name-status -z`: `X\0path\0`, or `Rnn\0old\0new\0` for renames and copies.
fn parse_name_status(out: &[u8]) -> Vec<Change> {
    let text = String::from_utf8_lossy(out);
    let mut parts = text.split('\0').filter(|s| !s.is_empty());
    let mut changes = Vec::new();
    while let Some(code) = parts.next() {
        let status = match code.chars().next() {
            Some('A') => ChangeStatus::Added,
            Some('D') => ChangeStatus::Deleted,
            Some('R' | 'C') => ChangeStatus::Renamed,
            _ => ChangeStatus::Modified,
        };
        if status == ChangeStatus::Renamed {
            let (Some(old), Some(new)) = (parts.next(), parts.next()) else {
                break;
            };
            changes.push(Change {
                status,
                path: new.to_owned(),
                old_path: Some(old.to_owned()),
            });
        } else {
            let Some(path) = parts.next() else { break };
            changes.push(Change {
                status,
                path: path.to_owned(),
                old_path: None,
            });
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_paths_are_checked() {
        assert!(check_hash("abc1234").is_ok());
        for bad in ["abc", "--all", "abc 123", "abc;rm", "HEAD", "g1234567", ""] {
            assert!(check_hash(bad).is_err(), "{bad}");
        }
        assert_eq!(
            check_path(".specs/features/a").unwrap(),
            ".specs/features/a"
        );
        assert_eq!(
            check_path(".specs\\features\\a").unwrap(),
            ".specs/features/a"
        );
        for bad in ["../x", "a/../../x", "/etc", "C:\\x", "-n", "", "a/..", "."] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn name_status_is_parsed() {
        let out = b"M\0a.md\0R100\0old.md\0new.md\0A\0b.md\0D\0c.md\0";
        let c = parse_name_status(out);
        assert_eq!(c.len(), 4);
        assert_eq!(
            (c[1].status, c[1].path.as_str(), c[1].old_path.as_deref()),
            (ChangeStatus::Renamed, "new.md", Some("old.md"))
        );
        assert_eq!(c[3].status, ChangeStatus::Deleted);
    }

    #[test]
    fn only_reading_subcommands_run() {
        let h = History::new();
        let dir = tempfile::tempdir().unwrap();
        for sub in [
            "commit", "checkout", "reset", "fetch", "gc", "status", "add",
        ] {
            let e = h
                .run(Repo(dir.path()), &[sub], None, &Cancel::default())
                .err()
                .unwrap();
            assert!(
                matches!(e, HistoryError::Failed(ref m) if m.contains("not allowed")),
                "{sub}: {e:?}"
            );
        }
    }
}
