//! The one place that builds a `git` process (TD-31). Discovery ([`crate::git`]) and history
//! ([`crate::history`]) both start from here, so a protection added for one covers the other.
//!
//! What it guarantees, whatever the configuration of the repository says:
//!
//! - no program named by the configuration runs: pager, editor, credential prompt, external
//!   diff, fsmonitor, signature check;
//! - nothing is fetched. In a partial clone `git` downloads missing objects on demand.
//!   `GIT_NO_LAZY_FETCH` turns that off since Git 2.45.0 (and in the maintenance releases
//!   2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4 and 2.44.1). Older versions ignore it, so
//!   `GIT_ALLOW_PROTOCOL` also names a protocol that does not exist: those versions still start
//!   the download, and it stops before it connects to anything or starts a helper;
//! - the optional locks are not taken and `GIT_DIR`-style variables are ignored.

use std::path::Path;
use std::process::Command;

/// Prepended to every call.
const HARDENING: [&str; 13] = [
    "--no-pager",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.untrackedCache=false",
    "-c",
    "diff.external=",
    "-c",
    "color.ui=false",
    // With it on, `log` and `show` run `gpg.program` and print its output before the commit.
    "-c",
    "log.showSignature=false",
    // With it on, `log` reads files to follow renames.
    "-c",
    "log.follow=false",
];

/// `git -C dir`, hardened. The caller adds the subcommand and the pipes.
pub(crate) fn command(binary: &Path, dir: &Path) -> Command {
    let mut cmd = Command::new(binary);
    cmd.arg("-C")
        .arg(dir)
        .args(HARDENING)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "no-protocol")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .env("GIT_EDITOR", "true")
        .env("GIT_ASKPASS", "")
        .env("LC_ALL", "C")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_EXTERNAL_DIFF");
    cmd
}
