#![allow(clippy::unwrap_used)] // test-only crate

//! The standalone binary (T24: PKG-02): `quire-cli` copied as `quire` into a folder without
//! the app answers `--version`, `quire lint`, `quire status` and `quire mcp`, and refuses the calls that open the app with
//! code 1, without starting any process (it would otherwise find itself as the app).

use std::process::Command;

#[test]
fn the_helper_named_quire_runs_only_what_needs_no_window() {
    let dir = tempfile::tempdir().unwrap();
    let quire = dir
        .path()
        .join(if cfg!(windows) { "quire.exe" } else { "quire" });
    std::fs::copy(env!("CARGO_BIN_EXE_quire-cli"), &quire).unwrap();
    let run = |args: &[&str]| {
        Command::new(&quire)
            .args(args)
            .current_dir(dir.path())
            .env("QUIRE_CONFIG", dir.path().join("none.toml"))
            .output()
            .unwrap()
    };
    let o = run(&["--version"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("quire "));
    // An empty folder has no spec: nothing to report. `output` closes the input, so the
    // server ends at once (CLJ-09, MCP-05).
    for args in [&["lint"][..], &["status"], &["mcp", "."]] {
        let o = run(args);
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {err}");
    }
    for args in [&[][..], &["."], &["open", "ACME-142"]] {
        let o = run(args);
        assert_eq!(o.status.code(), Some(1), "{args:?}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            err.contains("only runs `quire lint`, `quire status` and `quire mcp`"),
            "{args:?}: {err}"
        );
    }
    // Nothing was written next to it (the copy and the absent config only).
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
}
