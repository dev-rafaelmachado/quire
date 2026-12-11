//! History of a spec folder through the system `git`, read-only (HIS-01..HIS-06; TD-31).
//!
//! Only a closed list of reading subcommands runs, always with the hardening of TD-31: no pager,
//! editor, credential prompt, external diff, textconv, fsmonitor or optional locks, and never a
//! comparison against the worktree (the current version is read from disk by the app), so `git`
//! has no reason to touch `.git/index`. Hashes and paths are validated before `git` is called and
//! paths always go after `--`. Every call has a timeout and an output cap, and can be cancelled;
//! a log that times out returns what arrived before.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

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

/// Prepended to every call (TD-31).
const HARDENING: [&str; 9] = [
    "--no-pager",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.untrackedCache=false",
    "-c",
    "diff.external=",
    "-c",
    "color.ui=false",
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
    #[error("git failed: {0}")]
    Failed(String),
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

    /// Runs one allowed subcommand in `repo`. `stdin` feeds `cat-file --batch`.
    fn run(
        &self,
        repo: &Path,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        cancel: &Cancel,
    ) -> Result<Output, HistoryError> {
        if !args.first().is_some_and(|a| ALLOWED.contains(a)) {
            return Err(HistoryError::Failed(format!(
                "subcommand not allowed: {args:?}"
            )));
        }
        let mut child = Command::new(&self.binary)
            .arg("-C")
            .arg(repo)
            .args(HARDENING)
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_PAGER", "cat")
            .env("GIT_EDITOR", "true")
            .env("GIT_ASKPASS", "")
            .env("LC_ALL", "C")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_EXTERNAL_DIFF")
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
            Some(_) => Err(HistoryError::Failed(err.trim().to_owned())),
        }
    }

    /// `run`, where a timeout is an error.
    fn run_whole(
        &self,
        repo: &Path,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        cancel: &Cancel,
    ) -> Result<Vec<u8>, HistoryError> {
        let out = self.run(repo, args, stdin, cancel)?;
        if out.timed_out {
            return Err(HistoryError::Timeout {
                secs: self.timeout.as_secs(),
            });
        }
        Ok(out.stdout)
    }

    pub fn is_shallow(&self, repo: &Path, cancel: &Cancel) -> Result<bool, HistoryError> {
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
            shallow: self.is_shallow(repo, cancel).unwrap_or(false),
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
        let prefix = check_hash(prefix)?.to_ascii_lowercase();
        let spec = format!("{prefix}^{{commit}}");
        match self.run_whole(
            repo,
            &["rev-parse", "--verify", "--quiet", &spec],
            None,
            cancel,
        ) {
            Ok(out) => return Ok(String::from_utf8_lossy(&out).trim().to_owned()),
            Err(HistoryError::Failed(_)) => {}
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
        let types = self.run_whole(
            repo,
            &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
            Some(input.into_bytes()),
            cancel,
        )?;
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
    /// when the file is not in the commit or is binary (HIS-02).
    pub fn files_at(
        &self,
        repo: &Path,
        commit: &str,
        paths: &[String],
        cancel: &Cancel,
    ) -> Result<Vec<Option<String>>, HistoryError> {
        let commit = check_hash(commit)?;
        let mut input = String::new();
        for p in paths {
            input.push_str(&format!("{commit}:{}\n", check_path(p)?));
        }
        let out = self.run_whole(
            repo,
            &["cat-file", "--batch"],
            Some(input.into_bytes()),
            cancel,
        )?;
        // `<oid> <type> <size>\n<content>\n` or `<object> missing\n`, one per input line.
        let mut result = Vec::with_capacity(paths.len());
        let mut at = 0;
        for _ in paths {
            let Some(nl) = out[at..].iter().position(|b| *b == b'\n') else {
                result.push(None);
                continue;
            };
            let header = String::from_utf8_lossy(&out[at..at + nl]).into_owned();
            at += nl + 1;
            let fields: Vec<&str> = header.split(' ').collect();
            match fields.as_slice() {
                [_, kind, size] => {
                    let size: usize = size.parse().unwrap_or(0);
                    let end = (at + size).min(out.len());
                    let body = &out[at..end];
                    at = (end + 1).min(out.len());
                    result.push(if *kind == "blob" { text_of(body) } else { None });
                }
                _ => result.push(None),
            }
        }
        Ok(result)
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
        if let Some(to) = to {
            let to = check_hash(to)?;
            let out = self.run_whole(
                repo,
                &[
                    "diff",
                    "--name-status",
                    "-z",
                    "-M",
                    "--no-ext-diff",
                    "--no-textconv",
                    from,
                    to,
                    "--",
                    &folder,
                ],
                None,
                cancel,
            )?;
            return Ok(parse_name_status(&out));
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
        let old = self.files_at(repo, from, &in_commit, cancel)?;
        let fold = |s: &str| s.replace("\r\n", "\n");
        let mut out = Vec::new();
        for (path, before) in in_commit.iter().zip(old) {
            // Through the scope reader (C4a, SCP-02, SCP-05): a file that leads out of the
            // worktree is never read, and counts as gone like a file that cannot be read.
            match crate::scope::read(repo, &repo.join(path)) {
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
        if let Ok(entries) = std::fs::read_dir(repo.join(&folder)) {
            for e in entries.flatten() {
                if !e.path().is_file() {
                    continue;
                }
                let path = format!("{folder}/{}", e.file_name().to_string_lossy());
                if !in_commit.contains(&path) {
                    out.push(Change {
                        status: ChangeStatus::Added,
                        path,
                        old_path: None,
                    });
                }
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
        let hash = self.resolve(repo, prefix, cancel)?;
        let meta = self.run_whole(
            repo,
            &[
                "show",
                "--no-patch",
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
        let tree = self.run_whole(
            repo,
            &[
                "diff-tree",
                "-r",
                "-z",
                "--name-status",
                "-M",
                "--no-commit-id",
                "--root",
                &hash,
            ],
            None,
            cancel,
        )?;
        let files = parse_name_status(&tree);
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
        let after = self.files_at(repo, &hash, &after_paths, cancel)?;
        let before = match &parent {
            Some(p) => self.files_at(repo, p, &before_paths, cancel)?,
            None => vec![None; before_paths.len()],
        };
        let spec_files = mine
            .iter()
            .zip(before.into_iter().zip(after))
            .map(|(c, (before, after))| FileVersions {
                path: c.path.clone(),
                before,
                after,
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
                .run(dir.path(), &[sub], None, &Cancel::default())
                .err()
                .unwrap();
            assert!(
                matches!(e, HistoryError::Failed(ref m) if m.contains("not allowed")),
                "{sub}: {e:?}"
            );
        }
    }
}
