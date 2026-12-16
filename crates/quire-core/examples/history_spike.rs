//! T6 spike (v0.3, disposable): read-only `git` on one spec folder of a large repository
//! (HIS-05, HIS-06, HIS-08).
//!
//! Generates a synthetic repository in a temporary folder with `git fast-import` (default
//! 50 000 commits over 20 000 files; the spec folder changes in 1 of every 200 commits), then
//! times the calls the history panel needs, with the hardening of TD-31, and checks that the
//! repository is byte for byte the same afterwards. Runs twice: without a commit-graph (worst
//! case) and with `commit-graph --changed-paths` written by the spike into its own copy. No real
//! data; nothing outside the temporary folder is touched.
//!
//! ```text
//! cargo run --release -p quire-core --example history_spike [-- <commits> <files> <every>]
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const SPEC: &str = ".specs/features/acme-900-history/";
const SPEC_FILES: [&str; 7] = [
    "spec.md",
    "design.md",
    "tasks.md",
    "summary.md",
    "validation.md",
    "gates.jsonl",
    "lessons.jsonl",
];
const REPS: usize = 20;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn data(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(format!("data {}\n", bytes.len()).as_bytes());
    out.extend_from_slice(bytes);
    out.push(b'\n');
}

/// The fast-import stream of the synthetic history.
fn stream(commits: usize, files: usize, every: usize) -> Vec<u8> {
    let mut rng = Rng(0x0051_ed0f_9175);
    let mut out = Vec::new();
    let ts0: u64 = 1_700_000_000;
    for c in 1..=commits {
        out.extend_from_slice(b"commit refs/heads/main\n");
        out.extend_from_slice(format!("mark :{c}\n").as_bytes());
        out.extend_from_slice(
            format!(
                "committer Quire Spike <spike@example.invalid> {} +0000\n",
                ts0 + c as u64 * 60
            )
            .as_bytes(),
        );
        data(&mut out, format!("commit {c}: synthetic change").as_bytes());
        if c > 1 {
            out.extend_from_slice(format!("from :{}\n", c - 1).as_bytes());
        }
        let mut touched: Vec<String> = Vec::new();
        if c == 1 {
            touched.extend((0..files).map(|f| format!("src/m{}/f{f}.txt", f % 97)));
            touched.extend(SPEC_FILES.iter().map(|n| format!("{SPEC}{n}")));
        } else {
            for _ in 0..1 + rng.below(3) {
                let f = rng.below(files);
                touched.push(format!("src/m{}/f{f}.txt", f % 97));
            }
            if c % every == 0 {
                touched.push(format!("{SPEC}{}", SPEC_FILES[rng.below(5)]));
            }
        }
        for path in touched {
            out.extend_from_slice(format!("M 100644 inline {path}\n").as_bytes());
            let body = format!("# {path}\n\nrevision {c} line {}\n", rng.next());
            data(
                &mut out,
                body.repeat(if path.starts_with(SPEC) { 40 } else { 2 })
                    .as_bytes(),
            );
        }
        out.push(b'\n');
    }
    out
}

/// `git` with a fixed identity: without one, clone, reset and fast-import may look the host name up
/// on the network to write the reflog.
fn git_command() -> Command {
    let mut cmd = Command::new("git");
    cmd.envs([
        ("GIT_AUTHOR_NAME", "Fixture"),
        ("GIT_AUTHOR_EMAIL", "fixture@example.invalid"),
        ("GIT_COMMITTER_NAME", "Fixture"),
        ("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
    ]);
    cmd
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = git_command().current_dir(dir).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// `git` with the hardening of TD-31 (the same flags the history module will use).
fn hardened(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
            "-c",
            "diff.external=",
            "-c",
            "color.ui=false",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .env("GIT_EDITOR", "true")
        .env("GIT_ASKPASS", "")
        .env("LC_ALL", "C");
    c
}

fn timed(dir: &Path, args: &[&str], stdin: Option<&[u8]>) -> (f64, usize) {
    let t = Instant::now();
    let mut cmd = hardened(dir);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().unwrap();
    if let Some(bytes) = stdin {
        child.stdin.take().unwrap().write_all(bytes).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (t.elapsed().as_secs_f64() * 1000.0, out.stdout.len())
}

fn measure(dir: &Path, args: &[&str], stdin: Option<&[u8]>) -> (f64, f64, usize) {
    let mut v: Vec<f64> = Vec::new();
    let mut bytes = 0;
    for _ in 0..REPS {
        let (ms, n) = timed(dir, args, stdin);
        v.push(ms);
        bytes = n;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    (at(0.5), at(0.95), bytes)
}

/// Hash of every file under `.git`, to prove the reads changed nothing.
fn snapshot(git_dir: &Path) -> BTreeMap<PathBuf, u128> {
    let mut out = BTreeMap::new();
    let mut stack = vec![git_dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.clone(),
                    xxhash_rust::xxh3::xxh3_128(&std::fs::read(&p).unwrap()),
                );
            }
        }
    }
    out
}

fn as_strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn report(label: &str, dir: &Path) {
    let before = snapshot(&dir.join(".git"));
    let log_args = |skip: usize| -> Vec<String> {
        vec![
            "log".into(),
            "--max-count=50".into(),
            format!("--skip={skip}"),
            "-z".into(),
            "--format=%H%x00%h%x00%at%x00%an%x00%s".into(),
            "--".into(),
            SPEC.into(),
        ]
    };
    let page1: Vec<String> = log_args(0);
    let page5: Vec<String> = log_args(200);
    let head = run(dir, &["rev-parse", "HEAD"]).trim().to_owned();
    let spec_commits = run(dir, &["log", "--format=%H", "--", SPEC]);
    let mid = spec_commits.lines().nth(30).unwrap().to_owned();
    let short = &mid[..7];
    let batch: String = SPEC_FILES
        .iter()
        .map(|n| format!("{mid}:{SPEC}{n}\n"))
        .collect();

    println!("\n## {label}");
    let rows: Vec<(&str, (f64, f64, usize))> = vec![
        (
            "log page 1 (50 commits of the spec folder)",
            measure(dir, &as_strs(&page1), None),
        ),
        (
            "log page 5 (--skip=200)",
            measure(dir, &as_strs(&page5), None),
        ),
        (
            "show <commit>:<spec.md>",
            measure(dir, &["show", &format!("{mid}:{SPEC}spec.md")], None),
        ),
        (
            "cat-file --batch, 7 files",
            measure(dir, &["cat-file", "--batch"], Some(batch.as_bytes())),
        ),
        (
            "diff-tree -r --name-status -z (one commit)",
            measure(
                dir,
                &[
                    "diff-tree",
                    "-r",
                    "--name-status",
                    "-z",
                    "--no-commit-id",
                    "--root",
                    &mid,
                ],
                None,
            ),
        ),
        (
            "diff --name-status, HEAD vs a spec commit, spec folder",
            measure(
                dir,
                &[
                    "diff",
                    "--name-status",
                    "-z",
                    "--no-ext-diff",
                    "--no-textconv",
                    &mid,
                    &head,
                    "--",
                    SPEC,
                ],
                None,
            ),
        ),
        (
            "rev-parse --verify <short>^{commit}",
            measure(
                dir,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{short}^{{commit}}"),
                ],
                None,
            ),
        ),
    ];
    for (name, (p50, p95, bytes)) in rows {
        println!("{name}: p50 {p50:.1} ms, p95 {p95:.1} ms, {bytes} bytes");
    }
    let after = snapshot(&dir.join(".git"));
    let changed: Vec<_> = after
        .iter()
        .filter(|(p, h)| before.get(*p) != Some(h))
        .map(|(p, _)| p.clone())
        .collect();
    let gone: Vec<_> = before
        .keys()
        .filter(|p| !after.contains_key(*p))
        .cloned()
        .collect();
    println!(
        ".git unchanged: {} ({} files; changed {:?}, removed {:?})",
        changed.is_empty() && gone.is_empty(),
        after.len(),
        changed,
        gone
    );
}

fn main() {
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let commits = *args.first().unwrap_or(&50_000);
    let files = *args.get(1).unwrap_or(&20_000);
    let every = *args.get(2).unwrap_or(&200);
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("big");
    std::fs::create_dir(&repo).unwrap();
    run(&repo, &["init", "-q", "-b", "main"]);
    let t = Instant::now();
    let s = stream(commits, files, every);
    let mut child = git_command()
        .current_dir(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&s).unwrap();
    assert!(child.wait().unwrap().success());
    run(&repo, &["reset", "-q", "--hard", "main"]);
    run(&repo, &["gc", "-q", "--aggressive", "--prune=now"]);
    let size = run(&repo, &["count-objects", "-vH"]);
    println!(
        "{} — {commits} commits, {files} files, spec folder in 1/{every} commits; built in {:.0} s; {}",
        run(&repo, &["--version"]).trim(),
        t.elapsed().as_secs_f64(),
        size.lines()
            .find(|l| l.starts_with("size-pack"))
            .unwrap_or("")
    );
    // The spike's own repository has no commit-graph unless gc wrote one; remove it for the
    // worst case, then write one with changed-path filters for the second run.
    let _ = std::fs::remove_file(repo.join(".git/objects/info/commit-graph"));
    let _ = std::fs::remove_dir_all(repo.join(".git/objects/info/commit-graphs"));
    report("without commit-graph", &repo);
    run(
        &repo,
        &["commit-graph", "write", "--reachable", "--changed-paths"],
    );
    report("with commit-graph --changed-paths", &repo);

    // Shallow clone (depth 1): what the history shows when the history is not there.
    let shallow = tmp.path().join("shallow");
    run(
        tmp.path(),
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &format!("file://{}", repo.display()),
            shallow.to_str().unwrap(),
        ],
    );
    let n = run(&shallow, &["log", "--format=%H", "--", SPEC])
        .lines()
        .count();
    let is_shallow = run(&shallow, &["rev-parse", "--is-shallow-repository"]);
    println!(
        "\n## shallow clone (--depth 1): log of the spec folder lists {n} commit(s); is-shallow-repository = {}",
        is_shallow.trim()
    );
}
