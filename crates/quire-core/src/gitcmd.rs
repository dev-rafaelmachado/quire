//! The one place that builds a `git` process (TD-31). Discovery ([`crate::git`]) and history
//! ([`crate::history`]) both start from here, so a protection added for one covers the other.
//!
//! What every process started here has, whatever the configuration of the repository says:
//!
//! - no program named by the configuration runs: pager, editor, credential prompt, external
//!   diff, fsmonitor, signature check;
//! - the optional locks are not taken and `GIT_DIR`-style variables are ignored;
//! - system and user configuration is skipped. Callers check repository configuration with
//!   includes disabled before running commands that could follow them;
//! - the download of missing objects in a partial clone is turned off with `GIT_NO_LAZY_FETCH`,
//!   in the versions that have it ([`blocks_lazy_fetch`]). The others ignore the variable.
//!
//! So for those other versions the guarantee is a refusal, not a setting: the history reads
//! nothing from a repository that is not known to be complete ([`clone_kind`],
//! `history::History::open`). Discovery is not refused: its commands read no object, so they
//! have nothing to download.
//!
//! `GIT_ALLOW_PROTOCOL` is only a second layer, in case a repository changes between the check
//! and the read. `git` has no empty list: an empty value is a list with one empty name, and any
//! fixed name could be the one a repository uses for its remote. So each call allows a single
//! random name, which no repository can know. It is not a guarantee on its own: `git` looks at
//! the address of the remote before it checks the list.

use std::collections::hash_map::RandomState;
use std::env;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::process::Command;

/// Prepended to every call.
const HARDENING: [&str; 13] = [
    // Required, and not only to keep a pager from starting: without it `git config` first reads
    // the configuration of the repository to choose its pager (`setup_auto_pager`), with includes
    // on, before `--no-includes` counts. The check of the includes would then open the file they
    // name.
    "--no-pager",
    // Empty, not `false`: old versions (2.30.2, for one) only know the path of a program here, and
    // `diff-tree` would run the `false` of the `PATH`. Empty is off in old and new versions.
    "-c",
    "core.fsmonitor=",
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
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GIT_"))
        {
            cmd.env_remove(key);
        }
    }
    cmd.arg("-C")
        .arg(dir)
        .args(HARDENING)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        // Older Git uses these paths even when GIT_CONFIG_GLOBAL is set. On Windows,
        // leaving HOME unset can make Git probe a network home before processing arguments.
        .env("HOME", "/dev/null")
        .env("XDG_CONFIG_HOME", "/dev/null")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", unknown_protocol())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_PAGER", "cat")
        .env("GIT_EDITOR", "true")
        .env("GIT_ASKPASS", "")
        .env("LC_ALL", "C");
    cmd
}

/// A transport name that exists nowhere and is new in every call (see the module).
fn unknown_protocol() -> String {
    // `RandomState` takes its keys from the system's random source.
    let word = || RandomState::new().build_hasher().finish();
    format!("none-{:016x}{:016x}", word(), word())
}

/// The version the refusal names: from here on, every release has the switch. Also written in the
/// texts of the interface (`errors.partial_clone_old_git`, `errors.clone_not_checked`).
pub(crate) const MIN_GIT: &str = "2.45.1";

/// First release of each `2.x` series where `GIT_NO_LAZY_FETCH` stops every download. 2.45.0
/// knows the variable, but still downloads to look for renames.
const FIRST_IN_SERIES: [(u32, u32); 7] = [
    (39, 4),
    (40, 2),
    (41, 1),
    (42, 2),
    (43, 4),
    (44, 1),
    (45, 1),
];

/// What `git --version` says after `git version `, or `None` when it is not that.
pub(crate) fn version_text(stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let version = text.lines().next()?.strip_prefix("git version ")?.trim();
    (!version.is_empty()).then(|| version.chars().take(60).collect())
}

/// Whether this `git` never downloads with `GIT_NO_LAZY_FETCH=1`. A version that cannot be read
/// does not count, nor does anything that may come before the release that has it.
pub(crate) fn blocks_lazy_fetch(version: &str) -> bool {
    let Some((major, minor, patch, released)) = parse_version(version) else {
        return false;
    };
    if (major, minor) >= (2, 46) {
        return true;
    }
    major == 2
        && FIRST_IN_SERIES
            .iter()
            .any(|(m, first)| minor == *m && (patch, released) >= (*first, true))
}

/// `2.43.0`, `2.43.0.windows.1`, `2.39.5 (Apple Git-154)`, `2.45.0-rc1`: the three numbers, and
/// whether it is that release or a later build of it. Any suffix that is not known to come after
/// the release counts as before it.
fn parse_version(version: &str) -> Option<(u32, u32, u32, bool)> {
    let word = version.split_whitespace().next()?;
    let mut parts = word.splitn(3, '.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let rest = parts.next()?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (patch, suffix) = rest.split_at(digits);
    let released = suffix.is_empty()
        || suffix.strip_prefix('.').is_some_and(|s| {
            s.starts_with(|c: char| c.is_ascii_digit())
                || s.starts_with("windows.")
                || s.starts_with("vfs.")
        });
    Some((major, minor, patch.parse().ok()?, released))
}

/// What the configuration says about the objects of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloneKind {
    /// No remote promises objects: `git` has nowhere to download from on demand.
    Full,
    /// Some remote does.
    Partial,
    /// Git must not follow configuration includes during another command.
    Includes,
    /// The answer is not one this module understands.
    Unknown,
}

/// Reads clone settings and detects includes without opening their targets. This uses the same
/// repository and worktree config as the other commands. `quire.probe` comes last, so an empty
/// or incomplete answer is distinguished from a configuration with no matching settings.
pub(crate) const CLONE_KIND_ARGS: [&str; 7] = [
    "-c",
    "quire.probe=true",
    "config",
    "-z",
    "--no-includes",
    "--get-regexp",
    r"^includeif\.|^(include\.path|extensions\.partialclone|remote\.(.*\.)?(promisor|partialclonefilter)|quire\.probe)$",
];

/// Reads the answer to [`CLONE_KIND_ARGS`]: `<key>\n<value>\0`, or `<key>\0` without a value.
pub(crate) fn clone_kind(stdout: &[u8]) -> CloneKind {
    let text = String::from_utf8_lossy(stdout);
    let Some(records) = text.strip_suffix("quire.probe\ntrue\0") else {
        return CloneKind::Unknown;
    };
    let mut kind = CloneKind::Full;
    for record in records.split_terminator('\0') {
        let (key, value) = match record.split_once('\n') {
            Some((key, value)) => (key, Some(value)),
            None => (record, None),
        };
        if key == "quire.probe" {
            continue;
        }
        if key == "include.path" || key.starts_with("includeif.") {
            return CloneKind::Includes;
        }
        let name = key.rsplit('.').next().unwrap_or_default();
        match (name, value) {
            // Only the plain ways to say no; anything else is taken as yes.
            ("promisor", Some(v))
                if ["", "0", "false", "no", "off"].contains(&v.to_ascii_lowercase().as_str()) => {}
            ("promisor" | "partialclonefilter" | "partialclone", _) => kind = CloneKind::Partial,
            _ => return CloneKind::Unknown,
        }
    }
    kind
}

/// [`CLONE_KIND_ARGS`] with the address of `origin` in the same answer. Discovery needs it, and
/// this way it takes no command, and no other check, of its own.
pub(crate) const DISCOVERY_ARGS: [&str; 7] = [
    CLONE_KIND_ARGS[0],
    CLONE_KIND_ARGS[1],
    CLONE_KIND_ARGS[2],
    CLONE_KIND_ARGS[3],
    CLONE_KIND_ARGS[4],
    CLONE_KIND_ARGS[5],
    r"^includeif\.|^(include\.path|extensions\.partialclone|remote\.(.*\.)?(promisor|partialclonefilter)|remote\.origin\.url|quire\.probe)$",
];

/// Reads the answer to [`DISCOVERY_ARGS`]. The records with the address are taken out, and what
/// is left has to be a whole answer for [`clone_kind`]. The address is the one `config --get`
/// gives, the last when the key repeats; `None` when there is none, or it is empty or not UTF-8.
pub(crate) fn discovery(stdout: &[u8]) -> (CloneKind, Option<String>) {
    const KEY: &[u8] = b"remote.origin.url";
    let mut rest = Vec::with_capacity(stdout.len());
    let mut url: &[u8] = b"";
    for record in stdout.split_inclusive(|b| *b == 0) {
        match record.strip_prefix(KEY) {
            Some([b'\n', value @ .., 0]) => url = value,
            Some([0]) => url = b"",
            _ => rest.extend_from_slice(record),
        }
    }
    let url = std::str::from_utf8(url).map(str::trim).unwrap_or_default();
    // Nothing may follow the mark of a whole answer, not even an address.
    let kind = if stdout.ends_with(b"quire.probe\ntrue\0") {
        clone_kind(&rest)
    } else {
        CloneKind::Unknown
    };
    (kind, (!url.is_empty()).then(|| url.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn git(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .envs([
                ("GIT_AUTHOR_NAME", "Fixture"),
                ("GIT_AUTHOR_EMAIL", "fixture@example.invalid"),
                ("GIT_COMMITTER_NAME", "Fixture"),
                ("GIT_COMMITTER_EMAIL", "fixture@example.invalid"),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "main"]);
        dir
    }

    fn kind(repo: &Path) -> CloneKind {
        let out = command(Path::new("git"), repo)
            .args(CLONE_KIND_ARGS)
            .output()
            .unwrap();
        assert!(out.status.success());
        clone_kind(&out.stdout)
    }

    #[test]
    fn each_setting_makes_a_clone_partial() {
        for (key, value) in [
            ("extensions.partialClone", "origin"),
            ("extensions.partialClone", ""),
            ("remote.origin.promisor", "true"),
            ("remote.a.b c.promisor", "yes"),
            ("remote.origin.promisor", "2"),
            ("remote.origin.promisor", "not a yes or no"),
            ("remote.promisor", "true"),
            ("remote.origin.partialclonefilter", "blob:none"),
            ("remote.origin.partialclonefilter", ""),
            ("remote.partialclonefilter", "blob:none"),
        ] {
            let dir = repo();
            assert_eq!(kind(dir.path()), CloneKind::Full);
            git(dir.path(), &["config", key, value]);
            assert_eq!(kind(dir.path()), CloneKind::Partial, "{key}={value}");
        }
    }

    #[test]
    fn a_setting_is_seen_without_a_value_and_next_to_one_that_says_no() {
        for text in [
            "[remote \"origin\"]\n\tpromisor\n",
            "[remote \"a\"]\n\tpromisor = true\n[remote \"b\"]\n\tpromisor = false\n",
            "[remote \"a\"]\n\tpromisor = true\n\tpromisor = false\n",
            "[ReMoTe \"Two\\\\ \\\"words\\\"\"]\n\tPromisor = on\n",
        ] {
            let dir = repo();
            let file = dir.path().join(".git").join("config");
            let before = fs::read_to_string(&file).unwrap();
            fs::write(&file, format!("{before}{text}")).unwrap();
            assert_eq!(kind(dir.path()), CloneKind::Partial, "{text}");
        }
        // A name that is not UTF-8.
        let dir = repo();
        let file = dir.path().join(".git").join("config");
        let mut bytes = fs::read(&file).unwrap();
        bytes.extend_from_slice(b"[remote \"\xff\xfe\"]\n\tpromisor = true\n");
        fs::write(&file, bytes).unwrap();
        assert_eq!(kind(dir.path()), CloneKind::Partial);
    }

    #[test]
    fn config_includes_are_refused_without_reading_their_targets() {
        for key in ["include.path", "includeIf.onbranch:other.path"] {
            let dir = repo();
            git(dir.path(), &["config", key, "unused-config"]);
            assert_eq!(kind(dir.path()), CloneKind::Includes);
        }
    }

    #[test]
    fn partial_clone_settings_are_seen_in_a_worktree() {
        let dir = repo();
        git(dir.path(), &["config", "extensions.worktreeConfig", "true"]);
        assert_eq!(kind(dir.path()), CloneKind::Full);
        git(
            dir.path(),
            &["config", "--worktree", "remote.origin.promisor", "true"],
        );
        assert_eq!(kind(dir.path()), CloneKind::Partial);
    }

    #[test]
    fn an_ordinary_configuration_is_complete() {
        let dir = repo();
        for (key, value) in [
            ("remote.origin.url", "https://example.invalid/x"),
            ("remote.origin.promisor", "false"),
            ("remote.other.promisor", "No"),
            ("branch.promisor.remote", "origin"),
            ("quire.probe", "other"),
        ] {
            git(dir.path(), &["config", key, value]);
        }
        assert_eq!(kind(dir.path()), CloneKind::Full);
    }

    #[test]
    fn only_a_whole_answer_counts_as_complete() {
        for (text, expected) in [
            ("quire.probe\ntrue\0", CloneKind::Full),
            ("", CloneKind::Unknown),
            ("quire.probe\ntrue", CloneKind::Unknown),
            ("quire.probe\ntrue\0more", CloneKind::Unknown),
            ("remote.o.promisor\ntrue\0quire.probe\n", CloneKind::Unknown),
            ("remote.o.url\nx\0quire.probe\ntrue\0", CloneKind::Unknown),
            (
                "remote.o.promisor\nfalse\0quire.probe\ntrue\0",
                CloneKind::Full,
            ),
            ("remote.o.promisor\0quire.probe\ntrue\0", CloneKind::Partial),
        ] {
            assert_eq!(clone_kind(text.as_bytes()), expected, "{text:?}");
        }
    }

    #[test]
    fn the_address_of_origin_comes_with_the_check_as_git_reads_it() {
        let ask = |dir: &Path| {
            let out = command(Path::new("git"), dir)
                .args(DISCOVERY_ARGS)
                .output()
                .unwrap();
            assert!(out.status.success());
            discovery(&out.stdout)
        };
        for (text, expected) in [
            ("", None),
            ("[remote \"other\"]\n\turl = x\n", None),
            ("[remote \"Origin\"]\n\turl = x\n", None),
            ("[remote \"origin\"]\n\turl\n", None),
            ("[remote \"origin\"]\n\turl =\n", None),
            (
                "[REMOTE \"origin\"]\n\tURL = git@h:o/r.git\n",
                Some("git@h:o/r.git"),
            ),
            ("[remote \"origin\"]\n\turl = a\n\turl = b\n", Some("b")),
            // An address that looks like an answer stays an address.
            (
                "[remote \"origin\"]\n\turl = \"a\\nquire.probe\\ntrue\"\n",
                Some("a\nquire.probe\ntrue"),
            ),
        ] {
            let dir = repo();
            let file = dir.path().join(".git").join("config");
            let before = fs::read_to_string(&file).unwrap();
            fs::write(&file, format!("{before}{text}")).unwrap();
            assert_eq!(
                ask(dir.path()),
                (CloneKind::Full, expected.map(str::to_owned)),
                "{text}"
            );
            // It hides neither an include nor a partial clone.
            fs::write(&file, format!("{before}{text}[include]\n\tpath = x\n")).unwrap();
            assert_eq!(ask(dir.path()).0, CloneKind::Includes, "{text}");
            fs::write(
                &file,
                format!("{before}{text}[remote \"origin\"]\n\tpromisor = true\n"),
            )
            .unwrap();
            assert_eq!(ask(dir.path()).0, CloneKind::Partial, "{text}");
        }
    }

    /// Discovery asks for one key more, and only that one: the rest is the check of the history.
    #[test]
    fn discovery_checks_what_the_history_checks() {
        assert_eq!(DISCOVERY_ARGS[..6], CLONE_KIND_ARGS[..6]);
        assert_eq!(
            DISCOVERY_ARGS[6].replace(r"remote\.origin\.url|", ""),
            CLONE_KIND_ARGS[6]
        );
        let full = |url: &str| (CloneKind::Full, Some(url.to_owned()));
        let unknown = CloneKind::Unknown;
        for (answer, expected) in [
            (&b"quire.probe\ntrue\0"[..], (CloneKind::Full, None)),
            (b"remote.origin.url\nx\0quire.probe\ntrue\0", full("x")),
            (
                b"remote.origin.url\n\xff\0quire.probe\ntrue\0",
                (CloneKind::Full, None),
            ),
            // Cut short, after the mark, or another key: not an answer, as in the history.
            (b"", (unknown, None)),
            (b"remote.origin.url\nx\0", (unknown, Some("x".to_owned()))),
            (b"remote.origin.url\nx", (unknown, None)),
            (b"quire.probe\ntrue\0remote.origin.url\nx", (unknown, None)),
            (
                b"quire.probe\ntrue\0remote.origin.url\nx\0",
                (unknown, Some("x".to_owned())),
            ),
            (
                b"remote.origin.urls\nx\0quire.probe\ntrue\0",
                (unknown, None),
            ),
            (b"remote.o.url\nx\0quire.probe\ntrue\0", (unknown, None)),
        ] {
            let text = String::from_utf8_lossy(answer);
            assert_eq!(discovery(answer), expected, "{text:?}");
            if !text.contains("remote.origin.url") {
                assert_eq!(clone_kind(answer), expected.0, "{text:?}");
            }
        }
    }

    #[test]
    fn the_versions_with_the_switch() {
        for yes in [
            "2.39.4",
            "2.39.5 (Apple Git-154)",
            "2.40.2",
            "2.41.1",
            "2.42.2",
            "2.43.4",
            "2.43.5.windows.1",
            "2.44.1",
            "2.45.1",
            "2.45.1.windows.1",
            "2.45.2",
            "2.46.0-rc0",
            "2.46.0.vfs.0.0",
            "2.56.1",
            "3.0.0",
        ] {
            assert!(blocks_lazy_fetch(yes), "{yes}");
        }
        for no in [
            "1.8.3.1",
            "2.30.2",
            "2.38.9",
            "2.39.3 (Apple Git-146)",
            "2.39.4-rc1",
            "2.39.4.rc1",
            "2.40.1",
            "2.41.0",
            "2.42.1",
            "2.43.0",
            "2.43.0.windows.1",
            "2.43.3",
            "2.44.0",
            "2.45.0-rc1",
            "2.45.0",
            "2.45.0.windows.1",
            "2.45.1-rc0",
            "2.45.1.something",
            "2.46",
            "2.x.1",
            "next",
            "",
        ] {
            assert!(!blocks_lazy_fetch(no), "{no}");
        }
        assert!(blocks_lazy_fetch(MIN_GIT));
        assert_eq!(
            version_text(b"git version 2.39.5 (Apple Git-154)\n").as_deref(),
            Some("2.39.5 (Apple Git-154)")
        );
        for bad in ["", "git version ", "2.45.1", "x\ngit version 2.45.1"] {
            assert_eq!(version_text(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn each_command_ignores_system_and_user_configuration() {
        let cmd = command(Path::new("git"), Path::new("."));
        for (name, setting) in [
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("HOME", "/dev/null"),
            ("XDG_CONFIG_HOME", "/dev/null"),
        ] {
            assert!(cmd.get_envs().any(|(key, value)| {
                key == name && value.is_some_and(|value| value == setting)
            }));
        }
    }

    /// In old versions `core.fsmonitor` is the path of a program, and in new ones also a yes or no.
    /// The value has to mean "off" in both readings. `--bool` also reads the value of the file, so
    /// the one there has to be a boolean for the question to be answered at all.
    #[test]
    fn fsmonitor_is_off_in_every_version() {
        let dir = repo();
        let read = |reading: &str| {
            let out = command(Path::new("git"), dir.path())
                .args(["config", reading, "--get", "core.fsmonitor"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        // A path, which an old `git` would run as a program: the value seen is not one.
        git(dir.path(), &["config", "core.fsmonitor", "/program"]);
        assert_eq!(read("--path"), "\n");
        // A yes, which a new `git` reads as on: the value seen is off.
        git(dir.path(), &["config", "core.fsmonitor", "true"]);
        assert_eq!(read("--bool"), "false\n");
    }

    /// A repository with a remote that promises objects, and the name of one it does not have.
    /// The remote is also a real repository with that object, for the address that points to it.
    struct Promised {
        dir: tempfile::TempDir,
        source: tempfile::TempDir,
        object: String,
    }

    impl Promised {
        fn new() -> Self {
            let source = repo();
            fs::write(source.path().join("a.md"), "text\n").unwrap();
            git(source.path(), &["add", "."]);
            git(source.path(), &["commit", "-q", "--no-gpg-sign", "-m", "a"]);
            git(
                source.path(),
                &["config", "uploadpack.allowAnySHA1InWant", "true"],
            );
            let object = git(source.path(), &["rev-parse", "HEAD:a.md"]);
            let dir = repo();
            git(dir.path(), &["config", "remote.origin.promisor", "true"]);
            Self {
                dir,
                source,
                object,
            }
        }

        fn file_url(&self) -> String {
            let path = self.source.path().to_string_lossy().replace('\\', "/");
            format!(
                "file://{}{path}",
                if path.starts_with('/') { "" } else { "/" }
            )
        }

        fn ran(&self) -> PathBuf {
            self.dir.path().join("ran")
        }

        /// Asks for the object without the switch, as a `git` that does not have it. Returns
        /// whether the object came, what `git` started and what it said.
        fn ask(&self, list: Option<&str>) -> (bool, String, String) {
            let trace = self.dir.path().join("trace");
            let _ = fs::remove_file(&trace);
            let mut cmd = command(Path::new("git"), self.dir.path());
            cmd.env_remove("GIT_NO_LAZY_FETCH")
                .env("GIT_TRACE", &trace)
                .args(["cat-file", "-p", &self.object]);
            if let Some(list) = list {
                cmd.env("GIT_ALLOW_PROTOCOL", list);
            }
            let out = cmd.output().unwrap();
            let trace = String::from_utf8_lossy(&fs::read(&trace).unwrap()).into_owned();
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            (out.status.success(), trace, said)
        }
    }

    /// The second layer: whatever the remote is called, `git` starts no transport and looks for
    /// no helper, the empty name included.
    #[test]
    fn no_transport_is_started_whatever_the_remote_says() {
        let p = Promised::new();
        let file = p.file_url();
        let program = format!("!touch '{}'", p.ran().to_string_lossy().replace('\\', "/"));
        for name in ["", "x", "no-protocol", "none", "file"] {
            git(
                p.dir.path(),
                &["config", &format!("alias.remote-{name}"), &program],
            );
        }
        for (url, vcs) in [
            ("::x", None),
            ("x::y", None),
            ("no-protocol::y", None),
            ("none::y", None),
            ("ext::true", None),
            ("x://example.invalid/y", None),
            ("https://example.invalid/y", None),
            ("http://example.invalid/y", None),
            ("ssh://example.invalid/y", None),
            ("git://example.invalid/y", None),
            (file.as_str(), None),
            ("y", Some("x")),
            ("y", Some("no-protocol")),
            (file.as_str(), Some("file")),
        ] {
            git(p.dir.path(), &["config", "remote.origin.url", url]);
            if let Some(vcs) = vcs {
                git(p.dir.path(), &["config", "remote.origin.vcs", vcs]);
            }
            let (came, trace, said) = p.ask(None);
            assert!(!came, "{url} {vcs:?}");
            assert!(said.contains("not allowed"), "{url} {vcs:?}: {said}");
            assert!(
                trace.contains("fetch"),
                "the case must get as far as asking the remote: {trace}"
            );
            assert!(
                !trace.contains("remote-") && !trace.contains("upload-pack"),
                "{url} {vcs:?}: {trace}"
            );
            assert!(!p.ran().exists(), "{url} {vcs:?} ran a program");
            if vcs.is_some() {
                git(p.dir.path(), &["config", "--unset", "remote.origin.vcs"]);
            }
        }
    }

    /// Why the name is new in every call: a list with a fixed name, or an empty one, lets the
    /// remote of that name through. Also the control of the test above.
    #[test]
    fn a_fixed_list_would_let_a_transport_start() {
        let p = Promised::new();
        for (list, url) in [("", "::x"), ("no-protocol", "no-protocol::x")] {
            git(p.dir.path(), &["config", "remote.origin.url", url]);
            let (_, trace, said) = p.ask(Some(list));
            assert!(trace.contains(&format!("remote-{list}")), "{trace}");
            assert!(!said.contains("not allowed"), "{said}");
        }
        git(
            p.dir.path(),
            &["config", "remote.origin.url", &p.file_url()],
        );
        assert!(p.ask(Some("file")).0, "the object can be downloaded");
    }

    #[test]
    fn the_name_of_the_transport_is_new_in_every_call() {
        let names: std::collections::BTreeSet<_> = (0..100).map(|_| unknown_protocol()).collect();
        assert_eq!(names.len(), 100);
        for name in names {
            assert_eq!(name.len(), 37, "{name}");
            assert!(!name.contains([':', '/']), "{name}");
        }
    }
}
