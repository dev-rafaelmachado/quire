//! Shared helpers for integration tests.
//!
//! Every test builds its own fixture workspace with `scripts/make-fixtures.sh` in a fresh
//! temporary directory (~45 ms). Nothing is shared between tests or test processes, so tests
//! can run in parallel threads or processes and leftovers of earlier runs do not matter. The
//! script is located from `CARGO_MANIFEST_DIR`, so the working directory is irrelevant.

#![allow(dead_code, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn bash() -> PathBuf {
    if let Some(b) = std::env::var_os("QUIRE_BASH") {
        return b.into();
    }
    // On Windows, `bash` on PATH may be the WSL launcher; prefer Git Bash.
    let git_bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
    if cfg!(windows) && git_bash.exists() {
        return git_bash.to_path_buf();
    }
    PathBuf::from("bash")
}

/// `git` with a fixed identity, for every test that runs it. Without one, a command that writes a
/// commit or a reflog (clone, fast-import, `update-ref`, `symbolic-ref HEAD`) builds a default
/// e-mail from the host name, and on a host missing from `/etc/hosts` that is a DNS query, which
/// the no-network check counts.
pub fn git_command() -> Command {
    let mut cmd = Command::new("git");
    cmd.envs([
        ("GIT_AUTHOR_NAME", "Fixture"),
        ("GIT_AUTHOR_EMAIL", "fixture@example.invalid"),
        ("GIT_COMMITTER_NAME", "Fixture"),
        ("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
    ]);
    cmd
}

/// A generated fixture workspace (`<out>` in fixtures/README.md), deleted on drop.
pub struct Fixtures {
    root: PathBuf,
    _dir: tempfile::TempDir,
}

impl Fixtures {
    pub fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("quire-fixtures-")
            .tempdir()
            .expect("cannot create a temporary directory");
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/make-fixtures.sh");
        // The script accepts an empty directory and rebuilds it.
        let status = Command::new(bash())
            .arg(&script)
            .arg(dir.path())
            .status()
            .expect("failed to run scripts/make-fixtures.sh");
        assert!(status.success(), "make-fixtures.sh failed");
        let root = dir
            .path()
            .canonicalize()
            .expect("fixture workspace missing");
        Self { root, _dir: dir }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The scan path of the fixtures.
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    /// The v0.3 lab repository (`<out>/lab/acme_lab`): references, lint and history.
    pub fn lab(&self) -> PathBuf {
        self.path("lab/acme_lab")
    }

    /// The expected lint problems of the lab (`fixtures/templates/acme_lab/expected-lint.json`).
    pub fn expected_lint() -> serde_json::Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/templates/acme_lab/expected-lint.json");
        let text = std::fs::read_to_string(path).expect("expected-lint.json missing");
        serde_json::from_str(&text).expect("expected-lint.json is not JSON")
    }

    /// Canonical path of something inside the workspace.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root
            .join(rel)
            .canonicalize()
            .expect("path not in the fixtures")
    }
}
