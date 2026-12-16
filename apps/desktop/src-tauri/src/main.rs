// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// No `unsafe` in the shell; the only exception of the workspace is in quire-core (TD-07 of the
// v0.4 design), and `forbid` keeps any module here from allowing it.
#![forbid(unsafe_code)]

mod cli;
mod cli_delivery;
mod commands;
mod context_view;
mod diff_view;
mod edit;
mod events;
mod export_view;
mod external;
mod history_view;
mod lint_view;
mod live;
mod references;
mod resume_view;
mod search;
mod start_error;
mod state;
mod triage_view;
mod user_state;

/// Runtime the commands are compiled for: the real webview in the app, the mock one in tests.
/// The generated TypeScript does not depend on it.
#[cfg(not(test))]
type Rt = tauri::Wry;
#[cfg(test)]
type Rt = tauri::test::MockRuntime;

/// Commands and events of the app; also the source of the TypeScript bindings (TD-07).
fn specta_builder() -> tauri_specta::Builder<Rt> {
    tauri_specta::Builder::<Rt>::new()
        .commands(tauri_specta::collect_commands![
            commands::get_config,
            commands::reload_config::<Rt>,
            commands::set_config::<Rt>,
            commands::start_scan::<Rt>,
            commands::get_watch_status,
            commands::take_cli_open::<Rt>,
            export_view::export_check,
            export_view::export_save::<Rt>,
            export_view::export_image,
            export_view::export_print::<Rt>,
            commands::list_projects,
            commands::get_spec,
            commands::read_file,
            commands::get_tasks,
            commands::get_gates,
            commands::get_spec_status,
            commands::get_lessons,
            commands::open_external::<Rt>,
            edit::open_for_edit,
            edit::file_fingerprint,
            edit::save_file::<Rt>,
            edit::save_copy::<Rt>,
            edit::toggle_task::<Rt>,
            edit::orphan_temps,
            external::external_link,
            external::allow_external,
            external::revoke_external,
            edit::remove_orphan_temp,
            edit::create_spec_file::<Rt>,
            edit::create_lock,
            search::search,
            references::references_at,
            references::referenced_by,
            references::evidence_chain,
            references::locate_file_line,
            references::open_in_default_app::<Rt>,
            lint_view::lint_spec,
            lint_view::lint_summary,
            history_view::history_log,
            history_view::history_file,
            history_view::history_changes,
            history_view::history_commit,
            history_view::history_cancel,
            user_state::user_state_info,
            user_state::forget_seen::<Rt>,
            user_state::forget_navigation::<Rt>,
            user_state::get_navigation,
            user_state::update_navigation::<Rt>,
            resume_view::get_resume,
            resume_view::record_visit::<Rt>,
            resume_view::forget_recent::<Rt>,
            user_state::get_user_state_status,
            user_state::mark_seen::<Rt>,
            user_state::seen_states,
            user_state::seen_diff,
            user_state::changed_summary,
            user_state::mark_spec_unseen::<Rt>,
            user_state::mark_project_seen::<Rt>,
            user_state::undo_seen::<Rt>,
            user_state::mark_files_seen::<Rt>,
            triage_view::triage_queue,
            triage_view::triage_resolve::<Rt>,
            triage_view::triage_compare::<Rt>,
            context_view::copy_context,
            context_view::copy_context_current,
            diff_view::compare_requirements,
        ])
        .events(tauri_specta::collect_events![
            events::ScanProgress,
            events::SpecsChanged,
            events::SpecChanged,
            events::WatchStatus,
            events::CliNavigate,
            lint_view::LintChanged,
            user_state::UserStateStatus,
            triage_view::TriageChanged
        ])
        // Given to the page when the app cannot start (MSG-02); no command returns it.
        .typ::<start_error::StartErrorView>()
}

/// Generated TypeScript bindings, checked in and kept in sync by a test.
#[cfg(test)]
const BINDINGS: &str = "../src/lib/ipc/bindings.ts";

/// Second instance (CLI-04): focus the window and navigate to what was asked.
#[cfg(not(test))]
fn on_second_instance(app: &tauri::AppHandle, argv: Vec<String>, cwd: String) {
    use tauri::Manager;
    use tauri_plugin_cli::CliExt;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    if let Ok(matches) = app.cli().matches_from(argv) {
        let request = cli::interpret(&matches, std::path::Path::new(&cwd));
        cli_delivery::deliver(app, request);
    }
}

/// `quire lint …`, `quire status …`, `quire mcp …`, help, version and argument errors are
/// answered here and the process exits, before anything of the app exists: no window, no
/// single-instance (so a running app never receives them), no index (LNT-07, CLJ-04, CLI-05,
/// TD-30). `None` for the calls that open the app.
fn answer_before_tauri(
    args: &[std::ffi::OsString],
    env: &quire_cli::lint::Env,
    out: &mut dyn std::io::Write,
    err: &mut dyn std::io::Write,
) -> Option<i32> {
    quire_cli::answer_before_app(args, env, out, err)
}

/// The embedded configuration and assets, expanded only here so the binary has them once.
#[cfg(not(test))]
fn context() -> tauri::Context {
    tauri::generate_context!()
}

#[cfg(not(test))]
fn main() {
    use tauri::Manager;
    use tauri_plugin_cli::CliExt;

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = answer_before_tauri(
        &args,
        &quire_cli::lint::Env::current(),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    ) {
        std::process::exit(code);
    }
    let builder = specta_builder();
    let state = match state::AppState::load() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("quire: cannot start: {}", e.error);
            if start_error::opens_window(&args, start_error::has_display())
                && let Err(e) = start_error::show(&e.view(), context())
            {
                eprintln!("quire: cannot show the error in a window: {e}");
            }
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_cli::init())
        // Used from Rust only (export_save); the webview has no dialog permission (TD-33).
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            // 1. --help / --version answer in the terminal, before any window (CLI-05).
            let cwd = std::env::current_dir().unwrap_or_default();
            let request = match app.cli().matches() {
                Ok(m) => cli::interpret(&m, &cwd),
                Err(e) => {
                    eprintln!("quire: {e}");
                    std::process::exit(2);
                }
            };
            match &request {
                cli::CliRequest::Help(text) => {
                    println!("{text}");
                    std::process::exit(0);
                }
                cli::CliRequest::Version => {
                    println!("quire {}", app.package_info().version);
                    std::process::exit(0);
                }
                _ => {}
            }
            // 2. A running instance gets our argv and this process exits (CLI-04).
            app.handle()
                .plugin(tauri_plugin_single_instance::init(on_second_instance))?;
            // 3. Only now the window (created by hand: `create: false` in tauri.conf.json).
            if let Some(config) = app.config().app.windows.first() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
            }
            builder.mount_events(app);
            cli_delivery::deliver(app.handle(), request);
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .run(context())
        .expect("error while running the Quire application");
}

#[cfg(test)]
fn main() {}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};
    use specta_typescript::Typescript;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;
    use tauri::{Manager, WebviewWindow};

    use super::*;

    /// §7.2 item 2 (the integrated triage scenario) over IPC.
    mod triage_scenario;

    fn manifest_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    const HEADER: &str = "// Generated by tauri-specta from apps/desktop/src-tauri. Do not edit by hand:\n// run `cargo test -p quire-desktop` to regenerate.\n";

    /// Fails when the checked-in bindings differ from the commands, after rewriting them.
    #[test]
    fn bindings_are_up_to_date() {
        let path = manifest_dir().join(BINDINGS);
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        specta_builder()
            .export(Typescript::default().header(HEADER), &path)
            .unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(
            before == after,
            "bindings.ts was stale and has been regenerated; commit it"
        );
    }

    fn bash() -> PathBuf {
        let git_bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
        if cfg!(windows) && git_bash.exists() {
            git_bash.to_path_buf()
        } else {
            PathBuf::from("bash")
        }
    }

    /// Mock context with the real `plugins.cli` grammar from tauri.conf.json.
    fn context_with_cli() -> tauri::Context<MockRuntime> {
        let conf: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest_dir().join("tauri.conf.json")).unwrap(),
        )
        .unwrap();
        let mut ctx = mock_context(noop_assets());
        ctx.config_mut()
            .plugins
            .0
            .insert("cli".into(), conf["plugins"]["cli"].clone());
        ctx
    }

    const FIXTURES_CONFIG: &str = "scan_paths = [\"ws/projects\"]\n[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n";

    fn app_on_fixtures(
        name: &str,
    ) -> (
        tauri::App<MockRuntime>,
        WebviewWindow<MockRuntime>,
        tempfile::TempDir,
    ) {
        app_on_fixtures_with(name, FIXTURES_CONFIG)
    }

    /// Fresh fixtures for this test only, with `config` as quire.toml.
    fn app_on_fixtures_with(
        name: &str,
        config_text: &str,
    ) -> (
        tauri::App<MockRuntime>,
        WebviewWindow<MockRuntime>,
        tempfile::TempDir,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let script = manifest_dir().join("../../../scripts/make-fixtures.sh");
        assert!(
            Command::new(bash())
                .arg(script)
                .arg(&ws)
                .status()
                .unwrap()
                .success()
        );
        let cfg = tmp.path().join("quire.toml");
        std::fs::write(&cfg, config_text).unwrap();
        let config = quire_core::Config::load(&cfg).unwrap();
        let state = state::AppState::new(
            config,
            Some(cfg),
            None,
            tmp.path().join(format!("{name}.sqlite")),
        )
        .unwrap();
        let builder = specta_builder();
        let app = mock_builder()
            .plugin(tauri_plugin_cli::init())
            .manage(state)
            .invoke_handler(builder.invoke_handler())
            .build(context_with_cli())
            .unwrap();
        // The mock app does not run the setup hook, so events are mounted here.
        builder.mount_events(&app);
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        (app, webview, tmp)
    }

    fn app_with_state(
        state: state::AppState,
    ) -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
        let builder = specta_builder();
        let app = mock_builder()
            .plugin(tauri_plugin_cli::init())
            .manage(state)
            .invoke_handler(builder.invoke_handler())
            .build(context_with_cli())
            .unwrap();
        builder.mount_events(&app);
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        (app, webview)
    }

    /// The default instance of ACME-142 in the fixtures: (instance id, folder on disk).
    fn acme_142(webview: &WebviewWindow<MockRuntime>) -> (Value, PathBuf) {
        let list = invoke(webview, "list_projects", json!({})).unwrap();
        let spec = list[1]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-142-service-tokens")
            .unwrap()
            .clone();
        let detail = invoke(webview, "get_spec", json!({ "specId": spec["id"] })).unwrap();
        let inst = &detail["spec"]["instances"][detail["instanceIndex"].as_u64().unwrap() as usize];
        (
            inst["id"].clone(),
            PathBuf::from(inst["path"].as_str().unwrap()),
        )
    }

    fn wait_scan(app: &tauri::App<MockRuntime>) {
        let state = app.state::<state::AppState>();
        let t0 = Instant::now();
        // The write starts the reconciliation before returning; wait until it is done.
        while state.live.busy() {
            assert!(
                t0.elapsed() < Duration::from_secs(60),
                "scan did not finish"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Fails when the window since `t0` took `limit` or more. Each step comes with the instant it
    /// ended; the time of each one goes to the log even when the test passes, so CI shows how
    /// near the limit a machine is (written to stderr itself: the harness hides `eprintln!`).
    fn assert_within(what: &str, t0: Instant, steps: &[(&str, Instant)], limit: Duration) {
        use std::io::Write;
        let total = steps.last().unwrap().1 - t0;
        let mut line = format!("time: {what}: {total:.1?} of {limit:?}");
        let mut from = t0;
        for (step, end) in steps {
            line += &format!("; {step} {:.1?}", *end - from);
            from = *end;
        }
        let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
        assert!(total < limit, "{line}");
    }

    #[test]
    fn write_commands_over_ipc() {
        let (app, webview, _tmp) = app_on_fixtures("write");
        scan_and_wait(&app, &webview);
        let (instance_id, dir) = acme_142(&webview);
        let spec_path = dir.join("spec.md");
        let original = std::fs::read(&spec_path).unwrap();

        // Open: text, format and base; locks by name (EDT-08).
        let file = invoke(
            &webview,
            "open_for_edit",
            json!({ "instanceId": instance_id, "name": "spec.md" }),
        )
        .unwrap();
        assert_eq!(file["locked"], Value::Null);
        assert_eq!(file["readOnly"], false);
        let base = file["fingerprint"].as_str().unwrap().to_owned();
        let format = file["format"].clone();
        let text = file["text"].as_str().unwrap().to_owned();
        assert_eq!(
            quire_core::write::encode(&text, &serde_json::from_value(format.clone()).unwrap()),
            original
        );
        for (name, code) in [
            ("lessons.jsonl", "edit_jsonl"),
            ("payload.json", "edit_not_markdown"),
        ] {
            let f = invoke(
                &webview,
                "open_for_edit",
                json!({ "instanceId": instance_id, "name": name }),
            )
            .unwrap();
            assert_eq!(f["locked"]["code"], code, "{name}");
        }

        // Save with the right base: written, new base returned.
        let edited = format!("{text}\nLinha nova.\n");
        let saved = invoke(
            &webview,
            "save_file",
            json!({ "input": {
            "instanceId": instance_id, "name": "spec.md", "text": edited, "format": format,
            "base": base, "confirmMixed": false } }),
        )
        .unwrap();
        let disk = std::fs::read(&spec_path).unwrap();
        assert_eq!(
            disk,
            quire_core::write::encode(&edited, &serde_json::from_value(format.clone()).unwrap())
        );
        let new_base = saved["fingerprint"].as_str().unwrap().to_owned();
        assert_eq!(
            invoke(
                &webview,
                "file_fingerprint",
                json!({ "instanceId": instance_id, "name": "spec.md" })
            )
            .unwrap(),
            json!(new_base)
        );
        wait_scan(&app);

        // The old base is a conflict now; the disk keeps what is there.
        let stale = invoke(
            &webview,
            "save_file",
            json!({ "input": {
            "instanceId": instance_id, "name": "spec.md", "text": "mine", "format": format,
            "base": base, "confirmMixed": false } }),
        );
        assert_eq!(stale.unwrap_err()["code"], "write_conflict");
        assert_eq!(std::fs::read(&spec_path).unwrap(), disk);

        // Names outside the Markdown files of the folder are refused by the shell (SAV-09).
        for name in [
            "lessons.jsonl",
            "gates.jsonl",
            "payload.json",
            "../spec.md",
            "a/b.md",
            "missing.md",
        ] {
            let r = invoke(
                &webview,
                "save_file",
                json!({ "input": {
                "instanceId": instance_id, "name": name, "text": "x", "format": format,
                "base": new_base, "confirmMixed": false } }),
            );
            assert_eq!(r.unwrap_err()["code"], "write_refused", "{name}");
        }

        // Mixed line endings need the confirmation (SAV-03).
        let mut mixed = format.clone();
        mixed["mixed"] = json!(true);
        let r = invoke(
            &webview,
            "save_file",
            json!({ "input": {
            "instanceId": instance_id, "name": "spec.md", "text": "x", "format": mixed,
            "base": new_base, "confirmMixed": false } }),
        );
        assert_eq!(r.unwrap_err()["code"], "write_mixed_eol");
        assert_eq!(std::fs::read(&spec_path).unwrap(), disk);

        // Copy: a new file, the original untouched (CNF-08).
        let copy = invoke(
            &webview,
            "save_copy",
            json!({ "instanceId": instance_id, "name": "spec.md",
            "text": "buffer", "format": format, "stamp": "20261116-120000" }),
        )
        .unwrap();
        assert_eq!(copy["name"], "spec.conflito-20261116-120000.md");
        assert_eq!(
            std::fs::read(dir.join("spec.conflito-20261116-120000.md")).unwrap(),
            b"buffer"
        );
        assert_eq!(std::fs::read(&spec_path).unwrap(), disk);
        wait_scan(&app);

        // Checkbox writes are refused while the project has not opted in (CHK-01).
        let tasks = invoke(&webview, "get_tasks", json!({ "instanceId": instance_id })).unwrap();
        assert_eq!(tasks["checkbox"], false);
        let r = invoke(
            &webview,
            "toggle_task",
            json!({ "instanceId": instance_id, "taskId": "T8",
            "line": 1, "done": false, "base": tasks["fingerprint"] }),
        );
        assert_eq!(r.unwrap_err()["code"], "checkbox_off");

        // Orphan temps: listed on request, never in the file list, removed only by name (SAV-10).
        let orphan = quire_core::write::temp_name("spec.md", 4242, 1);
        std::fs::write(dir.join(&orphan), b"partial").unwrap();
        let listed = invoke(
            &webview,
            "orphan_temps",
            json!({ "instanceId": instance_id }),
        )
        .unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["name"], json!(orphan));
        let token = &listed[0]["token"];
        scan_and_wait(&app, &webview);
        let (instance_id, _) = acme_142(&webview);
        let detail_files = invoke(&webview, "get_spec", json!({ "specId": invoke(&webview, "list_projects", json!({})).unwrap()[1]["specs"].as_array().unwrap().iter().find(|s| s["folder"] == "acme-142-service-tokens").unwrap()["id"] })).unwrap();
        assert!(
            !detail_files["others"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o.as_str().unwrap().ends_with(".tmp")),
            "{detail_files}"
        );
        invoke(
            &webview,
            "remove_orphan_temp",
            json!({ "instanceId": instance_id, "name": orphan, "token": token }),
        )
        .unwrap();
        assert!(!dir.join(&orphan).exists());
        let r = invoke(
            &webview,
            "remove_orphan_temp",
            json!({ "instanceId": instance_id, "name": "spec.md", "token": token }),
        );
        assert_eq!(r.unwrap_err()["code"], "write_refused");
        assert!(spec_path.exists());
    }

    /// ESC-02: what an interrupted removal set apart may be a file of the person. It is listed
    /// without a token, and the command refuses it with the one an older listing would have given.
    #[test]
    fn esc_02_what_a_removal_set_apart_is_listed_and_never_removed() {
        let (app, webview, _tmp) = app_on_fixtures("set_apart");
        // No watcher, which would scan again in the middle of the test.
        commands::run_scan(app.handle()).unwrap();
        let (instance_id, dir) = acme_142(&webview);
        let apart = ".removing.quire-42-1.tmp";
        let save = quire_core::write::temp_name("spec.md", 4242, 1);
        std::fs::write(dir.join(apart), b"of the user").unwrap();
        std::fs::write(dir.join(&save), b"partial").unwrap();
        let in_worktree = |name: &str| {
            let root = dir.ancestors().find(|d| d.join(".specs").is_dir()).unwrap();
            let dir = quire_core::scope::Dir::open(root, &dir).unwrap();
            dir.token(name.as_ref()).unwrap().unwrap()
        };
        let by_id = json!({ "instanceId": instance_id });
        for _ in 0..2 {
            let listed = invoke(&webview, "orphan_temps", by_id.clone()).unwrap();
            let item = |name: &str| {
                let mut all = listed.as_array().unwrap().iter();
                all.find(|t| t["name"] == name).unwrap().clone()
            };
            assert_eq!(item(&save)["token"], json!(in_worktree(&save)));
            assert_eq!(item(apart), json!({ "name": apart, "token": null }));
            let r = invoke(
                &webview,
                "remove_orphan_temp",
                json!({ "instanceId": instance_id, "name": apart, "token": in_worktree(apart) }),
            );
            assert_eq!(r.unwrap_err()["code"], "write_refused");
            assert_eq!(std::fs::read(dir.join(apart)).unwrap(), b"of the user");
        }
    }

    /// ESC-02, ESC-03: a spec folder replaced by a link out of the worktree after the scan. The
    /// commands say why, name nothing of the target and delete nothing in it; the next scan
    /// drops the copy and reports the folder.
    #[cfg(unix)]
    #[test]
    fn esc_03_a_folder_that_came_to_lead_outside_says_so() {
        let (app, webview, tmp) = app_on_fixtures("outside");
        // No watcher, which would scan again in the middle of the test.
        commands::run_scan(app.handle()).unwrap();
        let (instance_id, dir) = acme_142(&webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = list[1]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-142-service-tokens")
            .unwrap()["id"]
            .clone();
        let orphan = quire_core::write::temp_name("spec.md", 4242, 1);
        std::fs::write(dir.join(&orphan), b"partial").unwrap();
        let by_id = json!({ "instanceId": instance_id });
        let listed = invoke(&webview, "orphan_temps", by_id.clone()).unwrap();
        let token = &listed[0]["token"];

        let away = tmp.path().join("secret-folder");
        std::fs::rename(&dir, &away).unwrap();
        std::os::unix::fs::symlink(&away, &dir).unwrap();

        let get = json!({ "specId": spec, "instanceId": instance_id });
        let remove = json!({ "instanceId": instance_id, "name": orphan, "token": token });
        for (command, args) in [
            ("get_spec", get),
            ("orphan_temps", by_id),
            ("remove_orphan_temp", remove),
        ] {
            let e = invoke(&webview, command, args).unwrap_err();
            assert_eq!(e["code"], "folder_outside", "{command}: {e}");
            assert!(!e.to_string().contains("secret"), "{command}: {e}");
        }
        assert!(away.join(&orphan).exists());

        commands::run_scan(app.handle()).unwrap();
        triage_view::after_scan(app.handle(), None);
        let all = json!({ "filter": { "projects": [], "kinds": [] } });
        let queue = invoke(&webview, "triage_queue", all).unwrap();
        let said = queue["pathErrors"].as_array().unwrap();
        assert!(
            said.iter()
                .any(|e| e["code"] == "folder_outside" && e["path"] == json!(dir)),
            "{said:?}"
        );
        assert!(!queue.to_string().contains("secret"));
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        assert!(!list.to_string().contains("secret"));
        assert!(!list.to_string().contains(dir.to_str().unwrap()));
    }

    /// MSG-04: pipes in the place of files of a spec. The spec keeps its tabs, and each file says
    /// that it was not read. No command waits for a writer: the test would never end.
    #[cfg(unix)]
    #[test]
    fn msg_04_a_spec_whose_files_are_pipes_opens_and_says_so() {
        let (app, webview, _tmp) = app_on_fixtures("pipes");
        // No watcher, which would scan again in the middle of the test.
        commands::run_scan(app.handle()).unwrap();
        let (instance_id, dir) = acme_142(&webview);
        for name in ["spec.md", "tasks.md", "gates.jsonl"] {
            let _ = std::fs::remove_file(dir.join(name));
            let made = std::process::Command::new("mkfifo")
                .arg(dir.join(name))
                .status()
                .unwrap();
            assert!(made.success(), "mkfifo {name}");
        }
        commands::run_scan(app.handle()).unwrap();
        triage_view::after_scan(app.handle(), None);

        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let specs = list[1]["specs"].as_array().unwrap();
        let spec = specs
            .iter()
            .find(|s| s["folder"] == "acme-142-service-tokens")
            .expect("a folder whose spec.md is a pipe is still a spec");
        let get = json!({ "specId": spec["id"], "instanceId": instance_id });
        let shown = invoke(&webview, "get_spec", get).unwrap();
        assert!(shown["tabs"].to_string().contains("spec.md"), "{shown}");

        let by_id = json!({ "instanceId": instance_id });
        let read = json!({ "instanceId": instance_id, "name": "spec.md" });
        for (command, args) in [
            ("read_file", read),
            ("get_tasks", by_id.clone()),
            ("get_gates", by_id),
        ] {
            let e = invoke(&webview, command, args).unwrap_err();
            assert_eq!(e["code"], "special_file", "{command}: {e}");
        }
        let all = json!({ "filter": { "projects": [], "kinds": [] } });
        let queue = invoke(&webview, "triage_queue", all).unwrap().to_string();
        assert!(queue.contains("special_file"), "{queue}");
    }

    /// Moves the folder `at` to `aside` and puts a link to `target` in its place: a junction on
    /// Windows, which needs no privilege. The watcher and a scan may have it open for an instant.
    fn swap_folder(at: &std::path::Path, aside: &std::path::Path, target: &std::path::Path) {
        rename_folder(at, aside);
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, at).unwrap();
        #[cfg(windows)]
        {
            let win = |p: &std::path::Path| {
                let p = p.to_string_lossy().replace('/', "\\");
                p.strip_prefix(r"\\?\").unwrap_or(&p).to_owned()
            };
            let out = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J", &win(at), &win(target)])
                .output()
                .unwrap();
            assert!(out.status.success(), "mklink /J failed: {out:?}");
        }
    }

    fn rename_folder(from: &std::path::Path, to: &std::path::Path) {
        let mut tries = 50;
        while let Err(e) = std::fs::rename(from, to) {
            tries -= 1;
            assert!(tries > 0, "{}: {e}", from.display());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The root of `acme_gateway` in the app of [`app_on_fixtures`], after a scan, and a folder out
    /// of every project with a spec named `secret-1`.
    fn a_project_and_a_secret_place(
        app: &tauri::App<MockRuntime>,
        webview: &WebviewWindow<MockRuntime>,
        tmp: &std::path::Path,
    ) -> (PathBuf, PathBuf) {
        scan_and_wait(app, webview);
        let root = acme_142(webview)
            .1
            .ancestors()
            .nth(3)
            .unwrap()
            .to_path_buf();
        let away = tmp.canonicalize().unwrap().join("secret-place");
        std::fs::create_dir_all(away.join("features/secret-1")).unwrap();
        std::fs::write(away.join("features/secret-1/spec.md"), "# Secret\n").unwrap();
        (root, away)
    }

    /// Waits until the watcher refuses these folders and no other, and returns its status.
    fn wait_refused(
        app: &tauri::App<MockRuntime>,
        webview: &WebviewWindow<MockRuntime>,
        refused: &[&std::path::Path],
    ) -> Value {
        let expected: Vec<Value> = refused.iter().map(|p| json!(p)).collect();
        let until = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let now = invoke(webview, "get_watch_status", json!({})).unwrap();
            let said = now["refused"].as_array().unwrap();
            let paths: Vec<Value> = said.iter().map(|e| e["path"].clone()).collect();
            if paths == expected {
                assert!(said.iter().all(|e| e["code"] == "folder_outside"), "{now}");
                assert!(!now.to_string().contains("secret"), "{now}");
                return now;
            }
            assert!(
                std::time::Instant::now() < until,
                "expected {expected:?}: {now}\n{}",
                crate::live::raw_events(app.handle()).join("\n")
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// ESC-01, ESC-03: folders that came to lead out of their project while the app runs are not
    /// watched, the watcher says so by their own names, and it looks again when they are back:
    /// the `.specs` of a project, then the whole project. Windows does not let the project be
    /// swapped while its `.specs` is watched; see the next test for when it does.
    #[test]
    fn esc_01_esc_03_the_watcher_says_what_it_refuses_and_looks_again() {
        let (app, webview, tmp) = app_on_fixtures("watch-refused");
        let (root, away) = a_project_and_a_secret_place(&app, &webview, tmp.path());
        let wait = |refused: &[&std::path::Path]| wait_refused(&app, &webview, refused);
        let repos = wait(&[])["repos"].as_u64().unwrap();

        let specs = root.join(".specs");
        let aside = tmp.path().join("aside");
        swap_folder(&specs, &aside, &away);
        // The root is still watched, so the folder put back is seen without a manual scan.
        assert_eq!(wait(&[&specs])["repos"].as_u64().unwrap(), repos);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        assert!(!list.to_string().contains("secret"), "{list}");
        remove_folder_link(&specs);
        rename_folder(&aside, &specs);
        assert_eq!(wait(&[])["repos"].as_u64().unwrap(), repos);
        wait_scan(&app);

        // The root itself: the scan does not follow it, and the status says why it is gone.
        #[cfg(unix)]
        {
            swap_folder(&root, &aside, &away);
            scan_and_wait(&app, &webview);
            assert!(wait(&[&root])["repos"].as_u64().unwrap() < repos);
            remove_folder_link(&root);
            rename_folder(&aside, &root);
        }
        // Windows does not rename a folder while something under it is open, and the watch of
        // `.specs` keeps it open. Asked for a whole second, so that a scan or a `git` that had
        // a file open for an instant is not what refused it.
        #[cfg(windows)]
        {
            assert_eq!(wait(&[])["polled"], 0, "a polled folder is not kept open");
            for _ in 0..20 {
                let e = std::fs::rename(&root, &aside).unwrap_err();
                assert_eq!(e.raw_os_error(), Some(5), "ERROR_ACCESS_DENIED: {e}");
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(specs.is_dir() && !aside.exists());
        }
        scan_and_wait(&app, &webview);
        assert_eq!(wait(&[])["repos"].as_u64().unwrap(), repos);
    }

    /// ESC-01, ESC-03: the whole project is swapped while its `.specs` is already refused, the
    /// one way to do it on Windows with the app open. The old `.specs` stays inside the project:
    /// a watch of it that was not let go would not let Windows rename the project.
    #[test]
    fn esc_01_esc_03_a_project_swapped_while_its_specs_are_refused_is_refused_as_a_whole() {
        let (app, webview, tmp) = app_on_fixtures("watch-refused-root");
        let (root, away) = a_project_and_a_secret_place(&app, &webview, tmp.path());
        let wait = |refused: &[&std::path::Path]| wait_refused(&app, &webview, refused);
        let repos = wait(&[])["repos"].as_u64().unwrap();

        let specs = root.join(".specs");
        let old_specs = root.join("old-specs");
        swap_folder(&specs, &old_specs, &away);
        assert_eq!(wait(&[&specs])["repos"].as_u64().unwrap(), repos);
        wait_scan(&app);

        let aside = tmp.path().join("aside");
        swap_folder(&root, &aside, &away);
        scan_and_wait(&app, &webview);
        assert!(wait(&[&root])["repos"].as_u64().unwrap() < repos);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        assert!(!list.to_string().contains("secret"), "{list}");

        // Put back one at a time: each refusal goes away with its own cause.
        remove_folder_link(&root);
        rename_folder(&aside, &root);
        scan_and_wait(&app, &webview);
        assert_eq!(wait(&[&specs])["repos"].as_u64().unwrap(), repos);
        remove_folder_link(&specs);
        rename_folder(&old_specs, &specs);
        assert_eq!(wait(&[])["repos"].as_u64().unwrap(), repos);
    }

    /// Removes a link to a folder, not what it leads to.
    fn remove_folder_link(at: &std::path::Path) {
        #[cfg(unix)]
        std::fs::remove_file(at).unwrap();
        #[cfg(windows)]
        std::fs::remove_dir(at).unwrap();
    }

    #[test]
    fn a_save_settles_without_a_reload_cycle() {
        // T19 / TD-14: the app's own write is reconciled (by the write itself and maybe once
        // more by the watcher, merged when they overlap), and then everything stays quiet.
        use tauri::Listener;
        let (app, webview, _tmp) = app_on_fixtures("no-cycle");
        scan_and_wait(&app, &webview);
        let (instance_id, dir) = acme_142(&webview);
        // Let the watcher start and the first events of the scan pass.
        std::thread::sleep(Duration::from_millis(800));
        wait_scan(&app);
        let changed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = changed.clone();
        app.listen("spec://changed", move |_| {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let state = app.state::<state::AppState>();
        let runs = |s: &state::AppState| s.live.runs.load(std::sync::atomic::Ordering::SeqCst);
        let before = runs(&state);
        let file = invoke(
            &webview,
            "open_for_edit",
            json!({ "instanceId": instance_id, "name": "spec.md" }),
        )
        .unwrap();
        let text = format!("{}\nOutra linha.\n", file["text"].as_str().unwrap());
        invoke(
            &webview,
            "save_file",
            json!({ "input": {
            "instanceId": instance_id, "name": "spec.md", "text": text, "format": file["format"],
            "base": file["fingerprint"], "confirmMixed": false } }),
        )
        .unwrap();
        std::thread::sleep(Duration::from_secs(3));
        wait_scan(&app);
        let after_save = runs(&state);
        let events = changed.load(std::sync::atomic::Ordering::SeqCst);
        assert!(
            (1..=2).contains(&(after_save - before)),
            "{} reconciliations",
            after_save - before
        );
        assert!((1..=2).contains(&events), "{events} spec://changed events");
        // Quiet afterwards: nothing writes again, so nothing reconciles again.
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(
            runs(&state),
            after_save,
            "reconciliation cycle after a save"
        );
        assert_eq!(changed.load(std::sync::atomic::Ordering::SeqCst), events);
        assert!(
            std::fs::read_to_string(dir.join("spec.md"))
                .unwrap()
                .ends_with("Outra linha.\n")
        );
    }

    #[test]
    fn saving_one_identical_copy_makes_the_versions_badge_appear() {
        // INS-03: ACME-142 has identical copies in the fixtures (three: main, the acme-142
        // worktree and the acme-170 one); a save in one of them makes them diverge, and the
        // badge appears within 2 s with the number of versions: the new one and the one the other
        // copies share (FIL-03).
        let (app, webview, _tmp) = app_on_fixtures("versions");
        scan_and_wait(&app, &webview);
        let spec_of = |w: &WebviewWindow<MockRuntime>| -> Value {
            let list = invoke(w, "list_projects", json!({})).unwrap();
            list[1]["specs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["folder"] == "acme-142-service-tokens")
                .unwrap()
                .clone()
        };
        let before = spec_of(&webview);
        assert_eq!(before["versionsBadge"], Value::Null, "{before}");
        assert!(before["instances"].as_array().unwrap().len() > 2);
        let (instance_id, _) = acme_142(&webview);
        let file = invoke(
            &webview,
            "open_for_edit",
            json!({ "instanceId": instance_id, "name": "spec.md" }),
        )
        .unwrap();
        let t0 = Instant::now();
        invoke(&webview, "save_file", json!({ "input": {
            "instanceId": instance_id, "name": "spec.md", "text": format!("{}\nSó nesta cópia.\n", file["text"].as_str().unwrap()),
            "format": file["format"], "base": file["fingerprint"], "confirmMixed": false } })).unwrap();
        let saved = Instant::now();
        wait_scan(&app);
        let scanned = Instant::now();
        let after = spec_of(&webview);
        let listed = Instant::now();
        assert_eq!(after["versionsBadge"], 2, "{after}");
        let detail = invoke(
            &webview,
            "get_spec",
            json!({ "specId": after["id"], "instanceId": instance_id }),
        )
        .unwrap();
        assert_eq!(detail["spec"]["versionsBadge"], 2);
        let steps = [
            ("save_file", saved),
            ("wait_scan", scanned),
            ("list_projects", listed),
            ("get_spec", Instant::now()),
        ];
        assert_within("save (INS-03)", t0, &steps, Duration::from_secs(2));
    }

    #[test]
    fn triage_queue_filters_by_intersection_and_resolves_in_the_same_copy() {
        // QUE-01..03, QUE-06, R4 over IPC, with the v0.3 lab as a second scan path.
        let config = "scan_paths = [\"ws/projects\", \"ws/lab\"]\n[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, _tmp) = app_on_fixtures_with("triage", config);
        scan_and_wait(&app, &webview);
        let all = json!({ "filter": { "projects": [], "kinds": [] } });
        let queue = invoke(&webview, "triage_queue", all.clone()).unwrap();
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let defects = instance_at(&list, "lab/acme_lab/.specs/features/spec-11-defects");
        let groups = queue["groups"].as_array().unwrap();
        assert_eq!(queue["total"].as_u64(), Some(groups.len() as u64));
        assert!(queue["specs"].as_u64().unwrap() > 0);
        // An unknown result never makes a row: every copy listed has at least one reason.
        for g in groups {
            for c in g["copies"].as_array().unwrap() {
                assert!(!c["reasons"].as_array().unwrap().is_empty(), "{g}");
            }
        }
        let group = groups
            .iter()
            .find(|g| g["spec"] == "spec-11-defects")
            .expect("spec-11 has lint errors")
            .clone();
        let copy = group["copies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["copy"]["instanceId"] == defects)
            .unwrap()
            .clone();
        assert!(
            copy["copy"]["relPath"]
                .as_str()
                .unwrap()
                .ends_with("spec-11-defects")
        );
        let lint = copy["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["signal"]["kind"] == "lint-error")
            .unwrap()
            .clone();

        // Project and kind combine by intersection (QUE-03); the answer echoes its filter (QUE-05).
        let project = group["project"].clone();
        let filter = json!({ "projects": [project], "kinds": ["lint-error"] });
        let narrow = invoke(&webview, "triage_queue", json!({ "filter": filter })).unwrap();
        assert_eq!(narrow["filter"], filter);
        assert_eq!(narrow["total"], queue["total"]);
        let narrow_groups = narrow["groups"].as_array().unwrap();
        assert!(narrow_groups.iter().any(|g| g["spec"] == "spec-11-defects"));
        for g in narrow_groups {
            assert_eq!(g["project"], project);
            assert!(g["divergence"].is_null());
            for c in g["copies"].as_array().unwrap() {
                for r in c["reasons"].as_array().unwrap() {
                    assert_eq!(r["signal"]["kind"], "lint-error");
                }
            }
        }
        let none = json!({ "filter": { "projects": ["acme_nowhere"], "kinds": [] } });
        let empty = invoke(&webview, "triage_queue", none).unwrap();
        assert!(empty["groups"].as_array().unwrap().is_empty());
        assert!(empty["waiting"].as_array().unwrap().is_empty());

        // Acting on the reason re-resolves it in the same copy (QUE-02, R4).
        let target = json!({
            "project": copy["copy"]["identity"]["project"],
            "spec": copy["copy"]["identity"]["spec"],
            "copy": copy["copy"]["identity"]["copy"],
            "key": lint["key"],
        });
        let resolved = invoke(&webview, "triage_resolve", json!({ "target": target })).unwrap();
        assert_eq!(resolved["resolution"]["kind"], "found", "{resolved}");
        assert_eq!(resolved["instanceId"].as_u64(), Some(defects));
        assert_eq!(resolved["specId"], group["specId"]);
        let mut stale = target.clone();
        stale["key"] = json!("0000000000000000");
        let gone = invoke(&webview, "triage_resolve", json!({ "target": stale })).unwrap();
        assert_eq!(gone["resolution"]["kind"], "gone");
        assert!(gone["instanceId"].is_null());

        // A configuration change drops the queue until the next triage (QUE-04: loading).
        triage_view::reset(app.handle());
        assert!(
            invoke(&webview, "triage_queue", all.clone())
                .unwrap()
                .is_null()
        );
        triage_view::after_scan(app.handle(), None);
        assert!(!invoke(&webview, "triage_queue", all).unwrap().is_null());
    }

    #[test]
    fn the_queue_lists_a_copy_changed_since_seen_until_it_is_seen_again() {
        // A3c feeding A2b: "alterada" is a reason of the queue, and seeing the file clears it.
        let (app, webview, _tmp) = app_on_fixtures("queue-changed");
        scan_and_wait(&app, &webview);
        let (id, dir) = acme_142(&webview);
        let changed_in_queue = || {
            let only = json!({ "filter": { "projects": [], "kinds": ["changed"] } });
            let queue = invoke(&webview, "triage_queue", only).unwrap();
            queue["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|g| g["copies"].as_array().unwrap().clone())
                .filter(|c| c["copy"]["instanceId"] == id)
                .flat_map(|c| c["reasons"].as_array().unwrap().clone())
                .collect::<Vec<Value>>()
        };
        let mark = |fp: &Value| {
            invoke(
                &webview,
                "mark_seen",
                json!({ "instanceId": id, "name": "spec.md", "fingerprint": fp, "origin": "direct" }),
            )
            .unwrap()
        };
        let read = || {
            invoke(
                &webview,
                "read_file",
                json!({ "instanceId": id, "name": "spec.md" }),
            )
            .unwrap()
        };
        let v1 = read();
        assert_eq!(mark(&v1["fingerprint"])["shown"]["kind"], "marked");
        assert!(changed_in_queue().is_empty());

        // The agent writes V2; the reconciliation that follows puts the copy in the queue.
        let v2_text = format!("{}\nLinha nova, sintética.\n", v1["text"].as_str().unwrap());
        std::fs::write(dir.join("spec.md"), &v2_text).unwrap();
        scan_and_wait(&app, &webview);
        let reasons = changed_in_queue();
        assert_eq!(reasons.len(), 1, "{reasons:?}");
        assert_eq!(reasons[0]["signal"]["kind"], "changed");

        // Seeing V2 moves the mark and refreshes the queue at once, with no scan.
        assert_eq!(mark(&read()["fingerprint"])["shown"]["kind"], "marked");
        assert!(changed_in_queue().is_empty());
    }

    #[test]
    fn the_queue_marks_a_changed_row_seen_with_the_seen_undo() {
        // T32 QAC-01/QAC-04: only "alterada" is clearable by seeing; the queue's "Marcar como
        // visto" fixes the listed files with the T14 mark, and `undo_seen` brings the row back.
        let (app, webview, _tmp) = app_on_fixtures("queue-mark-seen");
        scan_and_wait(&app, &webview);
        let (id, dir) = acme_142(&webview);
        let all = json!({ "filter": { "projects": [], "kinds": [] } });
        let reasons = || {
            let queue = invoke(&webview, "triage_queue", all.clone()).unwrap();
            queue["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|g| g["copies"].as_array().unwrap().clone())
                .flat_map(|c| c["reasons"].as_array().unwrap().clone())
                .collect::<Vec<Value>>()
        };
        let changed_here = || {
            let queue = invoke(&webview, "triage_queue", all.clone()).unwrap();
            queue["groups"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|g| g["copies"].as_array().unwrap().clone())
                .filter(|c| c["copy"]["instanceId"] == id)
                .flat_map(|c| c["reasons"].as_array().unwrap().clone())
                .filter(|r| r["signal"]["kind"] == "changed")
                .count()
        };
        for r in reasons() {
            let seeable = r["signal"]["kind"] == "changed";
            assert_eq!(r["clearedBySeen"], seeable, "{r}");
        }
        let v1 = invoke(
            &webview,
            "read_file",
            json!({ "instanceId": id, "name": "spec.md" }),
        )
        .unwrap();
        invoke(
            &webview,
            "mark_seen",
            json!({ "instanceId": id, "name": "spec.md", "fingerprint": v1["fingerprint"], "origin": "direct" }),
        )
        .unwrap();
        let v2_text = format!("{}\nLinha nova, sintética.\n", v1["text"].as_str().unwrap());
        std::fs::write(dir.join("spec.md"), &v2_text).unwrap();
        scan_and_wait(&app, &webview);
        assert_eq!(changed_here(), 1);

        // A file outside the copy's index, or not Markdown, is ignored.
        let bulk = invoke(
            &webview,
            "mark_files_seen",
            json!({ "instanceId": id, "names": ["spec.md", "gates.jsonl", "../other.md"] }),
        )
        .unwrap();
        assert_eq!(bulk["changed"], 1, "{bulk}");
        assert_eq!(changed_here(), 0);
        assert_eq!(
            invoke(&webview, "undo_seen", json!({ "token": bulk["token"] })).unwrap(),
            true
        );
        assert_eq!(changed_here(), 1);
    }

    /// Instance id of the copy whose folder ends with `suffix` (path separators normalized).
    fn instance_at(list: &Value, suffix: &str) -> u64 {
        for p in list.as_array().unwrap() {
            for s in p["specs"].as_array().unwrap() {
                for i in s["instances"].as_array().unwrap() {
                    let path = i["path"].as_str().unwrap().replace('\\', "/");
                    if path.ends_with(suffix) {
                        return i["id"].as_u64().unwrap();
                    }
                }
            }
        }
        panic!("no instance ending with {suffix}");
    }

    #[test]
    fn references_over_ipc_stay_in_their_spec_and_list_citing_specs() {
        // REF-03..REF-05, REF-08 over IPC, with the v0.3 lab as a second scan path.
        let config = "scan_paths = [\"ws/projects\", \"ws/lab\"]\n[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, _tmp) = app_on_fixtures_with("references", config);
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        for spec in ["spec-10-clean", "spec-12-collide"] {
            let id = instance_at(&list, &format!("lab/acme_lab/.specs/features/{spec}"));
            let uses = invoke(
                &webview,
                "referenced_by",
                json!({ "input": { "instanceId": id, "kind": "requirement", "key": "TOK-01" } }),
            )
            .unwrap();
            let uses = uses.as_array().unwrap();
            assert!(!uses.is_empty());
            assert!(uses.iter().all(|u| u["folder"] == spec), "{spec}: {uses:?}");
        }
        let acme = instance_at(
            &list,
            "projects/acme_gateway/.specs/features/acme-142-service-tokens",
        );
        let citing = invoke(
            &webview,
            "referenced_by",
            json!({ "input": { "instanceId": acme, "kind": "issueKey", "key": "ACME-142" } }),
        )
        .unwrap();
        let from_lab: Vec<&Value> = citing
            .as_array()
            .unwrap()
            .iter()
            .filter(|u| u["folder"] == "spec-12-collide")
            .collect();
        assert_eq!(from_lab.len(), 1, "{citing}");
        assert_eq!(
            (
                from_lab[0]["project"].as_str(),
                from_lab[0]["otherProject"].as_bool()
            ),
            (Some("acme_lab"), Some(true))
        );

        let defects = instance_at(&list, "lab/acme_lab/.specs/features/spec-11-defects");
        let refs = invoke(
            &webview,
            "references_at",
            json!({ "instanceId": defects, "file": "spec.md" }),
        )
        .unwrap();
        let find = |k: &str| {
            refs.as_array()
                .unwrap()
                .iter()
                .find(|r| r["key"] == k)
                .unwrap()
                .clone()
        };
        assert_eq!(find("AD-099")["target"]["broken"], "missing_definition");
        assert_eq!(find("TD-07")["target"]["kind"], "text");
        assert_eq!(find("falta.md")["target"]["kind"], "broken");

        // REF-06: TOK-01 of spec-10 leads to T1, its validation row and the gate of its commit.
        let clean = instance_at(&list, "lab/acme_lab/.specs/features/spec-10-clean");
        let chain = invoke(
            &webview,
            "evidence_chain",
            json!({ "instanceId": clean, "id": "TOK-01" }),
        )
        .unwrap();
        assert_eq!(chain["tasks"][0]["id"], "T1", "{chain}");
        assert_eq!(chain["validation"][0]["line"], 5);
        assert_eq!(chain["gates"].as_array().unwrap().len(), 1);
        assert_eq!(chain["gap"], Value::Null);
        let commit = chain["tasks"][0]["commits"][0].as_str().unwrap().to_owned();
        assert!(
            chain["gates"][0]["run"]["head"]
                .as_str()
                .unwrap()
                .starts_with(&commit)
        );
        let none = invoke(
            &webview,
            "evidence_chain",
            json!({ "instanceId": defects, "id": "DEF-03" }),
        )
        .unwrap();
        assert_eq!(none["gap"], "no_task");

        // REF-09: a path in the spec folder opens its tab; code stays a repository path.
        let here = invoke(
            &webview,
            "locate_file_line",
            json!({ "instanceId": clean, "key": ".specs/features/spec-10-clean/design.md:3" }),
        )
        .unwrap();
        assert_eq!(
            (here["specFile"].as_str(), here["lines"][0].as_u64()),
            (Some("design.md"), Some(3))
        );
        let code = invoke(
            &webview,
            "locate_file_line",
            json!({ "instanceId": clean, "key": "src\\catalog.rs:6" }),
        )
        .unwrap();
        assert_eq!(
            (code["path"].as_str(), code["specFile"].as_str()),
            (Some("src/catalog.rs"), None)
        );
        let far = invoke(
            &webview,
            "locate_file_line",
            json!({ "instanceId": clean, "key": "../../etc/passwd:1" }),
        )
        .unwrap();
        assert_eq!(far["broken"], "outside_repo");
        let refused = invoke(
            &webview,
            "open_in_default_app",
            json!({ "instanceId": clean, "path": "../../outside.txt" }),
        )
        .unwrap_err();
        assert_eq!(refused["code"], "outside_repo");
    }

    /// Every file under `root` with its bytes.
    fn tree_of(root: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    let bytes = std::fs::read(&p).unwrap();
                    out.insert(p, bytes);
                }
            }
        }
        out
    }

    #[test]
    fn a_lint_says_which_version_of_each_file_it_read_and_writes_nothing() {
        // LED-03, LED-06: the version in the report is the one the editor opens the file with, so
        // the UI can tell a result for the text on screen from an older one.
        let config = "scan_paths = [\"ws/lab\"]\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("lint-version", config);
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let defects = instance_at(&list, "lab/acme_lab/.specs/features/spec-11-defects");
        let lab = tmp.path().join("ws").join("lab");
        let spec = lab
            .join("acme_lab")
            .join(".specs")
            .join("features")
            .join("spec-11-defects")
            .join("spec.md");
        let before = tree_of(&lab);
        let lint = || invoke(&webview, "lint_spec", json!({ "instanceId": defects })).unwrap();
        let opened = || {
            let args = json!({ "instanceId": defects, "name": "spec.md" });
            invoke(&webview, "open_for_edit", args).unwrap()["fingerprint"].clone()
        };
        let version = |report: &Value| {
            report["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["name"] == "spec.md")
                .unwrap()["fingerprint"]
                .clone()
        };
        let first = version(&lint());
        assert!(first.is_string());
        assert_eq!(first, opened());
        assert_eq!(tree_of(&lab), before, "opening and linting write nothing");

        // Saved by another program with CRLF: the next lint names the new version.
        let text = std::fs::read_to_string(&spec).unwrap();
        std::fs::write(&spec, text.replace('\n', "\r\n")).unwrap();
        let second = version(&lint());
        assert_ne!(second, first);
        assert_eq!(second, opened());
    }

    #[test]
    fn lint_counts_after_the_scan_and_relints_only_the_changed_spec() {
        // LNT-04, LNT-05, LNT-08 over IPC, with the v0.3 lab as a second scan path.
        use std::sync::{Arc, Mutex};
        use tauri::Listener;
        let config = "scan_paths = [\"ws/projects\", \"ws/lab\"]\n[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("lint", config);
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let defects = instance_at(&list, "lab/acme_lab/.specs/features/spec-11-defects");
        let clean = instance_at(&list, "lab/acme_lab/.specs/features/spec-10-clean");
        let summary = invoke(&webview, "lint_summary", json!({})).unwrap();
        let of = |id: u64| {
            summary
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["instanceId"] == id)
                .cloned()
                .unwrap()
        };
        // spec-11: 3 errors and 8 warnings; its one info (criterion-without-evidence) does not count.
        assert_eq!(
            (
                of(defects)["errors"].as_u64(),
                of(defects)["warnings"].as_u64()
            ),
            (Some(3), Some(8))
        );
        assert_eq!(
            (of(clean)["errors"].as_u64(), of(clean)["warnings"].as_u64()),
            (Some(0), Some(0))
        );
        // Every copy seen by the scan was linted.
        let instances: usize = list
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["specs"].as_array().unwrap())
            .map(|s| s["instances"].as_array().unwrap().len())
            .sum();
        assert_eq!(summary.as_array().unwrap().len(), instances);

        // The lint of the whole workspace, timed (LNT-08; it runs after the index is released).
        let t0 = Instant::now();
        lint_view::after_scan(app.handle(), &[]);
        eprintln!(
            "lint of {instances} copies: {} ms",
            t0.elapsed().as_millis()
        );

        // Fix the duplicate id: only spec-11 is linted again, and the problem is gone.
        let seen: Arc<Mutex<Vec<Vec<u64>>>> = Arc::default();
        let sink = seen.clone();
        app.listen("lint://changed", move |e| {
            let v: Value = serde_json::from_str(e.payload()).unwrap();
            let ids = v["instanceIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_u64().unwrap())
                .collect();
            sink.lock().unwrap().push(ids);
        });
        let dir = tmp
            .path()
            .join("ws")
            .join("lab")
            .join("acme_lab")
            .join(".specs")
            .join("features")
            .join("spec-11-defects");
        let spec = dir.join("spec.md");
        let text = std::fs::read_to_string(&spec).unwrap().replace(
            "4. QUANDO a entrada se repete ENTÃO o sistema DEVE avisar. <!-- DEF-01 -->\n",
            "",
        );
        std::fs::write(&spec, text).unwrap();
        live::request_scan(app.handle(), vec![dir]).unwrap();
        let took = wait_for(
            "lint://changed for spec-11",
            Duration::from_secs(10),
            || !seen.lock().unwrap().is_empty(),
        );
        assert_eq!(
            seen.lock().unwrap()[0],
            [defects],
            "only the changed copy is linted again"
        );
        eprintln!(
            "lint://changed {} ms after the scan request",
            took.as_millis()
        );
        let report = invoke(&webview, "lint_spec", json!({ "instanceId": defects })).unwrap();
        let rules: Vec<&str> = report["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["rule"].as_str().unwrap())
            .collect();
        assert!(!rules.contains(&"duplicate-id"), "{rules:?}");
        assert!(rules.contains(&"unknown-id"));
        // The counts the status strip shows are those of the report (LNT-04: info does not count).
        let of = |sev: &str| {
            report["problems"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["severity"] == sev)
                .count() as u64
        };
        assert_eq!(report["errorCount"].as_u64(), Some(of("error")));
        assert_eq!(report["warningCount"].as_u64(), Some(of("warning")));
    }

    #[test]
    fn history_over_ipc_reads_the_lab_and_finds_task_commits() {
        // HIS-01..HIS-04 over IPC on the lab's real commits.
        let config = "scan_paths = [\"ws/lab\"]\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("history", config);
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let clean = instance_at(&list, "lab/acme_lab/.specs/features/spec-10-clean");
        let page = invoke(
            &webview,
            "history_log",
            json!({ "instanceId": clean, "page": 0, "callId": 1 }),
        )
        .unwrap();
        assert_eq!(page["commits"].as_array().unwrap().len(), 4, "{page}");
        assert_eq!(
            (page["partial"].as_bool(), page["shallow"].as_bool()),
            (Some(false), Some(false))
        );
        // The hash written in tasks.md opens its commit (HIS-04).
        let tasks = std::fs::read_to_string(
            tmp.path()
                .join("ws/lab/acme_lab/.specs/features/spec-10-clean/tasks.md"),
        )
        .unwrap();
        let short = tasks
            .lines()
            .find(|l| l.contains("T1: Listar tokens"))
            .unwrap()
            .rsplit('(')
            .next()
            .unwrap()
            .trim_end_matches(')')
            .to_owned();
        let detail = invoke(
            &webview,
            "history_commit",
            json!({ "instanceId": clean, "hash": short, "callId": 2 }),
        )
        .unwrap();
        assert!(
            detail["commit"]["subject"]
                .as_str()
                .unwrap()
                .ends_with("(T1)")
        );
        assert_eq!(
            detail["specFiles"][0]["path"],
            ".specs/features/spec-10-clean/summary.md"
        );
        let first = page["commits"][3]["hash"].as_str().unwrap();
        let old = invoke(
            &webview,
            "history_file",
            json!({ "instanceId": clean, "commit": first, "file": "summary.md", "callId": 3 }),
        )
        .unwrap();
        assert!(!old.as_str().unwrap().contains("T1 feita"));
        let changed = invoke(
            &webview,
            "history_changes",
            json!({ "instanceId": clean, "from": first, "to": null, "callId": 4 }),
        )
        .unwrap();
        assert_eq!(changed.as_array().unwrap().len(), 3, "{changed}");
        // Not found, invalid input and a file outside the folder are their own errors.
        let missing = invoke(
            &webview,
            "history_commit",
            json!({ "instanceId": clean, "hash": "0000000", "callId": 5 }),
        )
        .unwrap_err();
        assert_eq!(missing["code"], "commit_not_found");
        let bad = invoke(
            &webview,
            "history_commit",
            json!({ "instanceId": clean, "hash": "--all", "callId": 6 }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "invalid_hash");
        let outside = invoke(
            &webview,
            "history_file",
            json!({ "instanceId": clean, "commit": first, "file": "../STATE.md", "callId": 7 }),
        )
        .unwrap_err();
        assert_eq!(outside["code"], "invalid_path");
        invoke(&webview, "history_cancel", json!({ "callId": 99 })).unwrap();
    }

    #[test]
    fn a_missing_primary_file_is_created_from_the_template() {
        // NEW-02, NEW-03 over IPC on the lab: spec-12-collide only has spec.md.
        let config = "scan_paths = [\"ws/lab\"]\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("create", config);
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let id = instance_at(&list, "lab/acme_lab/.specs/features/spec-12-collide");
        let spec_id = list[0]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "spec-12-collide")
            .unwrap()["id"]
            .clone();
        let detail = invoke(
            &webview,
            "get_spec",
            json!({ "specId": spec_id, "instanceId": id }),
        )
        .unwrap();
        assert_eq!(
            detail["missingFiles"],
            json!(["design.md", "tasks.md", "summary.md", "validation.md"])
        );

        // A local folder: the action is available (NEW-02, TD-22).
        let lock = invoke(&webview, "create_lock", json!({ "instanceId": id })).unwrap();
        assert_eq!(lock, Value::Null);
        let created = invoke(
            &webview,
            "create_spec_file",
            json!({ "instanceId": id, "name": "validation.md" }),
        )
        .unwrap();
        assert!(
            created["text"]
                .as_str()
                .unwrap()
                .starts_with("# SPEC-12 — Mesmo ID em outra spec\n"),
            "{created}"
        );
        assert_eq!(created["locked"], Value::Null);
        let file = tmp
            .path()
            .join("ws/lab/acme_lab/.specs/features/spec-12-collide/validation.md");
        let written = std::fs::read(&file).unwrap();
        // The list, the index and the lint see the new file within 2 s, with no reload cycle
        // (NEW-04).
        let took = wait_for(
            "validation.md in the tabs and the lint",
            Duration::from_secs(2),
            || {
                let d = invoke(
                    &webview,
                    "get_spec",
                    json!({ "specId": spec_id, "instanceId": id }),
                )
                .unwrap();
                let listed = d["tabs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|t| t == "validation.md")
                    && d["missingFiles"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|t| t != "validation.md");
                let lint = invoke(&webview, "lint_spec", json!({ "instanceId": id })).unwrap();
                listed
                    && lint["problems"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|p| p["rule"] == "criterion-without-evidence")
            },
        );
        eprintln!(
            "created file listed and linted after {} ms",
            took.as_millis()
        );
        wait_scan(&app);

        // Again: the file exists now and is never replaced.
        let again = invoke(
            &webview,
            "create_spec_file",
            json!({ "instanceId": id, "name": "validation.md" }),
        )
        .unwrap_err();
        assert_eq!(again["code"], "write_conflict");
        assert_eq!(std::fs::read(&file).unwrap(), written);
        for name in ["gates.jsonl", "notes.md", "../x.md"] {
            let refused = invoke(
                &webview,
                "create_spec_file",
                json!({ "instanceId": id, "name": name }),
            )
            .unwrap_err();
            assert_eq!(refused["code"], "write_refused", "{name}");
        }
        assert!(
            !tmp.path()
                .join("ws/lab/acme_lab/.specs/features/x.md")
                .exists()
        );
    }

    /// C4a over IPC: links out of the worktree and broken links are listed apart and never
    /// read; a link pointed out after the listing is refused at the read (SCP-01 to SCP-04).
    #[cfg(unix)]
    #[test]
    fn links_out_of_the_worktree_are_excluded_and_never_read() {
        use std::os::unix::fs::symlink;
        let config = "scan_paths = [\"ws/lab\"]\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("scope", config);
        let dir = tmp
            .path()
            .join("ws/lab/acme_lab/.specs/features/spec-12-collide");
        let away = tmp.path().join("away");
        std::fs::create_dir_all(&away).unwrap();
        std::fs::write(away.join("design.md"), "# fora\n").unwrap();
        std::fs::write(away.join("shot.png"), [0x89, b'P', b'N', b'G']).unwrap();
        symlink(away.join("design.md"), dir.join("design.md")).unwrap();
        symlink(away.join("shot.png"), dir.join("shot.png")).unwrap();
        symlink(dir.join("gone.md"), dir.join("tasks.md")).unwrap();
        symlink(dir.join("spec.md"), dir.join("notes.md")).unwrap();
        scan_and_wait(&app, &webview);

        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let id = instance_at(&list, "lab/acme_lab/.specs/features/spec-12-collide");
        let spec_id = spec_of(&list, "spec-12-collide").unwrap()["id"].clone();
        let detail = invoke(
            &webview,
            "get_spec",
            json!({ "specId": spec_id, "instanceId": id }),
        )
        .unwrap();
        assert_eq!(
            detail["excluded"],
            json!([
                { "name": "design.md", "reason": "outside" },
                { "name": "shot.png", "reason": "outside" },
                { "name": "tasks.md", "reason": "broken" },
            ])
        );
        let names: Vec<&str> = detail["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["notes.md", "spec.md"]);
        assert_eq!(
            detail["missingFiles"],
            json!(["summary.md", "validation.md"])
        );
        for (name, code) in [
            ("design.md", "outside_worktree"),
            ("shot.png", "outside_worktree"),
            ("tasks.md", "broken_link"),
        ] {
            let e = invoke(
                &webview,
                "read_file",
                json!({ "instanceId": id, "name": name }),
            )
            .unwrap_err();
            assert_eq!(e["code"], code, "{name}");
        }
        // SCP-01: the internal link reads as today.
        let notes = invoke(
            &webview,
            "read_file",
            json!({ "instanceId": id, "name": "notes.md" }),
        )
        .unwrap();
        assert!(notes["text"].as_str().unwrap().starts_with("# SPEC-12"));

        // SCP-04: pointed out of the worktree after the listing, the read is refused.
        std::fs::remove_file(dir.join("notes.md")).unwrap();
        symlink(away.join("design.md"), dir.join("notes.md")).unwrap();
        let e = invoke(
            &webview,
            "read_file",
            json!({ "instanceId": id, "name": "notes.md" }),
        )
        .unwrap_err();
        assert_eq!(e["code"], "outside_worktree");
        assert_eq!(
            std::fs::read_to_string(away.join("design.md")).unwrap(),
            "# fora\n"
        );
    }

    /// C4b over IPC (SCU-01 to SCU-05), on fictitious data: an internal link, an external
    /// Markdown file, an external image and a broken link. The backend refuses every read and
    /// write the user did not choose for the destination the link leads to now, whatever the UI
    /// sends.
    #[cfg(unix)]
    #[test]
    fn external_links_open_only_by_a_choice_for_their_destination() {
        use std::os::unix::fs::symlink;
        let config = "scan_paths = [\"ws/lab\"]\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, tmp) = app_on_fixtures_with("external", config);
        let dir = tmp
            .path()
            .join("ws/lab/acme_lab/.specs/features/spec-12-collide");
        let away = tmp.path().join("away");
        std::fs::create_dir_all(&away).unwrap();
        std::fs::write(away.join("design.md"), "# fora\n").unwrap();
        std::fs::write(away.join("other.md"), "# outro\n").unwrap();
        std::fs::write(away.join("shot.png"), [0x89, b'P', b'N', b'G']).unwrap();
        symlink(away.join("design.md"), dir.join("design.md")).unwrap();
        symlink(away.join("shot.png"), dir.join("shot.png")).unwrap();
        symlink(away.join("lost.png"), dir.join("lost.png")).unwrap();
        symlink(dir.join("gone.md"), dir.join("tasks.md")).unwrap();
        symlink(dir.join("spec.md"), dir.join("notes.md")).unwrap();
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let id = instance_at(&list, "lab/acme_lab/.specs/features/spec-12-collide");
        let link = |name: &str| {
            invoke(
                &webview,
                "external_link",
                json!({ "instanceId": id, "name": name }),
            )
        };
        let read = |name: &str| {
            invoke(
                &webview,
                "read_file",
                json!({ "instanceId": id, "name": name }),
            )
        };
        let open = |name: &str| {
            invoke(
                &webview,
                "open_for_edit",
                json!({ "instanceId": id, "name": name }),
            )
        };
        let allow = |name: &str, access: &str, token: &Value| {
            invoke(
                &webview,
                "allow_external",
                json!({ "instanceId": id, "name": name, "access": access, "token": token }),
            )
        };
        let format = open("notes.md").unwrap()["format"].clone();
        let save = |text: &str, base: &str| {
            invoke(
                &webview,
                "save_file",
                json!({ "input": {
                "instanceId": id, "name": "design.md", "text": text, "format": format,
                "base": base, "confirmMixed": false } }),
            )
        };
        let base_of = |bytes: &[u8]| quire_core::fingerprint::Fingerprint::of_bytes(bytes).token();

        // SCU-01: origin and destination are shown before anything of the destination is read.
        let design = link("design.md").unwrap();
        assert_eq!(design["state"], "external");
        assert_eq!(
            design["origin"],
            ".specs/features/spec-12-collide/design.md"
        );
        assert_eq!(
            design["destination"],
            away.join("design.md")
                .canonicalize()
                .unwrap()
                .display()
                .to_string()
        );
        assert_eq!(
            design["written"],
            away.join("design.md").display().to_string()
        );
        assert_eq!(design["access"], Value::Null);
        assert_eq!(design["changed"], false);
        assert_eq!(design["editable"], true);
        let token = design["token"].clone();
        assert!(token.is_string());
        assert_eq!(link("shot.png").unwrap()["editable"], false);
        // An internal link is a file of the spec, not an external link.
        assert_eq!(link("notes.md").unwrap_err()["code"], "not_found");
        assert_eq!(
            read("notes.md").unwrap()["text"].as_str().unwrap().get(..9),
            Some("# SPEC-12")
        );

        // SCU-04: a broken link has its own state and no destination; its target is untouched,
        // and no choice applies to it.
        let broken = link("tasks.md").unwrap();
        assert_eq!(broken["state"], "broken");
        assert_eq!(broken["destination"], Value::Null);
        assert_eq!(broken["token"], Value::Null);
        assert_eq!(broken["written"], dir.join("gone.md").display().to_string());
        assert_eq!(read("tasks.md").unwrap_err()["code"], "broken_link");
        assert_eq!(
            allow("tasks.md", "read", &json!("0")).unwrap_err()["code"],
            "broken_link"
        );
        assert!(!dir.join("gone.md").exists());

        // SCU-05: a UI that skips the choice is refused by the backend, for reading and writing.
        assert_eq!(read("design.md").unwrap_err()["code"], "outside_worktree");
        assert_eq!(open("design.md").unwrap_err()["code"], "outside_worktree");
        let r = save("mine", &base_of(b"# fora\n"));
        assert_eq!(r.unwrap_err()["code"], "write_outside_worktree");
        // A choice for another destination than the one shown is refused.
        assert_eq!(
            allow("design.md", "read", &json!("0000000000000000")).unwrap_err()["code"],
            "external_changed"
        );

        // SCU-01: reading is a choice for this file only.
        let granted = allow("design.md", "read", &token).unwrap();
        assert_eq!(granted["access"], "read");
        assert_eq!(read("design.md").unwrap()["text"], "# fora\n");
        assert_eq!(read("shot.png").unwrap_err()["code"], "outside_worktree");
        // SCU-02: reading does not allow editing.
        let locked = open("design.md").unwrap();
        assert_eq!(locked["locked"]["code"], "edit_external");
        let r = save("mine", &base_of(b"# fora\n"));
        assert_eq!(r.unwrap_err()["code"], "write_outside_worktree");
        assert_eq!(
            std::fs::read_to_string(away.join("design.md")).unwrap(),
            "# fora\n"
        );
        // Only Markdown can be allowed for editing.
        let shot_token = link("shot.png").unwrap()["token"].clone();
        assert_eq!(
            allow("shot.png", "edit", &shot_token).unwrap_err()["code"],
            "write_refused"
        );

        // SCU-02: editing allowed for the current destination writes it and keeps the link.
        assert_eq!(
            allow("design.md", "edit", &token).unwrap()["access"],
            "edit"
        );
        let editable = open("design.md").unwrap();
        assert_eq!(editable["locked"], Value::Null);
        assert_eq!(editable["text"], "# fora\n");
        let saved = save("# editado\n", editable["fingerprint"].as_str().unwrap()).unwrap();
        assert_eq!(
            std::fs::read_to_string(away.join("design.md")).unwrap(),
            "# editado\n"
        );
        assert!(
            std::fs::symlink_metadata(dir.join("design.md"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        // The save replaced the file at the same destination: the choice follows it.
        let after = link("design.md").unwrap();
        assert_eq!(after["access"], "edit");
        save("# de novo\n", saved["fingerprint"].as_str().unwrap()).unwrap();

        // SCU-02: repointed, the choice is void for reading and writing; the new destination is
        // untouched and shown as changed.
        std::fs::remove_file(dir.join("design.md")).unwrap();
        symlink(away.join("other.md"), dir.join("design.md")).unwrap();
        let moved = link("design.md").unwrap();
        assert_eq!(moved["access"], Value::Null);
        assert_eq!(moved["changed"], true);
        assert_ne!(moved["token"], after["token"]);
        assert_eq!(read("design.md").unwrap_err()["code"], "external_changed");
        let r = save("mine", &base_of(b"# outro\n"));
        assert_eq!(r.unwrap_err()["code"], "write_external_changed");
        assert_eq!(
            std::fs::read_to_string(away.join("other.md")).unwrap(),
            "# outro\n"
        );
        // Closing the access clears the notice; a new choice is needed.
        let closed = invoke(
            &webview,
            "revoke_external",
            json!({ "instanceId": id, "name": "design.md" }),
        )
        .unwrap();
        assert_eq!(closed["changed"], false);
        assert_eq!(read("design.md").unwrap_err()["code"], "outside_worktree");

        // SCU-03: in the export an external or broken image is omitted with the reason, even
        // after reading it was allowed in the app.
        allow("shot.png", "read", &shot_token).unwrap();
        let image = |name: &str| {
            invoke(
                &webview,
                "export_image",
                json!({ "instanceId": id, "name": name }),
            )
            .unwrap()
        };
        assert_eq!(
            image("shot.png"),
            json!({ "kind": "omitted", "reason": "outside" })
        );
        assert_eq!(
            image("lost.png"),
            json!({ "kind": "omitted", "reason": "broken" })
        );
        assert_eq!(image("absent.png"), json!({ "kind": "unavailable" }));
        assert!(!away.join("lost.png").exists());
    }

    #[test]
    fn search_groups_by_spec_and_shows_identical_copies_once() {
        // SRC-04..06 over IPC, on fixtures generated for this test.
        let (app, webview, _tmp) = app_on_fixtures("search");
        scan_and_wait(&app, &webview);
        let found = invoke(&webview, "search", json!({ "input": { "text": "Tokens de serviço para integrações", "projectId": null, "file": "spec.md", "specId": null } })).unwrap();
        let groups = found["groups"].as_array().unwrap();
        let g142: Vec<&Value> = groups
            .iter()
            .filter(|g| g["folder"] == "acme-142-service-tokens")
            .collect();
        assert_eq!(g142.len(), 1, "{found}");
        // Three identical copies hold the title section: listed once.
        let title_hits: Vec<&Value> = g142[0]["hits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|h| h["line"] == 1)
            .collect();
        assert_eq!(title_hits.len(), 1, "{found}");
        assert_eq!(
            found["terms"],
            json!(["Tokens", "de", "serviço", "para", "integrações"])
        );

        // A text only in the divergent copy (acme-170 worktree) points to that copy.
        let only_there = invoke(&webview, "search", json!({ "input": { "text": "2b3c4d5", "projectId": null, "file": null, "specId": null } })).unwrap();
        let hit = &only_there["groups"][0]["hits"][0];
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let s170 = list[1]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-170-rate-limit")
            .unwrap()
            .clone();
        let holder = s170["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == hit["instanceId"])
            .unwrap();
        assert!(
            holder["path"]
                .as_str()
                .unwrap()
                .replace('\\', "/")
                .contains("external/acme-170"),
            "{only_there}"
        );
        assert!(
            hit["snippet"]
                .as_str()
                .unwrap()
                .contains("\u{2}2b3c4d5\u{3}"),
            "{only_there}"
        );

        // Scope to one spec and FTS syntax typed as text.
        let scoped = invoke(&webview, "search", json!({ "input": { "text": "tarefa", "projectId": null, "file": null, "specId": s170["id"] } })).unwrap();
        assert!(
            scoped["groups"]
                .as_array()
                .unwrap()
                .iter()
                .all(|g| g["specId"] == s170["id"])
        );
        for text in ["\"", "AND", "NEAR(", "a:b", ""] {
            assert!(invoke(&webview, "search", json!({ "input": { "text": text, "projectId": null, "file": null, "specId": null } })).is_ok(), "{text}");
        }
    }

    #[test]
    fn def_04_a_section_missing_from_the_default_copy_opens_the_default_of_its_holders() {
        // ACME-170: T2 is done only in the external worktree, the newest copy; the main copy and
        // the worktree under `projects/` still have the old text.
        let (app, webview, tmp) = app_on_fixtures("search-holders");
        let opened = || {
            scan_and_wait(&app, &webview);
            let list = invoke(&webview, "list_projects", json!({})).unwrap();
            let spec = list[1]["specs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["folder"] == "acme-170-rate-limit")
                .unwrap()
                .clone();
            let default = &spec["instances"][spec["defaultIndex"].as_u64().unwrap() as usize];
            let found = invoke(&webview, "search", json!({ "input": { "text": "Retry-After", "projectId": null, "file": "tasks.md", "specId": spec["id"] } })).unwrap();
            let mut branches: Vec<String> = found["groups"][0]["hits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| h["instanceId"] != default["id"])
                .map(|h| h["branch"].as_str().unwrap().to_owned())
                .collect();
            branches.dedup();
            branches
        };
        assert_eq!(opened(), ["main"]);

        // Another `spec.md` in the worktree under `projects/`: that copy now differs from the main
        // one and is newer, and both still have the same `tasks.md`.
        let edited = tmp
            .path()
            .join("ws/projects/.worktrees/acme-142/acme_gateway")
            .join(".specs/features/acme-170-rate-limit/spec.md");
        let text = std::fs::read_to_string(&edited).unwrap() + "\nNota do agente.\n";
        std::fs::write(&edited, text).unwrap();
        let between = std::time::UNIX_EPOCH + Duration::from_secs(1_768_132_800); // 2026-01-11
        std::fs::File::options()
            .write(true)
            .open(&edited)
            .unwrap()
            .set_modified(between)
            .unwrap();
        assert_eq!(opened(), ["feat/acme-142-service-tokens"]);
    }

    /// The default instance of bill-40-refunds (the text format cases of T26).
    fn bill_40(webview: &WebviewWindow<MockRuntime>) -> (Value, PathBuf) {
        let list = invoke(webview, "list_projects", json!({})).unwrap();
        let spec = list[0]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "bill-40-refunds")
            .unwrap()
            .clone();
        let inst = &spec["instances"][spec["defaultIndex"].as_u64().unwrap() as usize];
        (
            inst["id"].clone(),
            PathBuf::from(inst["path"].as_str().unwrap()),
        )
    }

    /// Opens `name`, appends a line through the editor's text and saves; returns the bytes
    /// before and after.
    fn append_and_save(
        webview: &WebviewWindow<MockRuntime>,
        instance_id: &Value,
        dir: &Path,
        name: &str,
        confirm_mixed: bool,
    ) -> (Vec<u8>, Result<Value, Value>) {
        let before = std::fs::read(dir.join(name)).unwrap();
        let file = invoke(
            webview,
            "open_for_edit",
            json!({ "instanceId": instance_id, "name": name }),
        )
        .unwrap();
        let text = file["text"].as_str().unwrap();
        let edited = if text.ends_with('\n') {
            format!("{text}Linha nova.\n")
        } else {
            format!("{text}\nLinha nova.")
        };
        let r = invoke(
            webview,
            "save_file",
            json!({ "input": {
            "instanceId": instance_id, "name": name, "text": edited, "format": file["format"],
            "base": file["fingerprint"], "confirmMixed": confirm_mixed } }),
        );
        (before, r)
    }

    #[test]
    fn text_formats_survive_a_save_byte_for_byte() {
        // T26 fixtures, through the IPC: BOM + CRLF, no final newline, mixed line endings.
        let (app, webview, _tmp) = app_on_fixtures("formats");
        scan_and_wait(&app, &webview);
        let (id, dir) = bill_40(&webview);

        let (before, r) = append_and_save(&webview, &id, &dir, "formato-crlf-bom.md", false);
        r.unwrap();
        let mut expected = before.clone();
        expected.extend_from_slice(b"Linha nova.\r\n");
        assert_eq!(
            std::fs::read(dir.join("formato-crlf-bom.md")).unwrap(),
            expected
        );

        let (before, r) = append_and_save(&webview, &id, &dir, "formato-sem-newline.md", false);
        r.unwrap();
        let mut expected = before.clone();
        expected.extend_from_slice(b"\nLinha nova.");
        assert_eq!(
            std::fs::read(dir.join("formato-sem-newline.md")).unwrap(),
            expected
        );

        // Mixed: refused until confirmed, then normalized to the most used (CRLF here).
        let (before, r) = append_and_save(&webview, &id, &dir, "formato-misto.md", false);
        assert_eq!(r.unwrap_err()["code"], "write_mixed_eol");
        assert_eq!(std::fs::read(dir.join("formato-misto.md")).unwrap(), before);
        let (_, r) = append_and_save(&webview, &id, &dir, "formato-misto.md", true);
        r.unwrap();
        let after =
            String::from_utf8(std::fs::read(dir.join("formato-misto.md")).unwrap()).unwrap();
        assert!(!after.replace("\r\n", "").contains('\n'), "{after:?}");
        assert!(after.ends_with("Linha nova.\r\n"));

        #[cfg(unix)]
        {
            // The link stays a link and its target gets the content (SAV-05).
            let link = dir.join("formato-link.md");
            let target = std::fs::canonicalize(&link).unwrap();
            let (_, r) = append_and_save(&webview, &id, &dir, "formato-link.md", false);
            r.unwrap();
            assert!(
                std::fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert!(
                std::fs::read_to_string(&target)
                    .unwrap()
                    .ends_with("Linha nova.\n")
            );
            // Read-only: refused, untouched, and the copy works (SAV-04).
            let ro = dir.join("formato-somente-leitura.md");
            let before = std::fs::read(&ro).unwrap();
            let f = invoke(
                &webview,
                "open_for_edit",
                json!({ "instanceId": id, "name": "formato-somente-leitura.md" }),
            )
            .unwrap();
            assert_eq!(f["readOnly"], true);
            let (_, r) = append_and_save(&webview, &id, &dir, "formato-somente-leitura.md", false);
            assert_eq!(r.unwrap_err()["code"], "write_read_only");
            assert_eq!(std::fs::read(&ro).unwrap(), before);
            let copy = invoke(
                &webview,
                "save_copy",
                json!({ "instanceId": id, "name": "formato-somente-leitura.md",
                "text": "cópia", "format": f["format"], "stamp": "20261116-150000" }),
            )
            .unwrap();
            assert!(dir.join(copy["name"].as_str().unwrap()).exists());
        }
        // No temporary file is left anywhere in the folder.
        assert!(
            std::fs::read_dir(&dir).unwrap().all(|e| !e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp"))
        );
    }

    #[test]
    fn checkbox_and_progress_without_the_watcher() {
        // Polling every 60 s: within this test, only the write itself can update the list.
        let cfg = "scan_paths = [\"ws/projects\"]\npoll_interval_ms = 60000\n\n[watch]\nmode = \"poll\"\n\n[projects.acme_gateway]\npreset = \"sdd\"\ntasks_checkbox = true\n\n[projects.acme_billing]\npreset = \"sdd\"\n";
        let (app, webview, _tmp) = app_on_fixtures_with("checkbox", cfg);
        scan_and_wait(&app, &webview);
        let (instance_id, dir) = acme_142(&webview);
        let before = std::fs::read(dir.join("tasks.md")).unwrap();
        let tasks = invoke(&webview, "get_tasks", json!({ "instanceId": instance_id })).unwrap();
        assert_eq!(tasks["checkbox"], true);
        assert_eq!(
            (tasks["done"].as_u64(), tasks["total"].as_u64()),
            (Some(7), Some(8))
        );
        let pending = tasks["phases"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["tasks"].as_array().unwrap().iter())
            .find(|t| t["done"] == false)
            .unwrap()
            .clone();

        // A stale base is refused and nothing changes (CHK-03).
        let r = invoke(
            &webview,
            "toggle_task",
            json!({ "instanceId": instance_id, "taskId": pending["id"],
            "line": pending["line"], "done": false, "base": "1-00000000000000000000000000000000" }),
        );
        assert_eq!(r.unwrap_err()["code"], "write_conflict");
        // The line moved: refused.
        let r = invoke(
            &webview,
            "toggle_task",
            json!({ "instanceId": instance_id, "taskId": pending["id"],
            "line": pending["line"].as_u64().unwrap() + 1, "done": false, "base": tasks["fingerprint"] }),
        );
        assert_eq!(r.unwrap_err()["code"], "toggle_moved");
        assert_eq!(std::fs::read(dir.join("tasks.md")).unwrap(), before);

        let t0 = Instant::now();
        let view = invoke(
            &webview,
            "toggle_task",
            json!({ "instanceId": instance_id, "taskId": pending["id"],
            "line": pending["line"], "done": false, "base": tasks["fingerprint"] }),
        )
        .unwrap();
        assert_eq!(
            (view["done"].as_u64(), view["total"].as_u64()),
            (Some(8), Some(8))
        );
        let after = std::fs::read(dir.join("tasks.md")).unwrap();
        assert_eq!(before.len(), after.len());
        assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1);
        // And git sees exactly one changed line in tasks.md (CHK-02).
        let numstat = Command::new("git")
            .args(["diff", "--numstat", "--", "tasks.md"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&numstat.stdout)
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>(),
            ["1", "1"]
        );
        // The list follows from the write's own reconciliation (PRG-01, CHK-05).
        let toggled = Instant::now();
        wait_scan(&app);
        let scanned = Instant::now();
        let (instance_after, _) = acme_142(&webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = list[1]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-142-service-tokens")
            .unwrap();
        let inst = spec["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == instance_after)
            .unwrap();
        assert_eq!(inst["progress"], json!([8, 8]));
        let steps = [
            ("toggle_task and git diff", toggled),
            ("wait_scan", scanned),
            ("list_projects", Instant::now()),
        ];
        assert_within("checkbox (CHK-05)", t0, &steps, Duration::from_secs(1));

        // PRG-01 through the editor: saving tasks.md with the task unchecked again updates
        // the list as fast, still without the watcher (60 s polling).
        let file = invoke(
            &webview,
            "open_for_edit",
            json!({ "instanceId": instance_after, "name": "tasks.md" }),
        )
        .unwrap();
        let text = file["text"].as_str().unwrap().to_owned();
        let line = pending["line"].as_u64().unwrap() as usize;
        let unchecked: String = text
            .split('\n')
            .enumerate()
            .map(|(i, l)| {
                if i + 1 == line {
                    l.replacen("[x]", "[ ]", 1)
                } else {
                    l.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let t1 = Instant::now();
        invoke(&webview, "save_file", json!({ "input": {
            "instanceId": instance_after, "name": "tasks.md", "text": unchecked, "format": file["format"],
            "base": file["fingerprint"], "confirmMixed": false } })).unwrap();
        let saved = Instant::now();
        wait_scan(&app);
        let scanned = Instant::now();
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = list[1]["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-142-service-tokens")
            .unwrap();
        let inst = spec["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == instance_after)
            .unwrap();
        assert_eq!(inst["progress"], json!([7, 8]));
        let steps = [
            ("save_file", saved),
            ("wait_scan", scanned),
            ("list_projects", Instant::now()),
        ];
        assert_within("save (PRG-01)", t1, &steps, Duration::from_secs(1));
        assert_eq!(std::fs::read(dir.join("tasks.md")).unwrap(), before);
    }

    #[test]
    fn relative_env_paths_are_refused_and_nothing_is_written() {
        // DEB-05, TD-21. Names unique to this test, relative to the working directory.
        let rel_dir = format!("quire-t4-{}", std::process::id());
        let rel_config = PathBuf::from(&rel_dir).join("quire.toml");
        let tmp = tempfile::tempdir().unwrap();
        let index = tmp.path().join("index.sqlite");

        let state = state::AppState::from_env(
            Some(rel_config.clone().into_os_string()),
            Some(index.clone().into_os_string()),
        )
        .unwrap();
        let (_app, webview) = app_with_state(state);
        let view = invoke(&webview, "get_config", json!({})).unwrap();
        assert_eq!(view["error"]["code"], "config_env_relative", "{view}");
        assert_eq!(view["editable"], false);
        assert_eq!(view["path"], Value::Null);
        let saved = invoke(
            &webview,
            "set_config",
            json!({ "settings": { "scanPaths": ["x"], "pollIntervalMs": 3000, "theme": null, "language": null, "projects": [] } }),
        );
        assert_eq!(saved.unwrap_err()["code"], "config_env_relative");
        assert!(
            !Path::new(&rel_dir).exists(),
            "nothing may be created relative to the cwd"
        );

        // Index: relative, or inside a watched .specs folder, stops the start. The config is
        // a file of the test, so the user's own config is never read.
        let cfg = tmp.path().join("quire.toml");
        std::fs::write(&cfg, "scan_paths = []\n").unwrap();
        let rel_index = PathBuf::from(&rel_dir).join("index.sqlite");
        let err = state::AppState::from_env(
            Some(cfg.clone().into_os_string()),
            Some(rel_index.into_os_string()),
        )
        .err()
        .unwrap();
        assert_eq!(err.error.code(), "index_env_relative");
        assert!(err.error.to_string().contains("absolute"), "{err:?}");
        let inside = tmp.path().join(".specs").join("index.sqlite");
        let err = state::AppState::from_env(
            Some(cfg.clone().into_os_string()),
            Some(inside.clone().into_os_string()),
        )
        .err()
        .unwrap();
        assert_eq!(err.error.code(), "index_env_in_specs");
        assert!(err.error.to_string().contains(".specs"), "{err:?}");
        assert!(!Path::new(&rel_dir).exists());
        assert!(!inside.exists() && !tmp.path().join(".specs").exists());

        // Absolute paths work as before.
        let state = state::AppState::from_env(
            Some(cfg.into_os_string()),
            Some(tmp.path().join("ok.sqlite").into_os_string()),
        )
        .unwrap();
        let (_app, webview) = app_with_state(state);
        let view = invoke(&webview, "get_config", json!({})).unwrap();
        assert_eq!(view["error"], Value::Null);
        assert_eq!(view["editable"], true);
    }

    #[test]
    fn a_config_that_cannot_be_read_is_never_overwritten() {
        // A config the app could not load opens with the defaults, so saving the preferences
        // would replace the user's file with them. It stays as it is: a preset in a cycle, and
        // a bad value in a key the save itself would rewrite (only the refusal guards that).
        for original in [
            "# my notes\nscan_paths = [\"~/work\"]\n\n[presets.mine]\nextends = \"mine\"\n",
            "# my notes\nscan_paths = [\"~/work\"]\npoll_interval_ms = \"fast\"\n",
        ] {
            a_config_that_cannot_be_read_stays(original);
        }
    }

    fn a_config_that_cannot_be_read_stays(original: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("quire.toml");
        std::fs::write(&cfg, original).unwrap();
        let state = state::AppState::from_env(
            Some(cfg.clone().into_os_string()),
            Some(tmp.path().join("index.sqlite").into_os_string()),
        )
        .unwrap();
        let (_app, webview) = app_with_state(state);
        let view = invoke(&webview, "get_config", json!({})).unwrap();
        let code = view["error"]["code"].clone();
        assert!(code.is_string(), "{view}");
        assert_eq!(view["editable"], false);
        assert_eq!(
            view["scanPaths"],
            json!([]),
            "the defaults are what the UI holds"
        );

        for settings in [
            json!({ "scanPaths": [], "pollIntervalMs": 3000, "theme": null, "language": null, "projects": [] }),
            json!({ "scanPaths": ["~/work"], "pollIntervalMs": 3000, "theme": "dark", "language": "en", "projects": [], "rememberSeen": false, "onOpen": "last-spec", "recents": 3 }),
        ] {
            let saved = invoke(&webview, "set_config", json!({ "settings": settings }));
            assert_eq!(saved.unwrap_err()["code"], code);
        }
        assert_eq!(std::fs::read_to_string(&cfg).unwrap(), original);
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(
            !names
                .iter()
                .any(|n| n.to_string_lossy().starts_with("quire.toml") && n != "quire.toml"),
            "no temporary or backup copy is left next to it: {names:?}"
        );
    }

    #[test]
    fn a_config_that_cannot_be_read_says_where_and_is_read_again_on_request() {
        // MSG-01: the cause, the file and the line; "Tentar de novo" reads the file again.
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("quire.toml");
        std::fs::write(&cfg, "scan_paths = [\n").unwrap();
        let state = state::AppState::from_env(
            Some(cfg.clone().into_os_string()),
            Some(tmp.path().join("index.sqlite").into_os_string()),
        )
        .unwrap();
        let (_app, webview) = app_with_state(state);
        let work = tmp.path().join("work");
        std::fs::create_dir(&work).unwrap();
        for (text, code, at) in [
            (
                "scan_paths = []\npoll_interval_ms = = 3\n",
                "config_parse",
                json!({ "line": 2, "column": 20 }),
            ),
            (
                "[presets.a]\nextends = \"b\"\n[presets.b]\nextends = \"a\"\n",
                "config_preset_cycle",
                json!({ "line": 2, "column": 11 }),
            ),
            (
                "scan_paths = []\n\ntheme = \"blue\"\n",
                "config_invalid",
                json!({ "line": 3, "column": 9 }),
            ),
        ] {
            std::fs::write(&cfg, text).unwrap();
            let view = invoke(&webview, "reload_config", json!({})).unwrap();
            assert_eq!(view["error"]["code"], code, "{view}");
            assert_eq!(view["errorAt"], at, "{view}");
            assert_eq!(view["path"], cfg.display().to_string());
            assert_eq!(view["editable"], false);
            assert_eq!(invoke(&webview, "get_config", json!({})).unwrap(), view);
            assert_eq!(std::fs::read_to_string(&cfg).unwrap(), text);
        }
        // Not a text file: a cause, and no line.
        std::fs::write(&cfg, [0xff, 0xfe]).unwrap();
        let view = invoke(&webview, "reload_config", json!({})).unwrap();
        assert_eq!(view["error"]["code"], "config_io", "{view}");
        assert!(view.get("errorAt").is_none(), "{view}");

        // Fixed: the error goes away and the preferences can be saved again.
        std::fs::write(
            &cfg,
            "# my notes\nscan_paths = [\"work\"]\ntheme = \"light\"\n",
        )
        .unwrap();
        let view = invoke(&webview, "reload_config", json!({})).unwrap();
        assert_eq!(view["error"], Value::Null, "{view}");
        assert!(view.get("errorAt").is_none(), "{view}");
        assert_eq!(view["scanPaths"], json!([work.display().to_string()]));
        assert_eq!(view["theme"], "light");
        assert_eq!(view["editable"], true);
        invoke(
            &webview,
            "set_config",
            json!({ "settings": { "scanPaths": [work], "pollIntervalMs": 3000, "theme": null, "language": null, "projects": [] } }),
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&cfg)
                .unwrap()
                .starts_with("# my notes\n")
        );
    }

    #[test]
    fn local_state_lives_next_to_the_index_and_is_forgotten_on_request() {
        // A3a: USR-01, USR-06, USR-07.
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("quire.toml");
        std::fs::write(&cfg, "scan_paths = []\n").unwrap();
        let index = tmp.path().join("cache").join("index.sqlite");
        let state = state::AppState::from_env(
            Some(cfg.clone().into_os_string()),
            Some(index.into_os_string()),
        )
        .unwrap();
        let (_app, webview) = app_with_state(state);
        let dir = tmp.path().join("cache").join("user-state");
        let info = invoke(&webview, "user_state_info", json!({})).unwrap();
        assert_eq!(info["dir"], dir.display().to_string());
        assert_eq!(info["rememberSeen"], true);
        assert_eq!(info["warning"], Value::Null);
        assert_eq!(info["budgetBytes"], 64 * 1024 * 1024);

        // ZOM-03: the zoom of the app sits next to the layout, in percent.
        let nav = json!({ "recents": [], "filters": { "sidebar.status": "done" }, "collapsed": ["/home/dev/acme/acme_billing/.git"], "palette": ["command:theme"], "layout": { "sidebarCollapsed": true, "rightCollapsed": false }, "zoom": 150 });
        invoke(
            &webview,
            "update_navigation",
            json!({ "patch": { "filters": nav["filters"], "collapsed": nav["collapsed"], "palette": nav["palette"], "layout": nav["layout"], "zoom": nav["zoom"] } }),
        )
        .unwrap();
        assert_eq!(invoke(&webview, "get_navigation", json!({})).unwrap(), nav);
        assert!(dir.join("navigation.json").exists());
        // A zoom the app does not offer is kept as 100%.
        invoke(
            &webview,
            "update_navigation",
            json!({ "patch": { "zoom": 250 } }),
        )
        .unwrap();
        let after = invoke(&webview, "get_navigation", json!({})).unwrap();
        assert_eq!(
            (&after["zoom"], &after["layout"]),
            (&json!(100), &nav["layout"])
        );
        let info = invoke(&webview, "forget_navigation", json!({})).unwrap();
        assert_eq!(info["files"][0]["name"], "navigation.json");
        let forgotten = invoke(&webview, "get_navigation", json!({})).unwrap();
        assert_eq!(
            (&forgotten["recents"], &forgotten["zoom"]),
            (&json!([]), &json!(100))
        );
        let info = invoke(&webview, "forget_seen", json!({})).unwrap();
        assert_eq!(info["marks"], 0);
        assert_eq!(
            invoke(&webview, "get_user_state_status", json!({})).unwrap()["warning"],
            Value::Null
        );

        // The switch is saved in config.toml only when off.
        let settings = json!({ "scanPaths": [], "pollIntervalMs": 3000, "theme": null, "language": null, "projects": [], "rememberSeen": false });
        let view = invoke(&webview, "set_config", json!({ "settings": settings })).unwrap();
        assert_eq!(view["rememberSeen"], false);
        assert!(
            std::fs::read_to_string(&cfg)
                .unwrap()
                .contains("remember_seen = false")
        );
        let info = invoke(&webview, "user_state_info", json!({})).unwrap();
        assert_eq!(info["rememberSeen"], false);
    }

    #[test]
    fn the_seen_mark_moves_over_ipc_per_copy_with_undo() {
        // A3b: SEEN-01, SEEN-03, SEEN-06, SEEN-07 at the command level.
        let (app, webview, _tmp) = app_on_fixtures("seen");
        scan_and_wait(&app, &webview);
        // The first scan pinned everything (USR-02); start from a store with nothing seen.
        invoke(&webview, "forget_seen", json!({})).unwrap();
        let (id, dir) = acme_142(&webview);
        let read = |name: &str| {
            invoke(
                &webview,
                "read_file",
                json!({ "instanceId": id, "name": name }),
            )
            .unwrap()
        };
        let mark = |fp: &Value, origin: &str| {
            invoke(
                &webview,
                "mark_seen",
                json!({ "instanceId": id, "name": "spec.md", "fingerprint": fp, "origin": origin }),
            )
            .unwrap()
        };
        let state_of = |name: &str| {
            let states = invoke(&webview, "seen_states", json!({ "instanceId": id })).unwrap();
            assert!(
                states
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|f| !f["name"].as_str().unwrap().ends_with(".jsonl")),
                "{states}"
            );
            states
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["name"] == name)
                .map(|f| f["state"]["kind"].clone())
                .unwrap()
        };

        let v1 = read("spec.md");
        let v1_text = v1["text"].as_str().unwrap().to_owned();
        assert_eq!(state_of("spec.md"), "unseen");
        let out = mark(&v1["fingerprint"], "direct");
        assert_eq!(out["shown"], json!({ "kind": "marked", "base": true }));
        assert_eq!(state_of("spec.md"), "seen");

        // The agent writes V2; what is on screen is still V1: nothing moves (SEEN-03).
        let v2_text = format!("{v1_text}\nLinha nova, sintética.\n");
        std::fs::write(dir.join("spec.md"), &v2_text).unwrap();
        // The watcher's reconciliation records the new size and mtime, which the change tracker
        // keys its hashes by (the queue already hashed V1 when it was marked).
        scan_and_wait(&app, &webview);
        assert_eq!(mark(&v1["fingerprint"], "direct")["shown"]["kind"], "stale");
        assert_eq!(state_of("spec.md"), "changed");

        // A3c: the copy is "alterada" and "Ver o que mudou" shows V1→V2, without consuming it.
        let diff = || {
            invoke(
                &webview,
                "seen_diff",
                json!({ "instanceId": id, "name": "spec.md" }),
            )
            .unwrap()
        };
        let changed = invoke(&webview, "changed_summary", json!({})).unwrap();
        let this = changed
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["instanceId"] == id)
            .unwrap();
        assert_eq!(this["files"][0]["name"], "spec.md", "{changed}");
        assert!(this["changedAt"].as_f64().unwrap() > 0.0);
        let before = diff();
        assert_eq!(before["kind"], "ready", "{before}");
        assert_eq!(before["before"], v1_text);
        assert_eq!(before["after"], v2_text);
        assert_eq!(before["fromPair"], false);
        assert_eq!(diff(), before, "reading the diff consumes nothing (CHG-02)");

        // Opened from the queue: the pair V1→V2 is kept, then the mark moves (SEEN-01).
        let v2 = read("spec.md");
        let out = mark(&v2["fingerprint"], "queue");
        assert_eq!(out["shown"]["kind"], "marked");
        assert_eq!(out["pair"]["base"], true);
        assert_eq!(out["pair"]["newer"], false);
        let pair = diff();
        assert_eq!(pair["kind"], "ready", "{pair}");
        assert_eq!(pair["before"], v1_text);
        assert_eq!(pair["after"], v2_text);
        assert_eq!(pair["fromPair"], true);
        assert_eq!(state_of("spec.md"), "seen");
        let changed = invoke(&webview, "changed_summary", json!({})).unwrap();
        assert!(
            changed
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["instanceId"] != id),
            "{changed}"
        );

        // A JSONL file is never marked (SEEN-06).
        let gates = invoke(
            &webview,
            "mark_seen",
            json!({ "instanceId": id, "name": "gates.jsonl", "fingerprint": "0-0", "origin": "direct" }),
        )
        .unwrap();
        assert_eq!(gates["shown"]["kind"], "notEligible");

        // "Marcar como não visto" and its undo (SEEN-07).
        let bulk = invoke(&webview, "mark_spec_unseen", json!({ "instanceId": id })).unwrap();
        assert_eq!(bulk["action"], "unseen");
        assert_eq!(bulk["changed"], 1);
        assert_eq!(state_of("spec.md"), "unseen");
        let undone = invoke(&webview, "undo_seen", json!({ "token": bulk["token"] })).unwrap();
        assert_eq!(undone, true);
        assert_eq!(state_of("spec.md"), "seen");

        // "Marcar tudo como visto" covers this copy only: the other copy stays unseen.
        let detail = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = spec_of(&detail, "acme-142-service-tokens").unwrap();
        let this_root = spec["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()["repoRoot"]
            .clone();
        let other = spec["instances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["repoRoot"] != this_root)
            .unwrap()["id"]
            .clone();
        let bulk = invoke(&webview, "mark_project_seen", json!({ "instanceId": id })).unwrap();
        assert_eq!(bulk["action"], "allSeen");
        assert!(bulk["changed"].as_u64().unwrap() > 0, "{bulk}");
        assert_eq!(state_of("design.md"), "seen");
        let others = invoke(&webview, "seen_states", json!({ "instanceId": other })).unwrap();
        assert!(
            others
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["state"]["kind"] == "unseen"),
            "{others}"
        );
        invoke(&webview, "undo_seen", json!({ "token": bulk["token"] })).unwrap();
        assert_eq!(state_of("design.md"), "unseen");
        assert_eq!(state_of("spec.md"), "seen");

        // "Esquecer o que vi" drops the pair too: the file is unseen, nothing to compare.
        invoke(&webview, "forget_seen", json!({})).unwrap();
        let none = diff();
        assert_eq!(none["kind"], "unavailable", "{none}");
        assert_eq!(none["reason"], "unseen");
        assert_eq!(state_of("spec.md"), "unseen");
        let changed = invoke(&webview, "changed_summary", json!({})).unwrap();
        assert_eq!(changed, json!([]));
    }

    #[test]
    fn usr_02_the_first_scan_pins_every_file_as_seen_without_text() {
        let (app, webview, _tmp) = app_on_fixtures("first-scan");
        scan_and_wait(&app, &webview);
        let (id, dir) = acme_142(&webview);
        let states = || {
            let states = invoke(&webview, "seen_states", json!({ "instanceId": id })).unwrap();
            states
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    (
                        f["name"].as_str().unwrap().to_owned(),
                        f["state"]["kind"].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let state_of = |name: &str| {
            states()
                .into_iter()
                .find(|(n, _)| n == name)
                .map(|(_, s)| s)
                .unwrap()
        };

        // Every Markdown file counts as seen, by fingerprint only: no text was copied.
        let first = states();
        assert!(first.len() > 1, "{first:?}");
        assert!(first.iter().all(|(_, s)| s == "seen"), "{first:?}");
        let info = invoke(&webview, "user_state_info", json!({})).unwrap();
        let marks = info["marks"].as_u64().unwrap();
        assert!(marks >= first.len() as u64, "{info}");
        assert_eq!(
            (info["bases"].clone(), info["baseBytes"].clone()),
            (json!(0), json!(0))
        );
        // A change after it has no text to compare: the version pinned was never shown.
        let spec = dir.join("spec.md");
        let text = std::fs::read_to_string(&spec).unwrap();
        std::fs::write(&spec, format!("{text}\nLinha nova, sintética.\n")).unwrap();
        scan_and_wait(&app, &webview);
        assert_eq!(state_of("spec.md"), "changed");
        let diff = invoke(
            &webview,
            "seen_diff",
            json!({ "instanceId": id, "name": "spec.md" }),
        )
        .unwrap();
        assert_eq!(
            (diff["kind"].clone(), diff["reason"].clone()),
            (json!("unavailable"), json!("unshown")),
            "{diff}"
        );

        // A file that appears after the first scan is new, and a later scan does not mark it,
        // nor marks again a file marked as not seen.
        std::fs::write(dir.join("notes.md"), "# Notas sintéticas\n").unwrap();
        invoke(&webview, "mark_spec_unseen", json!({ "instanceId": id })).unwrap();
        scan_and_wait(&app, &webview);
        scan_and_wait(&app, &webview);
        let later = states();
        assert!(later.iter().any(|(n, _)| n == "notes.md"), "{later:?}");
        assert!(later.iter().all(|(_, s)| s == "unseen"), "{later:?}");
        let info = invoke(&webview, "user_state_info", json!({})).unwrap();
        assert_eq!(
            info["marks"].as_u64().unwrap(),
            marks - first.len() as u64,
            "{info}"
        );

        // "Esquecer o que vi" does not make the next scan a first scan again.
        invoke(&webview, "forget_seen", json!({})).unwrap();
        scan_and_wait(&app, &webview);
        let info = invoke(&webview, "user_state_info", json!({})).unwrap();
        assert_eq!(info["marks"], 0, "{info}");
        assert!(states().iter().all(|(_, s)| s == "unseen"));
    }

    fn invoke(
        webview: &WebviewWindow<MockRuntime>,
        cmd: &str,
        args: Value,
    ) -> Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        tauri::test::get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|r| r.deserialize::<Value>().unwrap())
    }

    fn scan_and_wait(app: &tauri::App<MockRuntime>, webview: &WebviewWindow<MockRuntime>) {
        invoke(webview, "start_scan", json!({})).unwrap();
        let state = app.state::<state::AppState>();
        let t0 = Instant::now();
        while state.live.busy() {
            assert!(
                t0.elapsed() < Duration::from_secs(60),
                "scan did not finish"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for(what: &str, timeout: Duration, check: impl FnMut() -> bool) -> Duration {
        wait_for_or(what, timeout, check, String::new)
    }

    /// Like `wait_for`, with `context()` added to the message on timeout.
    fn wait_for_or(
        what: &str,
        timeout: Duration,
        mut check: impl FnMut() -> bool,
        context: impl Fn() -> String,
    ) -> Duration {
        let t0 = Instant::now();
        while !check() {
            assert!(
                t0.elapsed() < timeout,
                "timed out waiting for {what}{}",
                context()
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        t0.elapsed()
    }

    fn spec_of(list: &Value, folder: &str) -> Option<Value> {
        list.as_array()?
            .iter()
            .flat_map(|p| p["specs"].as_array().cloned().unwrap_or_default())
            .find(|s| s["folder"] == folder)
    }

    /// WAT-03: a round that fails or panics puts its reason in the watcher status; the next
    /// request runs (the queue is not stuck) and clears it.
    #[test]
    fn a_failed_round_shows_its_reason_and_the_next_one_clears_it() {
        let (app, webview, _tmp) = app_on_fixtures("scan-error");
        scan_and_wait(&app, &webview);
        let state = app.state::<state::AppState>();
        let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
        assert_eq!(status["error"], Value::Null, "{status}");
        for (fault, code) in [
            (live::Fault::Error, "scan_failed"),
            (live::Fault::Busy, "index_busy"),
            (live::Fault::Panic, "scan_panicked"),
        ] {
            state.live.fail_next_round(fault);
            scan_and_wait(&app, &webview);
            let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
            assert_eq!(status["error"]["code"], code, "{status}");
            assert!(
                !status["error"]["message"].as_str().unwrap().is_empty(),
                "{status}"
            );
            assert!(status["repos"].as_u64().unwrap() > 0, "{status}");
            scan_and_wait(&app, &webview);
            let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
            assert_eq!(status["error"], Value::Null, "{status}");
        }
    }

    #[test]
    fn a_busy_index_is_scanned_again_without_a_change_or_a_click() {
        // T30, Iris's round: with a quiet workspace the busy message stayed for 45 s, because
        // only a file change or rescan ran the next round. Now the busy round schedules one.
        let (app, webview, _tmp) = app_on_fixtures("busy-retry");
        scan_and_wait(&app, &webview);
        let state = app.state::<state::AppState>();
        state.live.fail_next_round(live::Fault::Busy);
        scan_and_wait(&app, &webview);
        let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
        assert_eq!(status["error"]["code"], "index_busy", "{status}");
        assert_eq!(live::busy_streak(app.handle()), 1);
        wait_for("the automatic retry", Duration::from_secs(5), || {
            let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
            status["error"] == Value::Null
        });
        assert_eq!(
            live::busy_streak(app.handle()),
            0,
            "a round that got through resets it"
        );
    }

    #[test]
    fn a_watcher_that_cannot_read_the_index_says_why_and_starts_on_the_retry() {
        // Screenshot rigs saw "Watcher desligado" with no reason: a watcher that could not
        // read the repositories from the index gave up silently until the next scan.
        let (app, webview, _tmp) = app_on_fixtures("watcher-busy");
        let state = app.state::<state::AppState>();
        state.live.fail_next_watcher_read();
        scan_and_wait(&app, &webview);
        let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
        assert_eq!(status["repos"], 0, "{status}");
        assert_eq!(status["error"]["code"], "index_busy", "{status}");
        assert!(
            status["error"]["message"]
                .as_str()
                .unwrap()
                .contains("locked"),
            "{status}"
        );
        assert_eq!(live::busy_streak(app.handle()), 1);
        wait_for(
            "the watcher to start on the retry",
            Duration::from_secs(5),
            || {
                let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
                status["error"] == Value::Null && status["repos"].as_u64().unwrap() > 0
            },
        );
        assert_eq!(live::busy_streak(app.handle()), 0);
    }

    #[test]
    fn watcher_keeps_the_index_and_ui_in_line_with_the_disk() {
        use tauri::Listener;
        let (app, webview, tmp) = app_on_fixtures("watch");
        let changed = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = changed.clone();
        app.listen("spec://changed", move |e| {
            sink.lock().unwrap().push(e.payload().to_owned())
        });
        scan_and_wait(&app, &webview);
        // On timeout, show what the watcher received: event kinds and paths differ per OS.
        let raw = || {
            format!(
                "\nraw events:\n  {}",
                live::raw_events(app.handle()).join("\n  ")
            )
        };

        let status = invoke(&webview, "get_watch_status", json!({})).unwrap();
        assert!(status["repos"].as_u64().unwrap() >= 4, "{status}");
        assert_eq!(
            status["polled"], 0,
            "local fixtures use native events: {status}"
        );

        // WAT-01: an edit made outside the app reaches the index and the UI within 2 s.
        let gw = tmp.path().join("ws/projects/acme_gateway/.specs/features");
        let tasks = gw.join("acme-170-rate-limit/tasks.md");
        let text = std::fs::read_to_string(&tasks)
            .unwrap()
            .replace("- [ ] T3:", "- [x] T3:");
        std::fs::write(&tasks, text).unwrap();
        let took = wait_for_or(
            "the edit in the list",
            Duration::from_secs(2),
            || {
                let list = invoke(&webview, "list_projects", json!({})).unwrap();
                let spec = spec_of(&list, "acme-170-rate-limit").unwrap();
                spec["instances"].as_array().unwrap().iter().any(|i| {
                    // Windows paths use `\`.
                    i["progress"] == json!([2, 3])
                        && i["path"]
                            .as_str()
                            .unwrap()
                            .replace('\\', "/")
                            .contains("projects/acme_gateway")
                })
            },
            raw,
        );
        eprintln!("WAT-01: edit visible in the list after {took:?}");
        wait_for_or(
            "spec://changed",
            Duration::from_secs(2),
            || {
                changed
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|p| p.contains("acme-170-rate-limit"))
            },
            raw,
        );
        // WAT-04: the queue's part, from the watcher's report to `spec://changed`.
        let timings = live::timings(app.handle());
        assert!(!timings.is_empty(), "no queue timing recorded{}", raw());
        eprintln!("WAT-04: {}", timings.join("; "));

        // A spec folder created together with its file appears (the folder's content is rescanned).
        let new = gw.join("acme-300-new");
        std::fs::create_dir(&new).unwrap();
        std::fs::write(new.join("spec.md"), "# ACME-300 — Nova\n").unwrap();
        wait_for_or(
            "the new spec",
            Duration::from_secs(2),
            || {
                spec_of(
                    &invoke(&webview, "list_projects", json!({})).unwrap(),
                    "acme-300-new",
                )
                .is_some()
            },
            raw,
        );

        // Removing it removes it from the list.
        std::fs::remove_dir_all(&new).unwrap();
        wait_for_or(
            "the spec to go away",
            Duration::from_secs(2),
            || {
                spec_of(
                    &invoke(&webview, "list_projects", json!({})).unwrap(),
                    "acme-300-new",
                )
                .is_none()
            },
            raw,
        );
    }

    fn parse(app: &tauri::App<MockRuntime>, args: &[&str], cwd: &Path) -> cli::CliRequest {
        use tauri_plugin_cli::CliExt;
        let argv = std::iter::once("quire")
            .chain(args.iter().copied())
            .map(String::from)
            .collect();
        cli::interpret(&app.cli().matches_from(argv).unwrap(), cwd)
    }

    /// The lines of a help text in order, for comparisons that ignore the subcommand order.
    fn sorted_lines(text: &str) -> Vec<String> {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    }

    /// What the plugin prints for a command line (the setup in `run`): text and exit code,
    /// `None` when it would go on to open the window.
    fn app_answer(app: &tauri::App<MockRuntime>, args: &[&str]) -> Option<(String, i32)> {
        use tauri_plugin_cli::CliExt;
        let argv = std::iter::once("quire")
            .chain(args.iter().copied())
            .map(String::from)
            .collect();
        match app.cli().matches_from(argv) {
            Err(e) => Some((format!("quire: {e}"), 2)),
            Ok(m) => match cli::interpret(&m, Path::new(".")) {
                cli::CliRequest::Help(text) => Some((text, 0)),
                cli::CliRequest::Version => {
                    Some((format!("quire {}", app.package_info().version), 0))
                }
                _ => None,
            },
        }
    }

    #[test]
    fn the_windows_console_helper_answers_like_the_app() {
        // DEB-06, TD-20: same help, errors and codes as the app, from the same grammar.
        let (app, _webview, _tmp) = app_on_fixtures("cli-parity");
        let name = app.package_info().name.clone();
        for args in [
            vec!["--help"],
            vec!["-h"],
            vec!["open", "--help"],
            vec!["help", "open"],
            vec!["--bogus"],
            vec!["open"],
            vec!["open", "a", "b"],
            vec![],
            vec!["."],
            vec!["open", "ACME-142"],
            vec!["lint", "--help"],
            vec!["help", "lint"],
            vec!["lint", "--format", "xml"],
            vec!["lint", "--fail-on"],
            vec!["lint", "a", "b", "--format", "json", "--fail-on", "warning"],
            vec!["status", "--help"],
            vec!["help", "status"],
            vec!["status", "--format", "xml"],
            vec!["status", "--spec"],
            vec!["status", "a", "b", "--spec", "X", "--format", "json"],
            vec!["mcp", "--help"],
            vec!["help", "mcp"],
            vec!["mcp"],
            vec!["mcp", "a", "--format", "json"],
            vec!["mcp", "a", "b", "--preset", "sdd"],
        ] {
            let argv: Vec<std::ffi::OsString> = std::iter::once("quire")
                .chain(args.iter().copied())
                .map(Into::into)
                .collect();
            let helper = match quire_cli::decide(&argv) {
                quire_cli::Outcome::Print { text, code } => Some((text, code)),
                quire_cli::Outcome::Launch(rest) => {
                    assert_eq!(rest, argv[1..].to_vec());
                    None
                }
                // Runs in the helper; the app runs it before Tauri (see the next test).
                quire_cli::Outcome::Lint(_)
                | quire_cli::Outcome::Status(_)
                | quire_cli::Outcome::Mcp(_) => None,
            };
            // The mock app may carry another package name; the helper always says `quire`.
            let ours = app_answer(&app, &args)
                .map(|(t, c)| (t.replace(&format!("Usage: {name}"), "Usage: quire"), c));
            // tauri-plugin-cli keeps subcommands in a HashMap, so its help lists them in any
            // order; the app answers help through the helper's code, in a fixed order.
            assert_eq!(
                helper.map(|(t, c)| (sorted_lines(&t), c)),
                ours.map(|(t, c)| (sorted_lines(&t), c)),
                "{args:?}"
            );
        }
        // The version comes from the same tauri.conf.json.
        let conf: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest_dir().join("tauri.conf.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            quire_cli::decide(&["quire".into(), "--version".into()]),
            quire_cli::Outcome::Print {
                text: format!("quire {}", conf["version"].as_str().unwrap()),
                code: 0
            }
        );
    }

    #[test]
    fn the_window_less_commands_run_before_the_app_and_answer_like_the_helper() {
        // LNT-07, TD-30: the app's `main` answers `lint` before Tauri, so a running instance
        // never receives it; its output and code are the console helper's, byte for byte.
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let script = manifest_dir().join("../../../scripts/make-fixtures.sh");
        let bash = if cfg!(windows) && Path::new(r"C:\Program Files\Git\bin\bash.exe").exists() {
            std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe")
        } else {
            std::path::PathBuf::from("bash")
        };
        let built = std::process::Command::new(bash)
            .arg(&script)
            .arg(&ws)
            .output()
            .unwrap();
        assert!(built.status.success());
        let env = quire_cli::lint::Env {
            cwd: ws.join("lab").join("acme_lab"),
            config_var: Some(tmp.path().join("none.toml").into()),
            default_config: None,
        };
        for args in [
            vec!["lint"],
            vec!["lint", ".specs/features/spec-10-clean"],
            vec!["lint", "--format", "json", "--fail-on", "warning"],
            vec!["lint", "--format", "xml"],
            vec!["lint", "--help"],
            vec!["lint", "nope"],
            // CLJ-01, MCP-01: the other two commands take the same way. `mcp` only where it
            // stops before reading the standard input of the test.
            vec!["status"],
            vec!["status", "--format", "json", "--spec", "SPEC-10"],
            vec!["status", "--format", "xml"],
            vec!["status", "nope"],
            vec!["mcp"],
            vec!["mcp", "nope"],
        ] {
            let argv: Vec<std::ffi::OsString> = std::iter::once("quire")
                .chain(args.iter().copied())
                .map(Into::into)
                .collect();
            let (mut a_out, mut a_err) = (Vec::new(), Vec::new());
            let app = answer_before_tauri(&argv, &env, &mut a_out, &mut a_err);
            let (mut h_out, mut h_err) = (Vec::new(), Vec::new());
            let helper = quire_cli::run_with(
                &argv,
                Path::new("quire-cli"),
                &env,
                |_, _| panic!("{args:?} must not start the app"),
                &mut h_out,
                &mut h_err,
            );
            assert_eq!(app, Some(helper), "{args:?}");
            assert_eq!((a_out, a_err), (h_out, h_err), "{args:?}");
        }
        // Help and errors are answered there too; the calls that open the app go on to Tauri.
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let help = ["quire".into(), "--help".into()];
        assert_eq!(
            answer_before_tauri(&help, &env, &mut out, &mut err),
            Some(0)
        );
        assert!(String::from_utf8_lossy(&out).contains("Usage: quire"));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let bogus = ["quire".into(), "--bogus".into()];
        assert_eq!(
            answer_before_tauri(&bogus, &env, &mut out, &mut err),
            Some(2)
        );
        for args in [vec![], vec!["."], vec!["open", "ACME-142"], vec!["./lint"]] {
            let argv: Vec<std::ffi::OsString> = std::iter::once("quire")
                .chain(args.iter().copied())
                .map(Into::into)
                .collect();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            assert_eq!(
                answer_before_tauri(&argv, &env, &mut out, &mut err),
                None,
                "{args:?}"
            );
            assert!(out.is_empty() && err.is_empty());
        }
    }

    #[test]
    fn copies_compare_through_get_spec_and_read_file() {
        // HIS-07, T18: what the comparison reads for each copy (the files of `get_spec` with
        // that instance and their `read_file` text) is exactly what is in the folder on disk.
        let (app, webview, _tmp) = app_on_fixtures("compare-copies");
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = |folder: &str| {
            list.as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["specs"].as_array().unwrap())
                .find(|s| s["folder"] == folder)
                .unwrap()
                .clone()
        };
        let mut seen = std::collections::BTreeMap::new();
        for folder in ["acme-142-service-tokens", "acme-170-rate-limit"] {
            let s = spec(folder);
            let instances = s["instances"].as_array().unwrap();
            assert_eq!(instances.len(), 3, "{folder}");
            for inst in instances {
                let detail = invoke(
                    &webview,
                    "get_spec",
                    json!({ "specId": s["id"], "instanceId": inst["id"] }),
                )
                .unwrap();
                let dir = PathBuf::from(inst["path"].as_str().unwrap());
                let mut by_ipc = std::collections::BTreeMap::new();
                for f in detail["files"].as_array().unwrap() {
                    let name = f["name"].as_str().unwrap().to_owned();
                    let read = invoke(
                        &webview,
                        "read_file",
                        json!({ "instanceId": inst["id"], "name": name }),
                    )
                    .unwrap();
                    by_ipc.insert(name, read["text"].as_str().map(str::to_owned));
                }
                let by_disk: std::collections::BTreeMap<String, Option<String>> =
                    std::fs::read_dir(&dir)
                        .unwrap()
                        .flatten()
                        .filter(|e| e.path().is_file())
                        .map(|e| {
                            (
                                e.file_name().to_string_lossy().into_owned(),
                                std::fs::read_to_string(e.path()).ok(),
                            )
                        })
                        .collect();
                assert_eq!(by_ipc, by_disk, "{}", dir.display());
                seen.insert(dir, by_ipc);
            }
        }
        // ACME-170: the external worktree differs from the main checkout in tasks.md only.
        let pick = |part: &str| {
            seen.iter()
                .find(|(d, _)| {
                    d.ends_with("acme-170-rate-limit")
                        && d.components().any(|c| c.as_os_str() == part)
                })
                .unwrap()
                .1
        };
        let (main, ext) = (pick("projects"), pick("external"));
        let differ: Vec<&String> = main
            .keys()
            .filter(|k| main.get(*k) != ext.get(*k))
            .collect();
        assert_eq!(differ, ["tasks.md"]);
    }

    #[test]
    fn copy_context_over_ipc() {
        // SKI-44: the text of one copy, relative by default; a changed file makes it stale.
        let (app, webview, _tmp) = app_on_fixtures("copy-context");
        scan_and_wait(&app, &webview);
        let (id, dir) = acme_142(&webview);
        let root = dir.ancestors().nth(3).unwrap().to_path_buf();
        // On Windows the index keeps the verbatim form and the text has the plain one. `times`
        // finds the folder in any form: verbatim (the plain one is inside it), with `\` or `/`.
        let root_text = root.to_string_lossy();
        let root_text = root_text.strip_prefix(r"\\?\").unwrap_or(&root_text);
        let slashes = |s: &str| s.replace('\\', "/");
        let folded = |s: &str| slashes(s).to_lowercase();
        let times = |text: &str| folded(text).matches(&folded(root_text)).count();
        let options = |absolute: bool| json!({ "locale": "pt-BR", "absolutePath": absolute });
        let build = |target: Value, options: Value| {
            invoke(
                &webview,
                "copy_context",
                json!({ "instanceId": id, "target": target, "options": options }),
            )
        };
        let spec = build(json!({ "kind": "spec" }), options(false)).unwrap();
        let text = spec["text"].as_str().unwrap();
        assert!(text.contains("\nPasta: .specs/features/acme-142-service-tokens/\n"));
        assert_eq!(times(text), 0, "{text}");
        let task = json!({ "kind": "task", "id": "T1" });
        let on = build(task.clone(), options(true)).unwrap();
        let on = on["text"].as_str().unwrap();
        assert_eq!(times(on), 1, "{on}");
        assert!(
            on.contains(&format!("\nPasta da cópia: {root_text}\n")),
            "{on}"
        );
        let code = |target: Value| build(target, options(false)).unwrap_err()["code"].clone();
        assert_eq!(
            code(json!({ "kind": "task", "id": "T99" })),
            "task_not_found"
        );
        assert_eq!(
            code(json!({ "kind": "criterion", "id": "TOK-99" })),
            "criterion_not_found"
        );
        // The option is off when the interface does not send it (CTX-02).
        let default = build(task.clone(), json!({ "locale": "en" })).unwrap();
        assert_eq!(times(default["text"].as_str().unwrap()), 0);

        // The path of the copy in the source is hidden in every form it can be written.
        let tasks_md = dir.join("tasks.md");
        let tasks = std::fs::read_to_string(&tasks_md).unwrap();
        let mut written = vec![
            root.to_string_lossy().into_owned(),
            root_text.to_owned(),
            slashes(root_text),
        ];
        // On Linux another case is another folder.
        if cfg!(windows) {
            written.extend([root_text.to_uppercase(), folded(root_text)]);
        }
        for form in written {
            let own = tasks.replacen("- [x] T1: ", &format!("- [x] T1: {form}/x.md "), 1);
            assert_eq!(times(&own), 1);
            std::fs::write(&tasks_md, own).unwrap();
            let got = build(task.clone(), options(false)).unwrap();
            let got = got["text"].as_str().unwrap();
            assert_eq!(times(got), 0, "{got}");
            // Without quotes, what follows the path on its line goes too.
            assert!(got.contains(": [oculto: caminho local]\n"), "{got}");
        }
        // A Windows path with spaces, down to its last name.
        let other = r"ver c:\USERS\Zeta Quux\Cliente Novo Sul";
        let own = tasks.replacen("- [x] T1: ", &format!("- [x] T1: {other} "), 1);
        std::fs::write(&tasks_md, own).unwrap();
        let got = build(task.clone(), options(false)).unwrap();
        let got = got["text"].as_str().unwrap();
        assert!(got.contains(": ver [oculto: caminho local]\n"), "{got}");
        assert!(!got.contains("Quux") && !got.contains("Novo Sul"), "{got}");
        std::fs::write(&tasks_md, tasks).unwrap();

        let off = build(task.clone(), options(false)).unwrap();
        let current = || {
            invoke(
                &webview,
                "copy_context_current",
                json!({ "instanceId": id, "target": task, "options": options(false), "version": off["version"] }),
            )
            .unwrap()["kind"]
                .clone()
        };
        assert_eq!(current(), "current");
        let spec_md = dir.join("spec.md");
        let before = std::fs::read_to_string(&spec_md).unwrap();
        std::fs::write(&spec_md, format!("{before}\nMais uma linha.\n")).unwrap();
        assert_eq!(current(), "stale");
    }

    #[test]
    fn compare_requirements_over_ipc() {
        // SKI-55: "Antes" and "Depois" in the order of the arguments, with both branches.
        let (app, webview, _tmp) = app_on_fixtures("compare-requirements");
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec = spec_of(&list, "acme-142-service-tokens").unwrap();
        let copies = spec["instances"].as_array().unwrap();
        let (one, two) = (&copies[0], &copies[1]);
        let compare = |before: &Value, after: &Value| {
            invoke(
                &webview,
                "compare_requirements",
                json!({ "beforeId": before["id"], "afterId": after["id"] }),
            )
        };
        let spec_md = |copy: &Value| PathBuf::from(copy["path"].as_str().unwrap()).join("spec.md");
        std::fs::write(spec_md(one), "1. a <!-- TOK-01 -->\n2. b <!-- TOK-02 -->\n").unwrap();
        std::fs::write(
            spec_md(two),
            "1. a2 <!-- TOK-01 -->\n2. c <!-- TOK-03 -->\n",
        )
        .unwrap();
        let ids = |v: &Value, list: &str| -> Vec<Value> {
            let items = v["outcome"]["changes"][list].as_array().unwrap();
            items.iter().map(|i| i["id"].clone()).collect()
        };
        for (before, after, added, removed) in [
            (one, two, "TOK-03", "TOK-02"),
            (two, one, "TOK-02", "TOK-03"),
        ] {
            let got = compare(before, after).unwrap();
            assert_eq!(got["beforeBranch"], before["branch"]);
            assert_eq!(got["afterBranch"], after["branch"]);
            assert_ne!(got["beforeBranch"], got["afterBranch"]);
            assert_eq!(got["outcome"]["kind"], "compared");
            assert_eq!(ids(&got, "added"), [added]);
            assert_eq!(ids(&got, "removed"), [removed]);
            assert_eq!(ids(&got, "changed"), ["TOK-01"]);
        }

        // Without spec.md it is a result with the reason, and the other files still compare.
        std::fs::remove_file(spec_md(two)).unwrap();
        let got = compare(one, two).unwrap();
        assert_eq!(got["outcome"]["kind"], "notRead");
        assert_eq!(
            got["outcome"]["unread"],
            json!([{ "side": "after", "branch": two["branch"], "problem": "missing" }])
        );
        let tasks = json!({ "instanceId": two["id"], "name": "tasks.md" });
        assert!(invoke(&webview, "read_file", tasks).unwrap()["text"].is_string());

        // Copies of two specs are not a pair.
        let other = spec_of(&list, "acme-170-rate-limit").unwrap();
        let got = compare(one, &other["instances"][0]);
        assert_eq!(got.unwrap_err()["code"], "invalid");
        let unknown = json!({ "id": 999_999 });
        assert_eq!(compare(one, &unknown).unwrap_err()["code"], "not_found");
    }

    #[test]
    fn export_check_lists_local_paths_and_nothing_else() {
        // EXP-02: the spec folder, the repository and the home folder in the content are
        // listed, the most specific kind first; an HTML without them gives nothing.
        let (app, webview, _tmp) = app_on_fixtures("export-check");
        scan_and_wait(&app, &webview);
        let (id, dir) = acme_142(&webview);
        let check = |html: String| -> Vec<Value> {
            invoke(
                &webview,
                "export_check",
                json!({ "instanceId": id, "html": html }),
            )
            .unwrap()
            .as_array()
            .unwrap()
            .clone()
        };
        assert!(
            check("<!doctype html><h1>ACME-142</h1><pre><code>cargo test</code></pre>".into())
                .is_empty()
        );
        let repo = dir.ancestors().nth(3).unwrap().to_path_buf();
        let html = format!(
            "<pre><code>cd {}\nls {}/src</code></pre>",
            dir.display(),
            repo.display()
        );
        let kinds: Vec<Value> = check(html).iter().map(|l| l["kind"].clone()).collect();
        assert_eq!(kinds, [json!("instance"), json!("repository")]);
        if let Some(home) = dirs::home_dir() {
            let html = format!("<p>veja {}/notas.txt</p>", home.display());
            let leaks = check(html);
            assert_eq!(leaks.len(), 1, "{leaks:?}");
            assert_eq!(leaks[0]["kind"], "home");
            assert!(leaks[0]["context"].as_str().unwrap().contains("notas.txt"));
        }
    }

    #[test]
    fn the_webview_gets_no_dialog_nor_file_system_permission() {
        // TD-33: the save dialog and the write belong to the backend only.
        let cap: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest_dir().join("capabilities/default.json")).unwrap(),
        )
        .unwrap();
        for p in cap["permissions"].as_array().unwrap() {
            let id = p
                .as_str()
                .map_or_else(|| p["identifier"].as_str().unwrap_or(""), |s| s);
            assert!(!id.starts_with("dialog:") && !id.starts_with("fs:"), "{id}");
        }
        // Nor does any other capability file exist that could grant them.
        let files: Vec<_> = std::fs::read_dir(manifest_dir().join("capabilities"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["default.json"]);
    }

    #[test]
    fn command_line_grammar() {
        let (app, _webview, _tmp) = app_on_fixtures("cli-grammar");
        let cwd = Path::new("/somewhere");
        assert!(
            matches!(parse(&app, &["--help"], cwd), cli::CliRequest::Help(h) if h.contains("open"))
        );
        assert!(matches!(
            parse(&app, &["open", "--help"], cwd),
            cli::CliRequest::Help(_)
        ));
        assert_eq!(parse(&app, &["--version"], cwd), cli::CliRequest::Version);
        assert_eq!(parse(&app, &[], cwd), cli::CliRequest::Nothing);
        assert_eq!(
            parse(&app, &["."], cwd),
            cli::CliRequest::Here(cwd.join("."))
        );
        assert_eq!(
            parse(&app, &["open", "ACME-142"], cwd),
            cli::CliRequest::Open {
                query: "ACME-142".into(),
                cwd: cwd.to_path_buf()
            }
        );
    }

    #[test]
    fn command_line_navigation_end_to_end() {
        let (app, webview, tmp) = app_on_fixtures("cli-nav");
        scan_and_wait(&app, &webview);
        let ws = tmp.path().join("ws").canonicalize().unwrap();
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let spec_id = |folder: &str, project: usize| -> Value {
            list[project]["specs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["folder"] == folder)
                .unwrap()["id"]
                .clone()
        };
        let take = || invoke(&webview, "take_cli_open", json!({})).unwrap();

        // CLI-02: a key in one project opens it; a key in two projects asks to pick.
        cli_delivery::deliver(app.handle(), parse(&app, &["open", "ACME-142"], &ws));
        assert_eq!(
            take(),
            json!({ "kind": "spec", "specId": spec_id("acme-142-service-tokens", 1), "instanceId": null, "file": null })
        );
        cli_delivery::deliver(app.handle(), parse(&app, &["open", "acme-200"], &ws));
        let pick = take();
        assert_eq!(pick["kind"], "pick");
        assert_eq!(pick["specIds"].as_array().unwrap().len(), 2);

        // CLI-01: `quire .` inside the worktree of acme-170 lists its specs, highlighted.
        let wt = ws.join("external/acme-170/acme_gateway");
        cli_delivery::deliver(app.handle(), parse(&app, &["."], &wt.join("src")));
        let here = take();
        assert_eq!(here["kind"], "highlight", "{here}");
        assert_eq!(here["specIds"].as_array().unwrap().len(), 3);

        // CLI-03: a path to a spec file opens that spec in that instance.
        let file = wt.join(".specs/features/acme-170-rate-limit/tasks.md");
        cli_delivery::deliver(
            app.handle(),
            parse(&app, &["open", file.to_str().unwrap()], &ws),
        );
        let by_path = take();
        assert_eq!(by_path["kind"], "spec");
        assert_eq!(by_path["specId"], spec_id("acme-170-rate-limit", 1));
        assert!(by_path["instanceId"].is_number());
        assert_eq!(by_path["file"], "tasks.md");

        cli_delivery::deliver(app.handle(), parse(&app, &["open", "NOPE-1"], &ws));
        assert_eq!(take(), json!({ "kind": "notFound", "query": "NOPE-1" }));
        assert_eq!(take(), Value::Null, "taking clears it");
    }

    #[test]
    fn resume_keeps_recents_by_identity_and_follows_the_scan_paths() {
        // A2c over IPC: RES-01 (Continuar, count), RES-02 (preference), RES-03 (identity),
        // RES-05 (root removed), RES-06 (forgotten: empty), RES-07 (a patch keeps the recents).
        let config = "scan_paths = [\"ws/projects\", \"ws/lab\"]\n[projects.acme_gateway]\npreset = \"sdd\"\n[projects.acme_billing]\npreset = \"sdd\"\n[projects.acme_lab]\npreset = \"sdd\"\n";
        let (app, webview, _tmp) = app_on_fixtures_with("resume", config);
        scan_and_wait(&app, &webview);
        let resume = || invoke(&webview, "get_resume", json!({})).unwrap();
        // Nothing opened yet: "Ainda não há recentes".
        assert_eq!(resume()["items"], json!([]));
        assert_eq!(resume()["onOpen"], "home");

        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let lab = instance_at(&list, "lab/acme_lab/.specs/features/spec-11-defects");
        let (gateway, _) = acme_142(&webview);
        let visit = |id: &Value, file: Value| {
            invoke(
                &webview,
                "record_visit",
                json!({ "instanceId": id, "file": file }),
            )
            .unwrap();
        };
        visit(&json!(lab), json!("tasks.md"));
        visit(&gateway, Value::Null);
        visit(&json!(lab), json!("spec.md"));
        let view = resume();
        let items = view["items"].as_array().unwrap();
        assert_eq!(items.len(), 2, "{view}");
        let first = &items[0];
        assert_eq!(first["spec"], "spec-11-defects");
        assert_eq!(first["file"], "spec.md");
        assert_eq!(first["projectName"], "acme_lab");
        assert_eq!(first["target"]["state"], "available");
        assert_eq!(first["target"]["found"]["copy"]["instanceId"], json!(lab));
        // Kept by identity, not by row: the file holds paths and folders only.
        let nav = invoke(&webview, "get_navigation", json!({})).unwrap();
        let kept = &nav["recents"][0];
        assert!(kept.get("instanceId").is_none() && kept.get("specId").is_none());
        assert!(
            kept["copy"]
                .as_str()
                .unwrap()
                .replace('\\', "/")
                .ends_with("spec-11-defects")
        );

        // A write of the layout or the filters never loses a recent.
        invoke(
            &webview,
            "update_navigation",
            json!({ "patch": { "layout": { "sidebarCollapsed": true, "rightCollapsed": false } } }),
        )
        .unwrap();
        assert_eq!(resume()["items"].as_array().unwrap().len(), 2);

        // A gone index row is ignored.
        visit(&json!(999_999), Value::Null);
        assert_eq!(resume()["items"].as_array().unwrap().len(), 2);

        // Preferences: what opens and how many are shown.
        let set = |extra: Value| {
            let mut settings = json!({ "scanPaths": ["ws/projects"], "pollIntervalMs": 3000, "theme": null, "language": null, "projects": [] });
            for (k, v) in extra.as_object().unwrap() {
                settings[k] = v.clone();
            }
            invoke(&webview, "set_config", json!({ "settings": settings }))
        };
        assert_eq!(
            set(json!({ "recents": 0 })).unwrap_err()["code"],
            "recents_range"
        );
        let saved = set(json!({ "onOpen": "last-spec", "recents": 1 })).unwrap();
        assert_eq!(
            (saved["onOpen"].clone(), saved["recents"].clone()),
            (json!("last-spec"), json!(1))
        );
        scan_and_wait(&app, &webview);
        // RES-05: the lab root left the scan paths; its recent is gone from the list, and the
        // gateway one shows within the count of 1.
        let view = resume();
        let items = view["items"].as_array().unwrap();
        assert_eq!(items.len(), 1, "{view}");
        assert_eq!(items[0]["spec"], "acme-142-service-tokens");
        assert_eq!(view["onOpen"], "last-spec");

        // RES-06: with the state forgotten, the recents start empty.
        invoke(&webview, "forget_navigation", json!({})).unwrap();
        assert_eq!(resume()["items"], json!([]));
    }

    #[test]
    fn preferences_are_saved_and_applied_without_restart() {
        let (app, webview, tmp) = app_on_fixtures("prefs");
        scan_and_wait(&app, &webview);
        let config = invoke(&webview, "get_config", json!({})).unwrap();
        assert_eq!(config["editable"], true);
        let missing = tmp.path().join("missing").display().to_string();
        let saved = invoke(
            &webview,
            "set_config",
            json!({ "settings": {
                "scanPaths": ["ws/projects", missing],
                "pollIntervalMs": 2000,
                "theme": "light",
                "projects": [
                    { "name": "acme_gateway", "preset": "sdd", "alias": "gateway", "issueUrlBase": "https://tracker.example/browse/" },
                    { "name": "acme_billing", "preset": "generic", "alias": null, "issueUrlBase": null }
                ]
            }}),
        )
        .unwrap();
        assert_eq!(saved["theme"], "light");
        assert_eq!(saved["pollIntervalMs"], 2000);
        let status = saved["scanPathStatus"].as_array().unwrap();
        assert_eq!(status[0]["error"], Value::Null);
        assert_eq!(status[1]["error"]["code"], "path_not_found", "{status:?}");
        assert!(
            status[1]["error"]["message"]
                .as_str()
                .unwrap()
                .contains("does not exist"),
            "{status:?}"
        );
        let text = std::fs::read_to_string(tmp.path().join("quire.toml")).unwrap();
        assert!(
            text.contains("alias = \"gateway\"") && text.contains("theme = \"light\""),
            "{text}"
        );

        // Applied without restart: the rescan picks up the alias and the new preset.
        scan_and_wait(&app, &webview);
        wait_for("the alias in the list", Duration::from_secs(5), || {
            let list = invoke(&webview, "list_projects", json!({})).unwrap();
            list.as_array()
                .unwrap()
                .iter()
                .any(|p| p["alias"] == "gateway")
                && list
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["name"] == "acme_billing" && p["preset"] == "generic")
        });

        let bad = invoke(
            &webview,
            "set_config",
            json!({ "settings": { "scanPaths": [], "pollIntervalMs": 10, "theme": null, "projects": [] } }),
        );
        assert_eq!(bad.unwrap_err()["code"], "poll_interval_range");
        let bad_preset = invoke(
            &webview,
            "set_config",
            json!({ "settings": { "scanPaths": [], "pollIntervalMs": 3000, "theme": null,
                "projects": [{ "name": "x", "preset": "nope", "alias": null, "issueUrlBase": null }] } }),
        );
        assert_eq!(bad_preset.unwrap_err()["code"], "config_unknown_preset");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("quire.toml")).unwrap(),
            text,
            "nothing written on error"
        );
    }

    #[test]
    fn list_projects_end_to_end_over_ipc() {
        let (app, webview, _tmp) = app_on_fixtures("list");
        assert_eq!(
            invoke(&webview, "list_projects", json!({})).unwrap(),
            json!([]),
            "empty cache before scan"
        );
        scan_and_wait(&app, &webview);

        let list = invoke(&webview, "list_projects", json!({ "filter": null })).unwrap();
        let names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["acme_billing", "acme_gateway"]);
        let gateway = &list[1];
        assert_eq!(gateway["preset"], "sdd");
        let s170 = gateway["specs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["folder"] == "acme-170-rate-limit")
            .unwrap();
        assert_eq!(s170["versionsBadge"], 2);
        assert_eq!(s170["issueKey"], "ACME-170");
        let default = &s170["instances"][s170["defaultIndex"].as_u64().unwrap() as usize];
        assert_eq!(default["kind"], "worktree");
        assert_eq!(default["branch"], "feat/acme-170-rate-limit");
        assert_eq!(default["progress"], json!([2, 3]));

        let filtered = invoke(
            &webview,
            "list_projects",
            json!({ "filter": { "text": "bill-31" } }),
        )
        .unwrap();
        assert_eq!(filtered.as_array().unwrap().len(), 1);
        assert_eq!(filtered[0]["specs"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn spec_files_tasks_gates_and_lessons_over_ipc() {
        let (app, webview, _tmp) = app_on_fixtures("spec");
        scan_and_wait(&app, &webview);
        let list = invoke(&webview, "list_projects", json!({})).unwrap();
        let find = |project: usize, folder: &str| -> Value {
            list[project]["specs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["folder"] == folder)
                .unwrap()
                .clone()
        };

        let s142 = find(1, "acme-142-service-tokens");
        let detail = invoke(&webview, "get_spec", json!({ "specId": s142["id"] })).unwrap();
        assert_eq!(
            detail["tabs"],
            json!([
                "spec.md",
                "design.md",
                "tasks.md",
                "summary.md",
                "validation.md",
                "gates.jsonl",
                "lessons.jsonl"
            ])
        );
        assert_eq!(detail["others"], json!(["notes.md", "payload.json"]));
        assert_eq!(
            detail["header"][1]["url"],
            "https://tracker.example/browse/ACME-142"
        );
        assert_eq!(detail["project"]["displayName"], "acme_gateway");
        let instance_id = detail["spec"]["instances"]
            [detail["instanceIndex"].as_u64().unwrap() as usize]["id"]
            .clone();

        let other = detail["spec"]["instances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].clone())
            .find(|i| *i != instance_id)
            .unwrap();
        let picked = invoke(
            &webview,
            "get_spec",
            json!({ "specId": s142["id"], "instanceId": other }),
        )
        .unwrap();
        assert_ne!(picked["instanceIndex"], detail["instanceIndex"]);

        let file = invoke(
            &webview,
            "read_file",
            json!({ "instanceId": instance_id, "name": "payload.json" }),
        )
        .unwrap();
        assert_eq!(
            (file["kind"].as_str(), file["large"].as_bool()),
            (Some("json"), Some(false))
        );
        assert!(file["text"].as_str().unwrap().contains("shown-once"));
        let escape = invoke(
            &webview,
            "read_file",
            json!({ "instanceId": instance_id, "name": "../../../.git/config" }),
        );
        assert_eq!(escape.unwrap_err()["code"], "not_found");

        let tasks = invoke(&webview, "get_tasks", json!({ "instanceId": instance_id })).unwrap();
        assert_eq!(
            (tasks["done"].as_u64(), tasks["total"].as_u64()),
            (Some(7), Some(8))
        );
        assert_eq!(tasks["phases"][1]["state"], "inProgress");
        assert_eq!(
            tasks["phases"][1]["diagram"],
            json!([["T4", "T5"], ["T4", "T6"]])
        );

        let bill = find(0, "bill-31-invoice-export");
        let bill_detail = invoke(&webview, "get_spec", json!({ "specId": bill["id"] })).unwrap();
        let bill_instance = bill_detail["spec"]["instances"][0]["id"].clone();
        let gates = invoke(
            &webview,
            "get_gates",
            json!({ "instanceId": bill_instance }),
        )
        .unwrap();
        assert_eq!(gates["skipped"], 2);
        assert_eq!(
            gates["counts"],
            json!({ "runs": 3, "passed": 2, "failed": 1, "unknown": 0 })
        );
        assert_eq!(gates["runs"][0]["level"], "final", "newest first");
        assert_eq!(gates["missing"], false);
        assert_eq!(gates["runs"][0]["outcome"], "passed");

        // The status strip (A4): the same R1 as the tasks panel, the same R2 as the gates tab.
        let strip = invoke(
            &webview,
            "get_spec_status",
            json!({ "instanceId": instance_id }),
        )
        .unwrap();
        assert_eq!(strip["tasks"]["kind"], "read");
        assert_eq!(
            (
                strip["tasks"]["done"].as_u64(),
                strip["tasks"]["total"].as_u64()
            ),
            (Some(7), Some(8))
        );
        assert!(tasks["next"].is_string());
        assert_eq!(strip["tasks"]["next"]["id"], tasks["next"]);
        let bill_strip = invoke(
            &webview,
            "get_spec_status",
            json!({ "instanceId": bill_instance }),
        )
        .unwrap();
        assert_eq!(bill_strip["gate"]["kind"], "read");
        assert_eq!(bill_strip["gate"]["runs"], 3);
        assert_eq!(
            bill_strip["gate"]["last"]["level"],
            gates["runs"][0]["level"]
        );
        assert_eq!(
            bill_strip["gate"]["last"]["outcome"],
            gates["runs"][0]["outcome"]
        );
        let lessons = invoke(
            &webview,
            "get_lessons",
            json!({ "instanceId": bill_instance }),
        )
        .unwrap();
        assert_eq!(lessons["lessons"][0]["signal"], "spec_precision_gap");

        let config = invoke(&webview, "get_config", json!({})).unwrap();
        assert_eq!(config["pollIntervalMs"], 3000);
        let bad = invoke(
            &webview,
            "open_external",
            json!({ "url": "file:///etc/passwd" }),
        );
        assert_eq!(bad.unwrap_err()["code"], "invalid_url");
    }
}
