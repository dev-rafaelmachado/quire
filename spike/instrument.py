#!/usr/bin/env python3
"""Throwaway: adds step timings to a checkout. Never merged into a product branch."""
import pathlib, re, sys
root = pathlib.Path(sys.argv[1])
def sub(path, pairs):
    p = root / path
    s = p.read_bytes().decode().replace("\r\n", "\n")
    for old, new in pairs:
        assert s.count(old) >= 1, (path, old)
        s = s.replace(old, new, 1)
    p.write_bytes(s.encode())

(root / "crates/quire-core/src/spike.rs").write_text('''//! Step timings of the spike. SPIKE_LOG names the file.
use std::io::Write;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
fn line(kind: &str, ms: f64, detail: &str) {
    let Some(path) = std::env::var_os("SPIKE_LOG") else { return };
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros());
    let text = format!("{at}\\t{:?}\\t{kind}\\t{ms:.3}\\t{detail}\\n", std::thread::current().id());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}
pub struct Timer(&'static str, String, Instant);
pub fn timer(kind: &'static str, detail: impl Into<String>) -> Timer { Timer(kind, detail.into(), Instant::now()) }
impl Drop for Timer { fn drop(&mut self) { line(self.0, self.2.elapsed().as_secs_f64() * 1e3, &self.1); } }
pub fn mark(kind: &str, detail: &str) { line(kind, 0.0, detail); }
''')
sub("crates/quire-core/src/lib.rs", [("pub mod scope;", "pub mod scope;\npub mod spike;")])
git = (root / "crates/quire-core/src/git.rs").read_text()
if "fn exec(" in git:
    i = git.index("fn exec("); j = git.index("{\n", i) + 2
else:
    i = git.index("fn run(&self"); j = git.index("{\n", i) + 2
git = git[:j] + '        let _spike = crate::spike::timer("git", args.join(" "));\n' + git[j:]
(root / "crates/quire-core/src/git.rs").write_bytes(git.encode())
sub("crates/quire-core/src/index.rs", [
    ("        scan_with_worktrees(paths, &filter, git, |e| match e {",
     '        let spike = crate::spike::timer("scan.walk", "");\n        scan_with_worktrees(paths, &filter, git, |e| match e {'),
    ("        report.found = discoveries.len();\n",
     '        drop(spike);\n        report.found = discoveries.len();\n        let spike = crate::spike::timer("scan.write", "");\n'),
    ("        if written.is_err() {", "        drop(spike);\n        if written.is_err() {"),
])
sub("crates/quire-core/src/write.rs", [
    ("        file.sync_all()", '        let _spike = crate::spike::timer("save.fsync", "");\n        file.sync_all()'),
    ("        fs::rename(from, to)", '        let _spike = crate::spike::timer("save.rename", "");\n        fs::rename(from, to)'),
])
sub("apps/desktop/src-tauri/src/live.rs", [
    ("    let state = app.state::<AppState>();\n    #[cfg(test)]\n    state\n",
     '    let state = app.state::<AppState>();\n    let _round = quire_core::spike::timer("round", state.index_path.display().to_string());\n    #[cfg(test)]\n    state\n'),
    ("    let scanned = run_scan(app);", '    let spike = quire_core::spike::timer("round.run_scan", "");\n    let scanned = run_scan(app);\n    drop(spike);'),
    ("        crate::user_state::after_scan(app);", '        let _spike = quire_core::spike::timer("round.user_state", "");\n        crate::user_state::after_scan(app);'),
    ("    crate::lint_view::after_scan(app, &dirs);", '    let spike = quire_core::spike::timer("round.lint", "");\n    crate::lint_view::after_scan(app, &dirs);\n    drop(spike);\n    let spike = quire_core::spike::timer("round.triage", "");'),
    ("    crate::triage_view::after_scan(app, scanned.as_ref().err().cloned());", "    crate::triage_view::after_scan(app, scanned.as_ref().err().cloned());\n    drop(spike);"),
    ("    let (restarted, unread) = match refresh_watcher(app) {", '    let spike = quire_core::spike::timer("round.watcher", "");\n    let (restarted, unread) = match refresh_watcher(app) {'),
    ("    crate::cli_delivery::after_scan(app);", "    drop(spike);\n    crate::cli_delivery::after_scan(app);"),
])
p = root / "apps/desktop/src-tauri/src/main.rs"
s = p.read_bytes().decode().replace("\r\n", "\n")
a = s.index("fn checkbox_and_progress_without_the_watcher"); b = s.index("#[test]", a)
t = s[a:b]
def r(old, new, n=1):
    global t
    assert t.count(old) >= 1, old
    t = t.replace(old, new, n)
r("        let t0 = Instant::now();\n", '        let t0 = Instant::now();\n        let spike = quire_core::spike::timer("test.toggle.command", "");\n')
r("        let after = std::fs::read(dir.join(\"tasks.md\")).unwrap();\n", '        drop(spike);\n        let after = std::fs::read(dir.join("tasks.md")).unwrap();\n')
r("assert!(t0.elapsed() < Duration::from_secs(1), \"{:?}\", t0.elapsed());", 'quire_core::spike::mark("test.toggle.total", &t0.elapsed().as_secs_f64().to_string());')
r("assert!(t1.elapsed() < Duration::from_secs(1), \"{:?}\", t1.elapsed());", 'quire_core::spike::mark("test.save.total", &t1.elapsed().as_secs_f64().to_string());')
r("        let t1 = Instant::now();\n", '        let t1 = Instant::now();\n        let spike = quire_core::spike::timer("test.save.command", "");\n')
k = t.index("test.save.command")
head, tail = t[:k], t[k:]
tail = tail.replace("        wait_scan(&app);\n        let list = invoke(&webview, \"list_projects\", json!({})).unwrap();\n",
 '        drop(spike);\n        let spike = quire_core::spike::timer("test.save.wait_scan", "");\n        wait_scan(&app);\n        drop(spike);\n        let spike = quire_core::spike::timer("test.save.list_projects", "");\n        let list = invoke(&webview, "list_projects", json!({})).unwrap();\n        drop(spike);\n', 1)
assert "test.save.wait_scan" in tail
t = head + tail
p.write_bytes((s[:a] + t + s[b:]).encode())
