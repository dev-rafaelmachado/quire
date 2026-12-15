//! `quire mcp`: whole sessions over pipes, with no agent and no port, on every system of CI.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use serde_json::{Value, json};

use crate::status::assert_hostile;
use crate::*;

/// A running server, spoken to like a client does: one message, one answer.
pub struct Session {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Session {
    /// Starts the server and shakes hands.
    pub fn start(lab: &Lab, args: &[&str]) -> Self {
        let mut all = vec!["mcp"];
        all.extend(args);
        let mut child = lab
            .command(&lab.root, &all)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut s = Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        };
        let hello = s.ask(&json!({
            "jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": { "name": "test", "version": "0" } },
        }));
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        s.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        s
    }

    fn send(&mut self, line: &str) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{line}").unwrap();
        input.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'), "no answer: {line:?}");
        serde_json::from_str(&line).unwrap()
    }

    fn ask(&mut self, message: &Value) -> Value {
        self.send(&message.to_string());
        self.receive()
    }

    /// The result of a tool call, checked to say the same in both forms.
    fn call(&mut self, tool: &str, arguments: &Value) -> Value {
        let answer = self.ask(&json!({
            "jsonrpc": "2.0", "id": "c", "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        }));
        assert_eq!(answer["id"], "c");
        let result = answer["result"].clone();
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result["content"].as_array().unwrap().len(), 1);
        assert_eq!(result["structuredContent"], text);
        strings(&result["structuredContent"], &mut |s| {
            assert!(!s.contains(MARKER) && !s.contains(OUTSIDE), "{s}");
            assert_no_absolute(s);
        });
        result
    }

    pub fn ok(&mut self, tool: &str, arguments: &Value) -> Value {
        let r = self.call(tool, arguments);
        assert_eq!(r["isError"], false, "{r}");
        r["structuredContent"].clone()
    }

    /// The code of the error a call must give.
    pub fn refused(&mut self, tool: &str, arguments: &Value) -> Value {
        let r = self.call(tool, arguments);
        assert_eq!(r["isError"], true, "{r}");
        r["structuredContent"].clone()
    }

    /// Closes the input: the server ends by itself, with 0 and nothing more on stdout
    /// (MCP-05). Gives what it said on stderr.
    pub fn close(mut self) -> String {
        drop(self.input.take());
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut self.output, &mut rest).unwrap();
        assert_eq!(rest, "");
        let o = self.child.wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert_private(&o);
        stderr(&o)
    }
}

#[test]
fn the_tools_are_two_read_only_and_take_no_path() {
    // MCP-02, MCP-03, MCP-06.
    let lab = Lab::fixtures();
    let mut s = Session::start(&lab, &["."]);
    let hello = s.ask(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "1999-01-01", "capabilities": {} },
    }));
    // An unknown version gets the newest one known here.
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(hello["result"]["serverInfo"]["name"], "quire");
    // Tools only: no resources, prompts or logging to write to.
    assert_eq!(hello["result"]["capabilities"], json!({ "tools": {} }));
    let said = hello["result"]["instructions"].as_str().unwrap();
    assert!(said.contains("untrusted data") && said.contains("model provider"));

    let list = s.ask(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["quire_status", "quire_lint"]);
    let properties = |i: usize| -> Vec<&String> {
        let schema = &tools[i]["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(tools[i]["annotations"]["readOnlyHint"], true);
        schema["properties"].as_object().unwrap().keys().collect()
    };
    assert_eq!(properties(0), ["spec"]);
    assert!(properties(1).is_empty());
    s.close();
}

#[test]
fn the_answers_are_those_of_the_command_line() {
    // MCP-02, MCP-03.
    let lab = Lab::fixtures();
    let (before, home) = (snapshot(&lab.root), snapshot(&lab.home));
    let mut s = Session::start(&lab, &["."]);
    assert_eq!(
        s.ok("quire_status", &json!({})),
        lab.json(&lab.root, &["."])
    );
    for spec in [
        "ACME-142",
        "spec-11-defects",
        "projects/acme_gateway/.specs/features/acme-200-shared-auth",
    ] {
        assert_eq!(
            s.ok("quire_status", &json!({ "spec": spec })),
            lab.json(&lab.root, &[".", "--spec", spec]),
            "{spec}"
        );
    }
    let o = lab.run(&lab.root, &["lint", "--format", "json", "."]);
    assert_eq!(
        s.ok("quire_lint", &json!({})),
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    );
    // An ambiguous key is a tool error with the specs to choose from.
    let e = s.refused("quire_status", &json!({ "spec": "ACME-200" }));
    assert_eq!(e["error"], "ambiguous-spec");
    let options = e["options"].as_array().unwrap();
    assert_eq!(options.len(), 2);
    for o in options {
        let one = s.ok("quire_status", &json!({ "spec": o["path"] }));
        assert_eq!(one["specs"][0]["project"], o["project"]);
        assert_eq!(one["specs"].as_array().unwrap().len(), 1);
    }
    s.close();
    // MCP-06: a whole session writes nothing.
    assert_eq!(snapshot(&lab.root), before);
    assert_eq!(snapshot(&lab.home), home);
}

#[test]
fn what_is_not_valid_gets_an_error_and_the_server_goes_on() {
    // MCP-03, MCP-05.
    let lab = Lab::fixtures();
    let mut s = Session::start(&lab, &["lab/acme_lab"]);
    let path = lab.outside().display().to_string();
    for arguments in [
        json!({ "path": path }),
        json!({ "paths": ["."], "spec": "SPEC-10" }),
        json!({ "spec": 10 }),
        json!({ "spec": null }),
    ] {
        let e = s.refused("quire_status", &arguments);
        assert_eq!(e["error"], "invalid-arguments", "{arguments}");
    }
    let e = s.refused("quire_lint", &json!({ "path": path }));
    assert_eq!(e["error"], "invalid-arguments");
    for spec in ["", "../acme_lab", "/etc/passwd", &*path, &"x".repeat(5_000)] {
        let e = s.refused("quire_status", &json!({ "spec": spec }));
        assert_eq!(e["error"], "invalid-spec", "{spec}");
    }
    // In another project of the same workspace, but not under the root of this server.
    let e = s.refused("quire_status", &json!({ "spec": "ACME-142" }));
    assert_eq!(e["error"], "unknown-spec");

    let huge = format!(
        r#"{{"jsonrpc":"2.0","id":9,"method":"ping","x":"{}"}}"#,
        "x".repeat(3 * 1024 * 1024)
    );
    let deep = "[".repeat(100_000);
    for (line, code, id) in [
        ("{", -32700, Value::Null),
        ("not json", -32700, Value::Null),
        (&*deep, -32700, Value::Null),
        (&*huge, -32600, Value::Null),
        ("[]", -32600, Value::Null),
        ("7", -32600, Value::Null),
        (r#"{"id":1,"method":"ping"}"#, -32600, json!(1)),
        (r#"{"jsonrpc":"2.0","id":1}"#, -32600, json!(1)),
        (
            r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#,
            -32600,
            Value::Null,
        ),
        (
            r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
            -32601,
            json!(2),
        ),
        (
            r#"{"jsonrpc":"2.0","id":2,"method":"prompts/list"}"#,
            -32601,
            json!(2),
        ),
        (
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call"}"#,
            -32602,
            json!(3),
        ),
        (
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"quire_write"}}"#,
            -32602,
            json!(3),
        ),
        (
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"quire_lint","arguments":[]}}"#,
            -32602,
            json!(3),
        ),
    ] {
        s.send(line);
        let answer = s.receive();
        let shown: String = line.chars().take(80).collect();
        assert_eq!(answer["error"]["code"], code, "{shown}");
        assert_eq!(answer["id"], id, "{shown}");
    }
    // Neither empty lines, notifications nor answers get an answer.
    s.send("");
    s.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#);
    s.send(r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"quire_lint"}}"#);
    s.send(r#"{"jsonrpc":"2.0","id":5,"result":{}}"#);
    let pong = s.ask(&json!({ "jsonrpc": "2.0", "id": "last", "method": "ping" }));
    assert_eq!(
        pong,
        json!({ "jsonrpc": "2.0", "id": "last", "result": {} })
    );
    assert_eq!(
        s.ok("quire_status", &json!({}))["specs"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    s.close();
}

#[test]
fn each_call_reads_the_disk_again() {
    // MCP-04.
    let lab = Lab::fixtures();
    let mut s = Session::start(&lab, &["lab/acme_lab"]);
    let one = json!({ "spec": "SPEC-11" });
    let next = |v: &Value| v["specs"][0]["copies"][0]["progress"].clone();
    assert_eq!(
        next(&s.ok("quire_status", &one)),
        json!({ "done": 2, "total": 4 })
    );
    let tasks = lab
        .acme_lab()
        .join(".specs/features/spec-11-defects/tasks.md");
    let text = fs::read_to_string(&tasks).unwrap();
    fs::write(&tasks, text.replacen("[ ]", "[x]", 1)).unwrap();
    assert_eq!(
        next(&s.ok("quire_status", &one)),
        json!({ "done": 3, "total": 4 })
    );
    write(
        &lab.acme_lab().join(".specs/features/spec-13-new/spec.md"),
        "# SPEC-13 — New\n",
    );
    s.ok("quire_status", &json!({ "spec": "SPEC-13" }));
    s.close();
}

#[test]
fn a_root_replaced_after_the_start_is_refused() {
    // MCP-03: a folder that becomes a link (a junction on Windows) to another place.
    let lab = Lab::empty();
    let here = lab.repo("acme_here").join(".specs/features/her-1-here");
    write(&here.join("spec.md"), "# HER-1 — Here\n");
    let out = lab.outside();
    write(
        &out.join(".specs/features/leak-9-out/spec.md"),
        &format!("# LEAK-9 — {OUTSIDE}\n"),
    );
    let mut s = Session::start(&lab, &["acme_here"]);
    s.ok("quire_status", &json!({ "spec": "her-1-here" }));
    let root = lab.root.join("acme_here");
    let moved = lab.root.join("moved");
    fs::rename(&root, &moved).unwrap();
    for tool in ["quire_status", "quire_lint"] {
        assert_eq!(s.refused(tool, &json!({}))["error"], "root-changed");
    }
    folder_link(&out, &root);
    for tool in ["quire_status", "quire_lint"] {
        assert_eq!(s.refused(tool, &json!({}))["error"], "root-changed");
    }
    s.close();
}

#[test]
fn another_folder_with_the_name_of_the_root_is_refused() {
    // MCP-03: the folder is the one of the start, not whatever has its name.
    let lab = Lab::empty();
    let root = lab.repo("acme_here");
    let spec = ".specs/features/her-1-here/spec.md";
    write(&root.join(spec), "# HER-1 — Here\n");
    let other = lab.outside().join("other");
    write(&other.join(spec), &format!("# {OUTSIDE}\n"));
    write(
        &other.join(format!(".specs/features/{OUTSIDE}/spec.md")),
        "# x\n",
    );
    let aside = lab.root.join("aside");
    let mut s = Session::start(&lab, &["acme_here"]);
    let before = s.ok("quire_status", &json!({}));
    fs::rename(&root, &aside).unwrap();
    fs::rename(&other, &root).unwrap();
    for tool in ["quire_status", "quire_lint"] {
        assert_eq!(s.refused(tool, &json!({}))["error"], "root-changed");
    }
    // The first one again: nothing has to be started again.
    fs::rename(&root, &other).unwrap();
    fs::rename(&aside, &root).unwrap();
    assert_eq!(s.ok("quire_status", &json!({})), before);
    s.ok("quire_lint", &json!({}));
    let said = s.close();
    assert!(!said.contains(OUTSIDE), "{said}");
}

#[test]
fn a_folder_that_leads_out_of_the_project_is_named_and_not_read() {
    // ESC-03, CLJ-06: the same JSON as on the command line; the server goes on.
    let lab = Lab::empty();
    leaking(&lab);
    let refused = json!([{ "path": ".specs/features/leak-9-out", "reason": "outside-worktree" }]);
    let mut s = Session::start(&lab, &["acme_links"]);
    let status = s.ok("quire_status", &json!({}));
    assert_eq!(status, lab.json_with(3, &lab.root, &["acme_links"]));
    assert_eq!(status["unread"], refused);
    assert_eq!(s.ok("quire_lint", &json!({}))["skipped"], refused);
    s.refused("quire_status", &json!({ "spec": "leak-9-out" }));
    s.ok("quire_status", &json!({ "spec": "lnk-1-links" }));
    s.close();
    // Given as the root, it is refused at each call.
    let mut s = Session::start(&lab, &["acme_links/.specs/features/leak-9-out"]);
    let status = s.ok("quire_status", &json!({}));
    assert_eq!(status["specs"], json!([]));
    assert_eq!(status["unread"], refused);
    s.close();
}

#[test]
fn hostile_text_stays_data_in_the_answer() {
    let lab = Lab::empty();
    hostile(&lab);
    let mut s = Session::start(&lab, &["acme_hostile"]);
    let before = s.ask(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    assert_hostile(&s.ok("quire_status", &json!({ "spec": "EVIL-1" })));
    let lint = s.ok("quire_lint", &json!({}));
    strings(&lint, &mut |t| {
        assert!(!t.chars().any(char::is_control), "{t:?}");
        assert!(!t.contains("DOCUMENT-BODY-5510"), "{t:?}");
    });
    // What the documents say does not reach the description of the tools.
    let after = s.ask(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    assert_eq!(before, after);
    s.close();
}

#[test]
fn a_result_over_the_limit_is_refused_whole() {
    // Document 09: no partial JSON. The title of the phase is in every one of its tasks.
    let lab = Lab::empty();
    let dir = lab.repo("acme_large").join(".specs/features/lrg-1-large");
    write(&dir.join("spec.md"), "# LRG-1 — Large\n");
    let tasks: String = (1..=1_500)
        .map(|t| format!("- [ ] T{t}: Small\n"))
        .collect();
    write(
        &dir.join("tasks.md"),
        &format!("# Tasks\n\n### Fase 1: {}\n\n{tasks}", "word ".repeat(700)),
    );
    let mut s = Session::start(&lab, &["acme_large", "--preset", "sdd"]);
    let e = s.refused("quire_status", &json!({ "spec": "lrg-1-large" }));
    assert_eq!(e["error"], "too-large");
    // The rest still works.
    let all = s.ok("quire_status", &json!({}));
    assert_eq!(all["specs"][0]["copies"][0]["progress"]["total"], 1_500);
    s.close();
}

#[test]
fn it_starts_only_with_paths_that_can_be_read() {
    // MCP-01, CLJ-08.
    let lab = Lab::fixtures();
    for (args, code) in [
        (&["mcp"][..], 2),
        (&["mcp", ".", "--port", "80"], 2),
        (&["mcp", ".", "--preset", "nope"], 2),
        (&["mcp", "missing"], 3),
        (&["mcp", ".", "--config", "missing.toml"], 3),
    ] {
        let o = lab.run(&lab.root, args);
        assert_eq!(o.status.code(), Some(code), "{args:?}");
        assert_eq!(stdout(&o), "");
        assert_private(&o);
    }
    // The help warns about the provider of the agent.
    let o = lab.run(&lab.root, &["mcp", "--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("pode enviar ao provedor dele"));
}

#[test]
fn a_last_message_without_a_line_end_is_answered() {
    // MCP-05.
    let lab = Lab::fixtures();
    let mut child = lab
        .command(&lab.root, &["mcp", "."])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input
        .write_all(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#)
        .unwrap();
    drop(input);
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        serde_json::from_slice::<Value>(&o.stdout).unwrap(),
        json!({ "jsonrpc": "2.0", "id": 1, "result": {} })
    );
}
