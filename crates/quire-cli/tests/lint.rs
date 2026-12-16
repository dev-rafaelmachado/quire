#![allow(clippy::unwrap_used, clippy::expect_used)] // test-only crate

//! `quire lint` as a process (T15: LNT-07): exit codes, text and JSON output, and nothing
//! written in the analysed folder, in the configuration or in a data directory.
//!
//! Each test builds its own fixture workspace with `scripts/make-fixtures.sh` in a fresh
//! temporary directory, and gives the process its own empty home and config directories.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

struct Lab {
    _dir: tempfile::TempDir,
    /// The generated workspace.
    root: PathBuf,
    /// Empty home, config and data directories for the process.
    home: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("quire-cli-lint-")
            .tempdir()
            .unwrap();
        let out = dir.path().join("ws");
        fs::create_dir_all(&out).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/make-fixtures.sh");
        let status = Command::new(bash())
            .arg(&script)
            .arg(&out)
            .output()
            .expect("failed to run scripts/make-fixtures.sh");
        assert!(status.status.success(), "make-fixtures.sh failed");
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        Self {
            root: out.canonicalize().unwrap(),
            home: home.canonicalize().unwrap(),
            _dir: dir,
        }
    }

    fn lab(&self) -> PathBuf {
        self.root.join("lab").join("acme_lab")
    }

    /// Runs `quire-cli lint <args>` in `cwd`, with an isolated environment.
    fn lint(&self, cwd: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_quire-cli"))
            .arg("lint")
            .args(args)
            .current_dir(cwd)
            .env_remove("QUIRE_CONFIG")
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("APPDATA", self.home.join("appdata"))
            .env("LOCALAPPDATA", self.home.join("localappdata"))
            .env("XDG_CONFIG_HOME", self.home.join("config"))
            .env("XDG_DATA_HOME", self.home.join("data"))
            .env("XDG_CACHE_HOME", self.home.join("cache"))
            .output()
            .unwrap()
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone())
        .unwrap()
        .replace("\r\n", "\n")
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone())
        .unwrap()
        .replace("\r\n", "\n")
}

/// Every file under `root` with its content, to prove nothing was written.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_symlink() {
                // A link keeps its target as written: some point to names that do not exist.
                let target = fs::read_link(&p).unwrap();
                out.insert(p, target.to_string_lossy().as_bytes().to_vec());
            } else if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    out
}

const CLEAN: &str = ".specs/features/spec-10-clean";
const DEFECTS: &str = ".specs/features/spec-11-defects";

#[test]
fn a_clean_spec_exits_0_without_problems_and_writes_nothing() {
    let lab = Lab::new();
    let before = snapshot(&lab.root);
    let o = lab.lint(&lab.lab(), &[CLEAN]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
    assert!(
        stderr(&o).contains("preset sdd (detected)"),
        "{}",
        stderr(&o)
    );
    assert!(
        stderr(&o).contains("1 spec(s): 0 error(s)"),
        "{}",
        stderr(&o)
    );
    // Same with every spec, in JSON: the workspace and the home stay as they were.
    let o = lab.lint(&lab.root, &["--format", "json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(snapshot(&lab.root), before);
    assert!(
        snapshot(&lab.home).is_empty(),
        "{:?}",
        snapshot(&lab.home).keys()
    );
}

#[test]
fn errors_exit_1_and_print_one_line_per_problem() {
    let lab = Lab::new();
    let o = lab.lint(&lab.lab(), &[DEFECTS]);
    assert_eq!(o.status.code(), Some(1));
    let out = stdout(&o);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 12, "{out}");
    assert!(lines.contains(
        &".specs/features/spec-11-defects/spec.md:11: error duplicate-id DEF-01 is defined more than once (first on line 8)"
    ));
    // A file of the spec, or a folder inside it, lints that spec.
    let o = lab.lint(&lab.lab().join(DEFECTS), &["tasks.md"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stdout(&o).starts_with("spec.md:9: info criterion-without-evidence"),
        "{}",
        stdout(&o)
    );
}

/// MSG-03: the text says in plain words why a link that exists is not good; the code stays only in
/// the JSON, which scripts read.
#[test]
fn msg_03_a_link_out_of_the_project_is_explained_without_its_code() {
    let lab = Lab::new();
    let root = lab.home.join("acme_links");
    let dir = root.join(".specs").join("features").join("links");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(lab.home.join("vizinho.md"), "# Vizinho\n").unwrap();
    fs::write(
        dir.join("spec.md"),
        "# Links\n\nVeja [o vizinho](../../../../vizinho.md) e `src:1`, `src/x.rs:1`.\n",
    )
    .unwrap();
    let o = lab.lint(&root, &[]);
    let out = stdout(&o);
    assert!(
        out.contains(
            "dead-link the link to ../../../../vizinho.md does not work: it leads outside the \
             repository, and Quire only accepts relative paths that stay inside it"
        ),
        "{out}"
    );
    assert!(out.contains("the file does not exist"), "{out}");
    for code in ["outside_repo", "missing_file", "does not resolve"] {
        assert!(!out.contains(code), "{out}");
    }
    let o = lab.lint(&root, &["--format", "json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let reasons = json.to_string();
    assert!(reasons.contains(r#""reason":"outside_repo""#), "{reasons}");
}

#[test]
fn warnings_fail_only_with_fail_on_warning() {
    let lab = Lab::new();
    // The v0.1 gateway fixtures have warnings and no error.
    let gateway = lab.root.join("projects").join("acme_gateway");
    let o = lab.lint(&gateway, &[]);
    assert_eq!(o.status.code(), Some(0), "{}{}", stdout(&o), stderr(&o));
    assert!(stdout(&o).contains(": warning "), "{}", stdout(&o));
    assert!(!stdout(&o).contains(": error "));
    let o = lab.lint(&gateway, &["--fail-on", "warning"]);
    assert_eq!(o.status.code(), Some(1));
    let o = lab.lint(&gateway, &["--fail-on", "error"]);
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn usage_errors_exit_2_and_unreadable_paths_or_config_exit_3() {
    let lab = Lab::new();
    for args in [
        &["--format", "xml"][..],
        &["--fail-on", "info"],
        &["--bogus"],
        &["--preset", "nope"],
    ] {
        let o = lab.lint(&lab.lab(), args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", stderr(&o));
        assert_eq!(stdout(&o), "", "{args:?}");
    }
    let o = lab.lint(&lab.lab(), &["does-not-exist"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(
        stderr(&o).starts_with("quire: cannot read "),
        "{}",
        stderr(&o)
    );
    let o = lab.lint(&lab.lab(), &["--config", "missing.toml"]);
    assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
    let bad = lab.home.join("bad.toml");
    fs::write(&bad, "scan_paths = 3\n").unwrap();
    let o = lab.lint(&lab.lab(), &["--config", bad.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
    // Help is not an error.
    let o = lab.lint(&lab.lab(), &["--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("Usage: quire lint"), "{}", stdout(&o));
}

#[test]
fn the_preset_and_the_levels_come_from_the_config() {
    let lab = Lab::new();
    let config = lab.home.join("quire.toml");
    fs::write(
        &config,
        "[projects.acme_lab]\npreset = \"sdd\"\n\n[projects.acme_lab.lint]\nduplicate-id = \"off\"\nunknown-id = \"warning\"\nunknown-dependency = \"warning\"\nno-such-rule = \"error\"\n",
    )
    .unwrap();
    let o = lab.lint(&lab.lab(), &["--config", config.to_str().unwrap(), DEFECTS]);
    let err = stderr(&o);
    assert!(err.contains("preset sdd (config.toml)"), "{err}");
    assert!(err.contains("unknown rule no-such-rule"), "{err}");
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(!stdout(&o).contains("duplicate-id"));
    // T33: the old name of `sdd` still works, read as `sdd`, with a one-line hint.
    fs::write(
        &config,
        "[projects.acme_lab]\npreset = \"exban\"\n\n[presets.exban.lint]\nduplicate-id = \"off\"\nunknown-id = \"warning\"\nunknown-dependency = \"warning\"\n",
    )
    .unwrap();
    let o = lab.lint(&lab.lab(), &["--config", config.to_str().unwrap(), DEFECTS]);
    let err = stderr(&o);
    assert!(err.contains("preset sdd (config.toml)"), "{err}");
    // The hints name the entries to update, never the old name itself.
    assert!(
        err.contains("quire: config: projects.acme_lab.preset: old preset name; use \"sdd\""),
        "{err}"
    );
    assert!(
        err.contains("quire: config: a preset table uses the old name; rename it to [presets.sdd]"),
        "{err}"
    );
    assert!(!err.contains("exban"), "{err}");
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(!stdout(&o).contains("duplicate-id"));
    let o = lab.lint(&lab.lab(), &["--preset", "exban", DEFECTS]);
    assert!(
        stderr(&o).contains("preset sdd (--preset)"),
        "{}",
        stderr(&o)
    );
    // `--preset generic` keeps only the file rules.
    let o = lab.lint(&lab.lab(), &["--preset", "generic", DEFECTS]);
    assert!(stderr(&o).contains("preset generic (--preset)"));
    let text = stdout(&o);
    let rules: Vec<&str> = text.lines().map(|l| l.split(' ').nth(2).unwrap()).collect();
    assert!(
        rules
            .iter()
            .all(|r| *r == "dead-link" || *r == "broken-reference"),
        "{rules:?}"
    );
}

/// T33: a preset named before `sdd` that extends it inherits the configured `sdd` table, the
/// same whichever name of `sdd` the file uses (the audit's case: 7 problems with the old name,
/// 12 with `sdd`, as `mid` then built on the built-in preset).
#[test]
fn a_derived_preset_inherits_the_same_sdd_table_under_either_name() {
    let lab = Lab::new();
    let config = lab.home.join("quire.toml");
    let mut counts = Vec::new();
    for (table, base) in [
        ("exban", "exban"),
        ("sdd", "sdd"),
        ("exban", "sdd"),
        ("sdd", "exban"),
    ] {
        fs::write(
            &config,
            format!("[presets.{table}]\ntasks = \"none\"\n\n[presets.mid]\nextends = \"{base}\"\n"),
        )
        .unwrap();
        let o = lab.lint(
            &lab.lab(),
            &[
                "--config",
                config.to_str().unwrap(),
                "--preset",
                "mid",
                "--format",
                "json",
                DEFECTS,
            ],
        );
        let err = stderr(&o);
        assert!(err.contains("preset mid (--preset)"), "{err}");
        assert!(!err.contains("exban"), "{err}");
        let parsed: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
        let problems = parsed["problems"].as_array().unwrap();
        // `tasks = "none"` is inherited: no rule that reads the tasks grammar fires.
        assert!(
            problems.iter().all(|p| p["rule"] != "unknown-dependency"),
            "{table}/{base}: {problems:?}"
        );
        counts.push((
            problems.len(),
            parsed["errors"].clone(),
            parsed["warnings"].clone(),
        ));
    }
    assert!(counts.windows(2).all(|w| w[0] == w[1]), "{counts:?}");
}

#[test]
fn json_is_valid_and_stable() {
    let lab = Lab::new();
    let o = lab.lint(&lab.lab(), &["--format", "json", DEFECTS]);
    assert_eq!(o.status.code(), Some(1));
    let got = stdout(&o);
    let parsed: serde_json::Value = serde_json::from_str(&got).unwrap();
    assert_eq!(parsed["errors"], 3);
    let snap = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots/lint-spec-11.json");
    if std::env::var_os("QUIRE_UPDATE_SNAPSHOTS").is_some() {
        fs::write(&snap, &got).unwrap();
    }
    let want = fs::read_to_string(&snap).unwrap().replace("\r\n", "\n");
    assert_eq!(
        got, want,
        "run with QUIRE_UPDATE_SNAPSHOTS=1 to accept a change"
    );
}

/// Keeps a file unreadable for this process until dropped.
#[cfg(unix)]
struct Denied(PathBuf);

#[cfg(unix)]
impl Drop for Denied {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o600));
    }
}

#[cfg(windows)]
struct Denied(#[allow(dead_code)] fs::File);

/// Makes `path` unreadable: mode 0000 on Unix, an exclusive handle on Windows (the sharing
/// violation another process gets). `None` when the file stays readable (e.g. as root).
fn deny(path: &Path) -> Option<Denied> {
    #[cfg(unix)]
    let guard = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        Denied(path.to_path_buf())
    };
    #[cfg(windows)]
    let guard = {
        use std::os::windows::fs::OpenOptionsExt;
        Denied(
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap(),
        )
    };
    fs::read(path).is_err().then_some(guard)
}

#[test]
fn an_unreadable_spec_file_exits_3_and_is_named() {
    let lab = Lab::new();
    let repo = lab.root.parent().unwrap().join("perm");
    let dir = repo.join(".specs").join("features").join("spec-x");
    fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("spec.md");
    fs::write(&spec, "# Spec\n\nSee [gone](missing.md).\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&spec, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let args = [
        "--preset",
        "generic",
        "--fail-on",
        "warning",
        "--format",
        "json",
        ".specs/features/spec-x",
    ];
    // Readable control: the dead link fails with 1.
    let o = lab.lint(&repo, &args);
    assert_eq!(o.status.code(), Some(1), "{}", stderr(&o));
    let parsed: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(parsed["warnings"], 1);
    assert!(parsed.get("skipped").is_none());

    let Some(_guard) = deny(&spec) else {
        eprintln!("skipped: the file stays readable for this user");
        return;
    };
    let o = lab.lint(&repo, &args);
    let err = stderr(&o);
    assert_eq!(o.status.code(), Some(3), "{err}");
    assert!(
        err.contains("quire: cannot read .specs/features/spec-x/spec.md: "),
        "{err}"
    );
    let parsed: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(
        parsed["skipped"][0]["path"],
        ".specs/features/spec-x/spec.md"
    );
    assert_eq!(parsed["skipped"][0]["reason"], "unreadable");
    // Same in text.
    let o = lab.lint(&repo, &[".specs/features/spec-x"]);
    assert_eq!(o.status.code(), Some(3), "{}", stderr(&o));
    assert!(stderr(&o).contains("spec-x/spec.md"), "{}", stderr(&o));
}

#[test]
fn files_over_the_limit_are_named_without_failing() {
    let lab = Lab::new();
    let repo = lab.root.parent().unwrap().join("big");
    let dir = repo.join(".specs").join("features").join("spec-x");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("spec.md"), "# Spec\n").unwrap();
    let big = fs::File::create(dir.join("notes.md")).unwrap();
    big.set_len(4 * 1024 * 1024 + 1).unwrap();
    drop(big);
    // No STATE.md: an optional file, not mentioned.
    let o = lab.lint(&repo, &["--preset", "generic", ".specs/features/spec-x"]);
    let err = stderr(&o);
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(
        err.contains("spec-x/notes.md: skipped, larger than 4 MiB"),
        "{err}"
    );
    assert!(!err.contains("STATE.md"), "{err}");
}

/// MSG-04: a pipe in the place of a file of the spec is named as a special file, the run does not
/// wait for it, and the result is not clean. Windows has no named pipe in a folder.
#[cfg(unix)]
#[test]
fn a_pipe_in_the_place_of_a_file_is_named_and_exits_3() {
    let lab = Lab::new();
    let repo = lab.root.parent().unwrap().join("pipe");
    let dir = repo.join(".specs").join("features").join("spec-x");
    fs::create_dir_all(&dir).unwrap();
    let made = Command::new("mkfifo").arg(dir.join("spec.md")).status();
    assert!(made.unwrap().success());
    let o = lab.lint(&repo, &["--preset", "generic", "--format", "json"]);
    let err = stderr(&o);
    assert_eq!(o.status.code(), Some(3), "{err}");
    let file = ".specs/features/spec-x/spec.md";
    assert!(
        err.contains(&format!("quire: {file}: special file, not read\n")),
        "{err}"
    );
    assert!(err.contains("1 file(s) could not be read"), "{err}");
    let parsed: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(parsed["specs"], 1, "the folder is still a spec");
    assert_eq!(
        parsed["skipped"],
        serde_json::json!([{ "path": file, "reason": "special-file" }])
    );
}

/// A link to a folder: a symbolic link on Unix, a junction on Windows (no privilege needed).
fn folder_link(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    {
        let win = |p: &Path| {
            let p = p.to_string_lossy().replace('/', "\\");
            p.strip_prefix(r"\\?\").unwrap_or(&p).to_owned()
        };
        let o = Command::new("cmd")
            .args(["/C", "mklink", "/J", &win(at), &win(target)])
            .output()
            .unwrap();
        assert!(o.status.success(), "mklink /J failed: {o:?}");
    }
}

/// ESC-01, ESC-03: a spec folder that leads out of the project is named with its reason, the
/// other specs are linted, and the run does not pass as clean. Nothing of the target is said.
#[test]
fn a_spec_folder_that_leads_out_of_the_project_is_refused_and_exits_3() {
    let lab = Lab::new();
    let base = lab.root.parent().unwrap();
    let (repo, other) = (base.join("acme-in"), base.join("acme-out"));
    let features = repo.join(".specs").join("features");
    let away = other.join(".specs").join("features").join("spec-x");
    for dir in [features.join("spec-ok"), away.clone()] {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("spec.md"), "# ACME\n").unwrap();
    }
    fs::write(away.join("secret.md"), "See [gone](missing.md).\n").unwrap();
    folder_link(&away, &features.join("spec-x"));

    let line =
        "quire: .specs/features/spec-x: the folder leads out of the worktree and was not read";
    for (args, specs) in [
        (&[][..], 1),
        (&[".specs"], 1),
        // Asked by name, or by a file in it: refused, not linted as a spec of the other project.
        (&[".specs/features/spec-x"], 0),
        (&[".specs/features/../features/./spec-x/spec.md"], 0),
    ] {
        let o = lab.lint(&repo, args);
        let err = stderr(&o);
        assert_eq!(o.status.code(), Some(3), "{args:?}: {err}");
        assert!(err.lines().any(|l| l == line), "{args:?}: {err}");
        assert!(err.contains(&format!("{specs} spec(s)")), "{args:?}: {err}");
        let all = format!("{err}{}", stdout(&o));
        assert!(
            !all.contains("secret") && !all.contains("acme-out"),
            "{args:?}: {all}"
        );
    }
    let o = lab.lint(&repo, &["--format", "json"]);
    assert_eq!(o.status.code(), Some(3));
    let parsed: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(parsed["specs"], 1);
    assert_eq!(
        parsed["skipped"],
        serde_json::json!([{ "path": ".specs/features/spec-x", "reason": "outside-worktree" }])
    );
    // Another spec of the same project, asked alone, is linted as always.
    let o = lab.lint(&repo, &[".specs/features/spec-ok"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
}

/// ESC-01: `features` may be a link to a folder of the same project.
#[test]
fn features_linked_to_a_folder_of_the_project_is_linted() {
    let lab = Lab::new();
    let repo = lab.root.parent().unwrap().join("acme-linked");
    fs::create_dir_all(repo.join(".specs")).unwrap();
    fs::create_dir_all(repo.join("notes/spec-x")).unwrap();
    fs::write(repo.join("notes/spec-x/spec.md"), "# ACME\n").unwrap();
    folder_link(&repo.join("notes"), &repo.join(".specs").join("features"));
    for args in [&[][..], &[".specs/features"], &[".specs/features/spec-x"]] {
        let o = lab.lint(&repo, args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", stderr(&o));
        assert!(stderr(&o).contains("1 spec(s)"), "{args:?}: {}", stderr(&o));
    }
}
