#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn rasp(dir: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn git_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.email", "dev@example.com"],
        vec!["config", "user.name", "dev"],
        vec!["commit", "-q", "--allow-empty", "-m", "init"],
    ] {
        let status = Command::new("git")
            .args(&args)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
    dir
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn post_tool_autofixes_silently() {
    let dir = git_repo();
    let file = dir.path().join("main.rs");
    std::fs::write(&file, "fn main() {}\u{200B}\n").unwrap();
    let payload = json!({ "hook_event_name": "PostToolUse", "tool_name": "Write", "cwd": dir.path(), "tool_input": { "file_path": file } });
    let output = rasp(
        dir.path(),
        &["hook", "claude", "post-tool"],
        &payload.to_string(),
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "fn main() {}\n",
        "fixed"
    );
}

#[test]
fn post_tool_reports_remaining_errors_with_exit_two() {
    let dir = git_repo();
    let file = dir.path().join("data.json");
    std::fs::write(&file, "{\"a\": \n").unwrap();
    let payload = json!({ "tool_name": "Edit", "cwd": dir.path(), "tool_input": { "file_path": "data.json" } });
    let output = rasp(
        dir.path(),
        &["hook", "claude", "post-tool"],
        &payload.to_string(),
    );
    assert_eq!(output.status.code(), Some(2), "exit");
    let stderr = text(&output.stderr);
    assert!(stderr.starts_with("data.json:"), "{stderr}");
    assert!(stderr.contains(" json-syntax "), "{stderr}");
    assert!(stderr.len() < 2000, "budget");
}

#[test]
fn post_tool_respects_autofix_off() {
    let dir = git_repo();
    std::fs::write(dir.path().join("rasp.toml"), "[agents]\nautofix = false\n").unwrap();
    let file = dir.path().join("main.rs");
    std::fs::write(&file, "fn main() {}\u{200B}\n").unwrap();
    let payload = json!({ "cwd": dir.path(), "tool_input": { "file_path": file } });
    let output = rasp(
        dir.path(),
        &["hook", "claude", "post-tool"],
        &payload.to_string(),
    );
    assert_eq!(output.status.code(), Some(2), "exit");
    assert!(text(&output.stderr).contains("invisible-unicode"), "rule");
}

#[test]
fn stop_blocks_on_changed_errors_and_honors_stop_hook_active() {
    let dir = git_repo();
    std::fs::write(dir.path().join("bad.json"), "{\n").unwrap();
    let payload =
        json!({ "hook_event_name": "Stop", "cwd": dir.path(), "stop_hook_active": false });
    let output = rasp(
        dir.path(),
        &["hook", "claude", "stop"],
        &payload.to_string(),
    );
    assert_eq!(output.status.code(), Some(0), "exit");
    let decision: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(decision["decision"], "block", "{decision}");
    assert!(
        decision["reason"].as_str().unwrap().contains("bad.json:"),
        "{decision}"
    );
    let payload = json!({ "cwd": dir.path(), "stop_hook_active": true });
    let output = rasp(
        dir.path(),
        &["hook", "claude", "stop"],
        &payload.to_string(),
    );
    assert_eq!(output.status.code(), Some(0), "exit");
    assert!(output.stdout.is_empty(), "no loop");
}

#[test]
fn stop_passes_when_clean() {
    let dir = git_repo();
    std::fs::write(dir.path().join("ok.json"), "{}\n").unwrap();
    let output = rasp(dir.path(), &["hook", "claude", "stop"], "{}");
    assert_eq!(output.status.code(), Some(0), "exit");
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
}

#[test]
fn session_start_prints_context() {
    let dir = git_repo();
    std::fs::write(dir.path().join("Cargo.toml"), "[workspace]\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "\n").unwrap();
    let output = rasp(dir.path(), &["hook", "claude", "session-start"], "{}");
    assert_eq!(output.status.code(), Some(0), "exit");
    let stdout = text(&output.stdout);
    assert!(stdout.contains("languages: rust 1"), "{stdout}");
    assert!(stdout.contains("package managers: cargo"), "{stdout}");
    assert!(stdout.contains("Cargo.toml [workspace]"), "{stdout}");
    assert!(stdout.contains("top-level dirs: src"), "{stdout}");
    assert!(stdout.len() < 6000, "token budget");
    assert!(
        stdout.contains("run only `rasp check`") && stdout.contains("`rasp lint --changed`"),
        "the silence of a hook is no lint: {stdout}"
    );
}

#[test]
fn init_agents_merges_and_is_idempotent() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join(".claude")).unwrap();
    std::fs::write(
        dir.path().join(".claude/settings.json"),
        r#"{"model":"keep","hooks":{"Stop":[{"hooks":[{"type":"command","command":"other"}]}]}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".mcp.json"),
        r#"{"mcpServers":{"other":{"command":"x"}}}"#,
    )
    .unwrap();
    let first = rasp(dir.path(), &["init", "--agents"], "");
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
    let printed = text(&first.stdout);
    assert_eq!(printed.lines().count(), 12, "{printed}");
    assert!(
        printed
            .lines()
            .last()
            .unwrap()
            .starts_with("Wrote 11 agent settings in "),
        "{printed}"
    );
    assert!(
        dir.path().join(".claude/skills/rasp/SKILL.md").is_file(),
        "skill"
    );
    let settings: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(settings["model"], "keep", "kept");
    assert_eq!(
        settings["hooks"]["Stop"].as_array().unwrap().len(),
        2,
        "kept other stop hook"
    );
    assert_eq!(
        settings["hooks"]["PostToolUse"][0]["matcher"], "Edit|Write|MultiEdit",
        "matcher"
    );
    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(".mcp.json")).unwrap())
            .unwrap();
    assert_eq!(mcp["mcpServers"]["other"]["command"], "x", "kept server");
    assert_eq!(
        mcp["mcpServers"]["rasp"],
        json!({"command":"rasp","args":["mcp"]}),
        "added"
    );
    let second = rasp(dir.path(), &["init", "--agents"], "");
    assert!(
        text(&second.stdout).contains("already configured"),
        "idempotent"
    );
}

#[test]
fn mcp_server_speaks_json_rpc_over_stdio() {
    let dir = git_repo();
    std::fs::write(dir.path().join("bad.json"), "{\n").unwrap();
    std::fs::write(dir.path().join("fix.rs"), "fn a() {}  \n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})).unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let init: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18", "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "rasp", "{init}");
    let mut ask = |request: Value| -> Value {
        writeln!(stdin, "{request}").unwrap();
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
    };
    let list = ask(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names.join(" "),
        "check lint format spell deadcode audit audit_fix ci tasks run deploy fix explain rules context i18n_check i18n_missing i18n_apply",
        "{list}"
    );
    let check = ask(
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check","arguments":{"paths":["bad.json"]}}}),
    );
    let structured = &check["result"]["structuredContent"];
    assert_eq!(structured["errors"], 1, "{check}");
    assert_eq!(
        structured["diagnostics"][0]["rule"], "json-syntax",
        "{check}"
    );
    assert_eq!(check["result"]["content"][0]["type"], "text", "{check}");
    let changed = ask(
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"check","arguments":{"changed":true}}}),
    );
    assert_eq!(
        changed["result"]["structuredContent"]["files_checked"], 2,
        "{changed}"
    );
    let preview = ask(
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"fix","arguments":{"paths":["fix.rs"],"dry_run":true}}}),
    );
    let diff = preview["result"]["structuredContent"]["files"][0]["diff"]
        .as_str()
        .unwrap();
    assert!(diff.contains("-fn a() {}  \n+fn a() {}\n"), "{diff}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("fix.rs")).unwrap(),
        "fn a() {}  \n",
        "dry run"
    );
    let applied = ask(
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"fix","arguments":{"paths":["fix.rs"]}}}),
    );
    assert_eq!(
        applied["result"]["structuredContent"]["dry_run"], false,
        "{applied}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("fix.rs")).unwrap(),
        "fn a() {}\n",
        "applied"
    );
    let bad = ask(
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"check","arguments":{"paths":["missing"]}}}),
    );
    assert_eq!(bad["result"]["isError"], true, "{bad}");
    assert!(
        bad["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("relative to the project root"),
        "{bad}"
    );
    let context =
        ask(json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"context"}}));
    assert_eq!(
        context["result"]["structuredContent"]["files"], 2,
        "{context}"
    );
    let rules =
        ask(json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"rules"}}));
    let listed = &rules["result"]["structuredContent"]["rules"];
    assert!(listed.as_array().unwrap().len() > 10, "{rules}");
    drop(ask);
    drop(stdin);
    assert!(child.wait().unwrap().success(), "clean exit");
}

fn fixture(name: &str, dir: &Path) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/agents")
        .join(format!("{name}.json"));
    let cwd = serde_json::to_string(&dir.to_string_lossy()).unwrap();
    std::fs::read_to_string(path)
        .unwrap()
        .replace("__CWD__", cwd.trim_matches('"'))
}

type Reader = fn(&Output) -> String;

fn broken_json_repo() -> tempfile::TempDir {
    let dir = git_repo();
    std::fs::write(dir.path().join("data.json"), "{\"a\": \n").unwrap();
    dir
}

#[test]
fn every_agent_post_tool_fixture_reports_in_its_format() {
    let dir = broken_json_repo();
    let expect: [(&str, Reader); 8] = [
        ("qwen", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            assert!(v.get("decision").is_none(), "{v}");
            v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .to_owned()
        }),
        ("claude", |o| {
            assert_eq!(o.status.code(), Some(2), "claude exit");
            text(&o.stderr)
        }),
        ("codex", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            assert!(v.get("decision").is_none(), "{v}");
            v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .to_owned()
        }),
        ("cursor", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            v["additional_context"].as_str().unwrap().to_owned()
        }),
        ("gemini", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            assert_eq!(v["hookSpecificOutput"]["hookEventName"], "AfterTool", "{v}");
            v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .to_owned()
        }),
        ("windsurf", |o| text(&o.stdout)),
        ("cline", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            assert_eq!(v["cancel"], false, "{v}");
            v["contextModification"].as_str().unwrap().to_owned()
        }),
        ("copilot", |o| {
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            v["additionalContext"].as_str().unwrap().to_owned()
        }),
    ];
    for (agent, read) in expect {
        let payload = fixture(&format!("{agent}-post-tool"), dir.path());
        let output = rasp(dir.path(), &["hook", agent, "post-tool"], &payload);
        if agent != "claude" {
            assert_eq!(
                output.status.code(),
                Some(0),
                "{agent}: {}",
                text(&output.stderr)
            );
        }
        let report = read(&output);
        assert!(report.starts_with("data.json:"), "{agent}: {report}");
        assert!(report.contains(" json-syntax "), "{agent}: {report}");
    }
}

#[test]
fn agent_stop_hooks_feed_findings_back_and_stop_looping() {
    let dir = broken_json_repo();
    let cwd = dir.path().to_string_lossy().into_owned();
    let cases = [
        (
            "codex",
            json!({ "cwd": cwd, "hook_event_name": "Stop", "stop_hook_active": false }),
            "decision",
            "block",
        ),
        (
            "qwen",
            json!({ "cwd": cwd, "hook_event_name": "Stop", "stop_hook_active": false }),
            "decision",
            "block",
        ),
        (
            "copilot",
            json!({ "cwd": cwd, "stop_hook_active": false }),
            "decision",
            "block",
        ),
        (
            "gemini",
            json!({ "cwd": cwd, "hook_event_name": "AfterAgent" }),
            "decision",
            "deny",
        ),
        (
            "cursor",
            json!({ "workspace_roots": [cwd], "status": "completed", "loop_count": 0 }),
            "followup_message",
            "",
        ),
    ];
    for (agent, payload, key, value) in cases {
        let output = rasp(dir.path(), &["hook", agent, "stop"], &payload.to_string());
        assert_eq!(output.status.code(), Some(0), "{agent}");
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        if value.is_empty() {
            assert!(
                v[key].as_str().unwrap().contains("data.json:"),
                "{agent}: {v}"
            );
        } else {
            assert_eq!(v[key], value, "{agent}: {v}");
        }
    }
    let looping = [
        ("codex", json!({ "cwd": cwd, "stop_hook_active": true })),
        ("qwen", json!({ "cwd": cwd, "stop_hook_active": true })),
        (
            "cursor",
            json!({ "workspace_roots": [cwd], "loop_count": 1 }),
        ),
    ];
    for (agent, payload) in looping {
        let output = rasp(dir.path(), &["hook", agent, "stop"], &payload.to_string());
        assert!(output.stdout.is_empty(), "{agent} loops");
    }
    let output = rasp(
        dir.path(),
        &["hook", "cline", "stop"],
        &json!({ "workspaceRoots": [cwd], "hookName": "TaskComplete" }).to_string(),
    );
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        v["contextModification"]
            .as_str()
            .unwrap()
            .contains("data.json:"),
        "{v}"
    );
}

#[test]
fn agent_session_start_injects_context() {
    let dir = git_repo();
    std::fs::write(dir.path().join("Cargo.toml"), "[workspace]\n").unwrap();
    let payload = json!({ "cwd": dir.path(), "source": "startup" }).to_string();
    for (agent, pointer) in [
        ("codex", "/hookSpecificOutput/additionalContext"),
        ("gemini", "/hookSpecificOutput/additionalContext"),
        ("qwen", "/hookSpecificOutput/additionalContext"),
        ("cursor", "/additional_context"),
        ("copilot", "/additionalContext"),
        ("cline", "/contextModification"),
    ] {
        let output = rasp(dir.path(), &["hook", agent, "session-start"], &payload);
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        let context = v
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(context.contains("package managers: cargo"), "{agent}: {v}");
    }
}

#[test]
fn clean_edit_is_silent_for_every_agent() {
    let dir = git_repo();
    std::fs::write(dir.path().join("data.json"), "{}\n").unwrap();
    for agent in [
        "claude", "codex", "cursor", "gemini", "windsurf", "copilot", "qwen",
    ] {
        let payload = fixture(&format!("{agent}-post-tool"), dir.path());
        let output = rasp(dir.path(), &["hook", agent, "post-tool"], &payload);
        assert_eq!(output.status.code(), Some(0), "{agent}");
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{agent}: {}",
            text(&output.stdout)
        );
    }
}

#[test]
fn init_agents_all_writes_every_agent_config() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join(".zed")).unwrap();
    std::fs::write(
        dir.path().join(".zed/settings.json"),
        "// zed settings\n{ \"theme\": \"One Dark\", }\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join(".codex")).unwrap();
    std::fs::write(dir.path().join(".codex/config.toml"), "model = \"gpt-5\"\n").unwrap();
    let output = rasp(dir.path(), &["init", "--agents=all"], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let read = |path: &str| -> Value {
        json5::from_str(&std::fs::read_to_string(dir.path().join(path)).unwrap()).unwrap()
    };
    let server = json!({ "command": "rasp", "args": ["mcp"] });
    assert_eq!(
        read(".codex/hooks.json")["hooks"]["PostToolUse"][0]["matcher"],
        "apply_patch|Edit|Write",
        "codex"
    );
    let codex = std::fs::read_to_string(dir.path().join(".codex/config.toml")).unwrap();
    assert!(codex.starts_with("model = \"gpt-5\"\n"), "{codex}");
    assert!(
        codex.contains("[mcp_servers.rasp]\ncommand = \"rasp\"\nargs = [\"mcp\"]"),
        "{codex}"
    );
    let cursor = read(".cursor/hooks.json");
    assert_eq!(cursor["version"], 1, "{cursor}");
    assert_eq!(
        cursor["hooks"]["afterFileEdit"][0]["command"], "rasp hook cursor post-tool",
        "{cursor}"
    );
    assert_eq!(
        read(".cursor/mcp.json")["mcpServers"]["rasp"],
        server,
        "cursor mcp"
    );
    let gemini = read(".gemini/settings.json");
    assert_eq!(
        gemini["hooks"]["AfterTool"][0]["matcher"], "write_file|replace",
        "{gemini}"
    );
    assert_eq!(
        gemini["hooks"]["AfterAgent"][0]["hooks"][0]["command"], "rasp hook gemini stop",
        "{gemini}"
    );
    assert_eq!(gemini["mcpServers"]["rasp"], server, "{gemini}");
    assert_eq!(
        read(".windsurf/hooks.json")["hooks"]["post_write_code"][0]["show_output"],
        true,
        "windsurf"
    );
    let script = dir.path().join(".clinerules/hooks/PostToolUse");
    assert_eq!(
        std::fs::read_to_string(&script).unwrap(),
        "#!/bin/sh\nexec rasp hook cline post-tool\n",
        "cline"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".clinerules/hooks/PostToolUse.ps1")).unwrap(),
        "rasp hook cline post-tool\nexit $LASTEXITCODE\n",
        "cline on windows"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            std::fs::metadata(&script).unwrap().permissions().mode() & 0o111,
            0o111,
            "executable"
        );
    }
    for folder in [".agents", ".claude", ".cline", ".opencode", ".qwen"] {
        for skill in [
            "rasp/SKILL.md",
            "rasp-config/SKILL.md",
            "rasp-config/references/settings.md",
            "rasp-migrate/SKILL.md",
            "rasp-migrate/references/tools.md",
            "rasp-setup/SKILL.md",
        ] {
            let file = format!("{folder}/skills/{skill}");
            assert!(dir.path().join(&file).is_file(), "{file}");
            assert_eq!(text(&output.stdout).matches(&file).count(), 1, "{file}");
        }
    }
    let zed = read(".zed/settings.json");
    assert_eq!(zed["theme"], "One Dark", "kept zed key");
    assert!(
        std::fs::read_to_string(dir.path().join(".zed/settings.json"))
            .unwrap()
            .starts_with("// zed settings\n"),
        "kept zed comment"
    );
    assert_eq!(zed["context_servers"]["rasp"], server, "{zed}");
    let copilot = read(".github/hooks/rasp.json");
    assert_eq!(
        copilot["hooks"]["agentStop"][0]["bash"], "rasp hook copilot stop",
        "{copilot}"
    );
    assert_eq!(
        read(".mcp.json")["mcpServers"]["rasp"],
        server,
        "claude and copilot mcp"
    );
    let again = rasp(dir.path(), &["init", "--agents=all"], "");
    assert!(
        text(&again.stdout).contains("already configured"),
        "{}",
        text(&again.stdout)
    );
}

#[test]
fn init_agents_list_writes_only_named_agents() {
    let dir = git_repo();
    let output = rasp(dir.path(), &["init", "--agents", "cursor,gemini"], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(dir.path().join(".cursor/hooks.json").is_file(), "cursor");
    assert!(dir.path().join(".gemini/settings.json").is_file(), "gemini");
    assert!(!dir.path().join(".claude").exists(), "no claude");
}

#[test]
fn mcp_server_serves_resources_and_prompts_over_stdio() {
    let dir = git_repo();
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[rules]\nno-em-dash = \"error\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("bad.json"), "{\n").unwrap();
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/read", "params": { "uri": "rasp://config" } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "prompts/get", "params": { "name": "fix-findings" } }),
    ]
    .map(|m| m.to_string())
    .join("\n");
    let output = rasp(dir.path(), &["mcp"], &input);
    let replies: Vec<Value> = output
        .stdout
        .as_slice()
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert_eq!(
        replies[0]["result"]["contents"][0]["text"], "[rules]\nno-em-dash = \"error\"\n",
        "config"
    );
    let prompt = replies[1]["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(prompt.contains("bad.json:"), "{prompt}");
}

#[test]
fn the_prompt_for_findings_names_what_it_looked_at() {
    let asked = |dir: &Path, arguments: Value| {
        std::fs::write(dir.join("a.py"), "import os\n").unwrap();
        let request = json!({
            "jsonrpc": "2.0", "id": 1, "method": "prompts/get",
            "params": { "name": "fix-findings", "arguments": arguments }
        });
        talk(dir, &[request])[0]["result"]["messages"][0]["content"]["text"].to_string()
    };
    let dir = tempfile::tempdir().unwrap();
    assert!(asked(dir.path(), json!({})).contains("no errors in the project."));
    let named = asked(dir.path(), json!({ "paths": "a.py" }));
    assert!(named.contains("no errors in the named paths."), "{named}");
    let repository = git_repo();
    let told = asked(repository.path(), json!({}));
    assert!(told.contains("changed since HEAD"), "{told}");
    assert!(told.contains("It does not lint"), "{told}");
}

#[test]
fn init_agents_writes_files_rasp_fmt_leaves_alone() {
    let repo = git_repo();
    std::fs::write(repo.path().join(".prettierrc"), "{ \"useTabs\": true }\n").unwrap();
    let out = rasp(
        repo.path(),
        &["init", "--agents", "claude", "cursor", "gemini"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let mcp = std::fs::read_to_string(repo.path().join(".mcp.json")).unwrap();
    assert!(mcp.contains("\t\"mcpServers\""), "{mcp}");
    assert!(mcp.contains("\"args\": [\"mcp\"]"), "{mcp}");
    let check = rasp(
        repo.path(),
        &[
            "fmt",
            "--check",
            ".mcp.json",
            ".claude/settings.json",
            ".cursor/mcp.json",
            ".cursor/hooks.json",
            ".gemini/settings.json",
        ],
        "",
    );
    assert_eq!(
        check.status.code(),
        Some(0),
        "{}{}",
        text(&check.stdout),
        text(&check.stderr)
    );
}

#[test]
fn mcp_server_lists_capabilities_explains_rules_and_reports_bad_requests() {
    let dir = git_repo();
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/templates/list" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "prompts/list" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "explain", "arguments": { "rule": "no-em-dash" } } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "explain", "arguments": { "rule": "nope" } } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "bogus/method" }).to_string(),
        "not json".to_owned(),
        json!({ "jsonrpc": "2.0", "id": 8, "method": "resources/read", "params": {} }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 9, "method": "prompts/get", "params": { "name": "nope" } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": { "name": "nope", "arguments": {} } }).to_string(),
    ]
    .join("\n");
    let output = rasp(dir.path(), &["mcp"], &input);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let replies: Vec<Value> = output
        .stdout
        .as_slice()
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert_eq!(replies.len(), 10, "{replies:#?}");
    let reply = |id: u32| replies.iter().find(|reply| reply["id"] == id).unwrap();
    let uris: Vec<&str> = reply(1)["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert!(
        uris.contains(&"rasp://rules") && uris.contains(&"rasp://config"),
        "{uris:?}"
    );
    assert_eq!(
        reply(2)["result"]["resourceTemplates"][0]["uriTemplate"],
        "rasp://rules/{id}"
    );
    let prompts: Vec<&str> = reply(3)["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(prompts, ["fix-findings", "explain-rule", "setup-rasp"]);
    let explained = &reply(4)["result"];
    assert_eq!(
        explained["structuredContent"]["id"], "no-em-dash",
        "{explained}"
    );
    assert_eq!(
        explained["structuredContent"]["fixable"], true,
        "{explained}"
    );
    assert_eq!(reply(5)["result"]["isError"], true);
    assert!(
        reply(5)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown rule `nope`"),
        "{}",
        reply(5)
    );
    let mut errors: Vec<(Value, i64)> = replies
        .iter()
        .filter_map(|r| Some((r["id"].clone(), r["error"]["code"].as_i64()?)))
        .collect();
    errors.sort_by_key(|(id, _)| id.as_u64());
    assert_eq!(
        errors,
        [
            (Value::Null, -32700),
            (json!(6), -32601),
            (json!(8), -32602),
            (json!(9), -32602),
            (json!(10), -32602),
        ],
        "{replies:#?}"
    );
    assert!(
        reply(9)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("available: fix-findings, explain-rule, setup-rasp"),
        "{}",
        reply(9)
    );
}

fn assert_lines_survive(before: &str, after: &str) {
    let mut kept = after.lines();
    for line in before.lines() {
        let start = line.trim_end_matches(',');
        assert!(
            kept.any(|candidate| candidate.starts_with(start)),
            "lost {line:?} in:\n{after}"
        );
    }
}

#[test]
fn init_agents_keeps_comments_and_layout_of_existing_settings() {
    let cases = [
        (
            "zed",
            ".zed/settings.json",
            "/context_servers/rasp/command",
            "// Team settings, ask first\n{\n  // the linter is slow\n  \"format_on_save\": \"off\",\n  \"tab_size\": 2, // two spaces\n}\n",
        ),
        (
            "copilot",
            ".mcp.json",
            "/mcpServers/rasp/command",
            "{\n    // local tools\n    \"mcpServers\": {\n        \"db\": { \"command\": \"db-mcp\" }, /* read only */\n    }\n}\n",
        ),
        (
            "gemini",
            ".gemini/settings.json",
            "/mcpServers/rasp/command",
            "{\n\t/* theme */\n\t\"theme\": \"dark\",\n\n\t\"hooks\": {\n\t\t\"AfterTool\": [\n\t\t\t// ours\n\t\t\t{ \"matcher\": \"shell\", \"hooks\": [] }\n\t\t]\n\t}\n}\n",
        ),
        (
            "cursor",
            ".cursor/mcp.json",
            "/mcpServers/rasp/command",
            "{\r\n  // windows line endings\r\n  \"theme\": \"dark\"\r\n}\r\n",
        ),
    ];
    for (agent, file, command, before) in cases {
        let dir = git_repo();
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, before).unwrap();
        let first = rasp(dir.path(), &["init", "--agents", agent], "");
        assert_eq!(first.status.code(), Some(0), "{}", text(&first.stderr));
        let after = std::fs::read_to_string(&path).unwrap();
        assert_lines_survive(before, &after);
        let settings: Value = json5::from_str(&after).unwrap();
        assert_eq!(
            settings.pointer(command),
            Some(&json!("rasp")),
            "{file}:\n{after}"
        );
        let second = rasp(dir.path(), &["init", "--agents", agent], "");
        assert_eq!(second.status.code(), Some(0), "{}", text(&second.stderr));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after, "{file}");
    }
}

const AGENTS: [&str; 10] = [
    "claude", "codex", "cursor", "gemini", "windsurf", "cline", "zed", "copilot", "opencode",
    "qwen",
];

const EXISTING: [(&str, &str); 12] = [
    (
        ".opencode/opencode.jsonc",
        "{\n  // which model we use\n  \"model\": \"m\",\n  \"mcp\": {\n    \"servers\": { \"db\": { \"type\": \"local\", \"command\": [\"db-mcp\"] } }\n  }\n}\n",
    ),
    (
        ".qwen/settings.json",
        "{\n  \"hooks\": {\n    \"PostToolUse\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"other\" }] }]\n  }\n}\n",
    ),
    (
        ".claude/settings.json",
        "{\n  \"model\": \"keep\",\n  \"hooks\": {\n    \"Stop\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"other\" }] }]\n  }\n}\n",
    ),
    (
        ".mcp.json",
        "{\n  \"mcpServers\": {\n    \"db\": { \"command\": \"db-mcp\" }\n  }\n}\n",
    ),
    (
        ".codex/hooks.json",
        "{\n  \"hooks\": {\n    \"Stop\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"other\" }] }]\n  },\n  \"note\": 1\n}\n",
    ),
    (
        ".codex/config.toml",
        "# team model\nmodel = \"m\"\n\n[mcp_servers.db]\ncommand = \"db-mcp\"\n",
    ),
    (
        ".cursor/hooks.json",
        "{\n  \"version\": 1,\n  \"hooks\": {\n    \"stop\": [{ \"command\": \"other\" }]\n  }\n}\n",
    ),
    (
        ".cursor/mcp.json",
        "{\r\n  // windows line endings\r\n  \"theme\": \"dark\"\r\n}\r\n",
    ),
    (
        ".gemini/settings.json",
        "{\n\t/* theme */\n\t\"theme\": \"dark\"\n}\n",
    ),
    (".windsurf/hooks.json", "{\n  \"note\": \"ours\"\n}\n"),
    (
        ".zed/settings.json",
        "// Team settings\n{\n  // slow\n  \"format_on_save\": \"off\",\n  \"tab_size\": 2, // two spaces\n}\n",
    ),
    (
        ".github/hooks/rasp.json",
        "{\n  \"version\": 1,\n  \"note\": \"ours\"\n}\n",
    ),
];

fn write_all(root: &Path, files: &[(&str, &str)]) {
    for (file, content) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

fn tree(root: &Path) -> std::collections::BTreeMap<String, String> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") {
                continue;
            }
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                folders.push(path);
                drop(found.insert(name, "folder".to_owned()));
            } else {
                drop(found.insert(name, std::fs::read_to_string(path).unwrap()));
            }
        }
    }
    found
}

fn init(root: &Path, args: &[&str]) -> String {
    init_with(root, args, 0)
}

fn init_with(root: &Path, args: &[&str], code: i32) -> String {
    let output = rasp(root, &[&["init", "--agents"], args].concat(), "");
    assert_eq!(output.status.code(), Some(code), "{}", text(&output.stderr));
    text(&output.stdout)
}

#[test]
fn undo_leaves_an_empty_project_empty() {
    for agent in AGENTS {
        let dir = git_repo();
        drop(init(dir.path(), &[agent]));
        assert!(!tree(dir.path()).is_empty(), "{agent}");
        drop(init(dir.path(), &[agent, "--undo"]));
        assert_eq!(
            tree(dir.path()),
            std::collections::BTreeMap::new(),
            "{agent}"
        );
        let again = init(dir.path(), &[agent, "--undo"]);
        assert!(again.contains("nothing changed"), "{again}");
    }
}

#[test]
fn undo_for_one_agent_keeps_what_another_uses() {
    let dir = git_repo();
    drop(init(dir.path(), &["codex"]));
    let codex = tree(dir.path());
    drop(init(dir.path(), &["cursor"]));
    let printed = init(dir.path(), &["cursor", "--undo"]);
    assert!(
        printed.contains(".agents/skills/rasp/SKILL.md: kept, because another agent uses it"),
        "{printed}"
    );
    assert_eq!(tree(dir.path()), codex, "codex keeps its settings");
    drop(init(dir.path(), &["codex", "--undo"]));
    assert_eq!(tree(dir.path()), std::collections::BTreeMap::new(), "gone");
}

#[test]
fn copilot_and_claude_share_one_server_entry() {
    let dir = git_repo();
    drop(init(dir.path(), &["claude"]));
    let claude = tree(dir.path());
    drop(init(dir.path(), &["copilot"]));
    assert_eq!(
        tree(dir.path())[".mcp.json"],
        claude[".mcp.json"],
        "added once"
    );
    let printed = init(dir.path(), &["copilot", "--undo"]);
    assert!(
        printed.contains(".mcp.json: kept, because another agent uses it"),
        "{printed}"
    );
    assert_eq!(tree(dir.path()), claude, "claude keeps its settings");
}

#[cfg(windows)]
#[test]
fn cline_script_for_windows_passes_the_edit_to_rasp() {
    let dir = git_repo();
    drop(init(dir.path(), &["cline"]));
    let file = "na\u{ef}ve.json";
    std::fs::write(dir.path().join(file), "{\"a\": ").unwrap();
    let payload = json!({
        "hookName": "PostToolUse",
        "workspaceRoots": [dir.path()],
        "postToolUse": { "toolName": "write_to_file", "parameters": { "path": file } }
    });
    let bin = Path::new(env!("CARGO_BIN_EXE_rasp")).parent().unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin.to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(".clinerules/hooks/PostToolUse.ps1")
        .current_dir(dir.path())
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        reply["contextModification"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{file}:")),
        "{reply}"
    );
}

#[test]
fn undo_restores_existing_settings() {
    let dir = git_repo();
    write_all(dir.path(), &EXISTING);
    let before = tree(dir.path());
    drop(init(dir.path(), &["all"]));
    let during = tree(dir.path());
    for (file, content) in EXISTING {
        assert_ne!(during[file], content, "{file}");
    }
    let again = init(dir.path(), &["all"]);
    assert!(again.contains("already configured"), "{again}");
    drop(init(dir.path(), &["--undo"]));
    assert_eq!(tree(dir.path()), before);
}

#[test]
fn undo_keeps_hooks_and_servers_the_user_changed() {
    let dir = git_repo();
    drop(init(dir.path(), &["claude"]));
    let settings = dir.path().join(".claude/settings.json");
    let hooks = std::fs::read_to_string(&settings).unwrap().replacen(
        "\"hooks\": [",
        "\"hooks\": [{ \"type\": \"command\", \"command\": \"mine\" },",
        1,
    );
    std::fs::write(&settings, hooks).unwrap();
    let server =
        "{ \"mcpServers\": { \"rasp\": { \"command\": \"/opt/rasp\", \"args\": [\"mcp\"] } } }\n";
    std::fs::write(dir.path().join(".mcp.json"), server).unwrap();
    let skill = dir.path().join(".claude/skills/rasp/SKILL.md");
    std::fs::write(&skill, "my own notes\n").unwrap();
    let printed = init(dir.path(), &["claude", "--undo"]);
    assert!(printed.contains("SKILL.md: kept"), "{printed}");
    let left = std::fs::read_to_string(&settings).unwrap();
    assert!(left.contains("mine") && !left.contains("rasp"), "{left}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".mcp.json")).unwrap(),
        server
    );
    assert_eq!(std::fs::read_to_string(skill).unwrap(), "my own notes\n");
}

#[test]
fn the_skills_of_an_older_release_are_brought_up_to_date_and_can_be_undone() {
    const OLD: [(&str, &str); 13] = [
        (
            "rasp/SKILL.md",
            include_str!("fixtures/agents/skill-0.1.5.md"),
        ),
        (
            "rasp/SKILL.md",
            include_str!("fixtures/agents/skill-0.1.6.md"),
        ),
        (
            "rasp/SKILL.md",
            include_str!("fixtures/agents/skill-0.1.7.md"),
        ),
        (
            "rasp-config/SKILL.md",
            include_str!("fixtures/agents/skill-config-0.1.6.md"),
        ),
        (
            "rasp-setup/SKILL.md",
            include_str!("fixtures/agents/skill-setup-0.1.6.md"),
        ),
        (
            "rasp-config/SKILL.md",
            include_str!("fixtures/agents/skill-config-0.1.7.md"),
        ),
        (
            "rasp-setup/SKILL.md",
            include_str!("fixtures/agents/skill-setup-0.1.7.md"),
        ),
        (
            "rasp/SKILL.md",
            include_str!("fixtures/agents/skill-0.1.10.md"),
        ),
        (
            "rasp-config/SKILL.md",
            include_str!("fixtures/agents/skill-config-0.1.10.md"),
        ),
        (
            "rasp-config/references/settings.md",
            include_str!("fixtures/agents/skill-config-settings-0.1.10.md"),
        ),
        (
            "rasp-migrate/SKILL.md",
            include_str!("fixtures/agents/skill-migrate-0.1.10.md"),
        ),
        (
            "rasp-migrate/references/tools.md",
            include_str!("fixtures/agents/skill-migrate-tools-0.1.10.md"),
        ),
        (
            "rasp-setup/SKILL.md",
            include_str!("fixtures/agents/skill-setup-0.1.10.md"),
        ),
    ];
    for (name, old) in OLD {
        let dir = git_repo();
        let file = format!(".claude/skills/{name}");
        let skill = dir.path().join(&file);
        drop(init(dir.path(), &["claude"]));
        let current = std::fs::read_to_string(&skill).unwrap();
        assert_ne!(current, old, "{file}");
        for old in [
            old.replace("\r\n", "\n"),
            old.replace("\r\n", "\n").replace('\n', "\r\n"),
        ] {
            std::fs::write(&skill, &old).unwrap();
            let printed = init(dir.path(), &["claude"]);
            assert!(printed.contains(&format!("{file}: updated")), "{printed}");
            assert_eq!(std::fs::read_to_string(&skill).unwrap(), current);
            std::fs::write(&skill, &old).unwrap();
            let printed = init(dir.path(), &["claude", "--undo"]);
            assert!(printed.contains(&format!("{file}: removed")), "{printed}");
            assert!(!skill.exists(), "{printed}");
            drop(init(dir.path(), &["claude"]));
        }
        std::fs::write(&skill, "my own notes\n").unwrap();
        let printed = init(dir.path(), &["claude"]);
        assert!(printed.contains(&format!("{file}: kept")), "{printed}");
        assert!(!printed.contains("already configured"), "{printed}");
        assert_eq!(std::fs::read_to_string(&skill).unwrap(), "my own notes\n");
    }
}

#[test]
fn a_broken_config_stops_before_anything_is_written() {
    for (agent, file, broken) in [
        ("claude", ".mcp.json", "{ \"mcpServers\": {\n"),
        ("claude", ".claude/settings.json", "{ \"a\": 1 \"b\": 2 }\n"),
        ("codex", ".codex/config.toml", "model = \n"),
        ("cursor", ".cursor/mcp.json", "[]\n"),
        ("gemini", ".gemini/settings.json", "{ \"hooks\": [] }\n"),
        (
            "windsurf",
            ".windsurf/hooks.json",
            "{ \"hooks\": { \"post_write_code\": {} } }\n",
        ),
        ("zed", ".zed/settings.json", "{ \"context_servers\": 1 }\n"),
        ("copilot", ".mcp.json", "{ \"mcpServers\": \n"),
    ] {
        let dir = git_repo();
        write_all(dir.path(), &[(file, broken)]);
        let before = tree(dir.path());
        let output = rasp(dir.path(), &["init", "--agents", agent], "");
        assert_ne!(output.status.code(), Some(0), "{agent}");
        assert!(
            text(&output.stderr).contains(file),
            "{}",
            text(&output.stderr)
        );
        assert_eq!(tree(dir.path()), before, "{agent}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_never_followed() {
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("mcp.json"), "{}\n").unwrap();
    let dir = git_repo();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".cursor")).unwrap();
    let output = rasp(dir.path(), &["init", "--agents", "cursor"], "");
    assert_ne!(output.status.code(), Some(0), "followed the link");
    assert!(
        text(&output.stderr).contains("outside the project"),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(tree(outside.path()).len(), 1, "wrote outside");
    assert_eq!(
        std::fs::read_to_string(outside.path().join("mcp.json")).unwrap(),
        "{}\n"
    );
}

#[cfg(unix)]
#[test]
fn undo_keeps_a_settings_file_that_is_a_link() {
    let dir = git_repo();
    write_all(dir.path(), &[("shared/mcp.json", "{}\n")]);
    std::os::unix::fs::symlink("shared/mcp.json", dir.path().join(".mcp.json")).unwrap();
    drop(init(dir.path(), &["claude"]));
    let shared = dir.path().join("shared/mcp.json");
    assert!(std::fs::read_to_string(&shared).unwrap().contains("rasp"));
    drop(init(dir.path(), &["claude", "--undo"]));
    assert!(dir.path().join(".mcp.json").is_symlink());
    assert_eq!(std::fs::read_to_string(&shared).unwrap(), "{}\n");
}

#[test]
fn opencode_settings_go_into_the_file_the_project_has() {
    for file in [
        "opencode.json",
        "opencode.jsonc",
        ".opencode/opencode.json",
        ".opencode/opencode.jsonc",
    ] {
        let dir = git_repo();
        let before = "{\n  // ours\n  \"model\": \"m\"\n}\n";
        write_all(dir.path(), &[(file, before)]);
        drop(init(dir.path(), &[]));
        let after = std::fs::read_to_string(dir.path().join(file)).unwrap();
        assert!(after.contains("// ours"), "{file}: {after}");
        assert!(
            after.contains("\"command\": [\"rasp\", \"mcp\"]"),
            "{file}: {after}"
        );
        let configs = tree(dir.path())
            .into_keys()
            .filter(|path| path.contains("opencode.json"))
            .count();
        assert_eq!(configs, 1, "{file}");
        drop(init(dir.path(), &["--undo"]));
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            before
        );
    }
}

#[test]
fn init_agents_leaves_a_settings_file_that_repeats_a_key_as_it_was() {
    let dir = git_repo();
    let path = dir.path().join(".cursor/mcp.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "{\n  // old\n  \"mcpServers\": {},\n  \"mcpServers\": { \"db\": { \"command\": \"db-mcp\" } }\n}\n";
    std::fs::write(&path, before).unwrap();
    let output = rasp(dir.path(), &["init", "--agents", "cursor"], "");
    let stderr = text(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("more than once"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let output = rasp(dir.path(), &["init", "--agents", "cursor", "--undo"], "");
    let stderr = text(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("more than once"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    let unrelated = "{\n  \"note\": 1,\n  \"note\": 2\n}\n";
    std::fs::write(&path, unrelated).unwrap();
    drop(init(dir.path(), &["cursor"]));
    drop(init(dir.path(), &["cursor", "--undo"]));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), unrelated);
}

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";

const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";

fn stateless(id: u32, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({ VERSION: "2026-07-28", CAPABILITIES: {} });
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn talk(dir: &Path, messages: &[Value]) -> Vec<Value> {
    let lines: Vec<String> = messages.iter().map(Value::to_string).collect();
    let output = rasp(dir, &["mcp"], &(lines.join("\n") + "\n"));
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn mcp_handshake_answers_with_the_version_the_client_asked_for() {
    let dir = git_repo();
    for (asked, answered) in [
        ("2025-11-25", "2025-11-25"),
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2024-11-05"),
        ("2026-07-28", "2025-11-25"),
        ("1.0", "2025-11-25"),
    ] {
        let replies = talk(
            dir.path(),
            &[
                json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": asked, "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            ],
        );
        assert_eq!(replies.len(), 2, "{replies:?}");
        assert_eq!(replies[0]["result"]["protocolVersion"], answered, "{asked}");
        assert!(replies[1]["result"]["tools"].is_array(), "{asked}");
        assert!(replies[1]["result"].get("resultType").is_none(), "{asked}");
    }
}

#[test]
fn mcp_answers_stateless_requests_without_a_handshake() {
    let dir = git_repo();
    std::fs::write(dir.path().join("bad.json"), "{\n").unwrap();
    let replies = talk(
        dir.path(),
        &[
            stateless(1, "server/discover", json!({})),
            stateless(2, "tools/list", json!({})),
            stateless(3, "prompts/list", json!({})),
            stateless(4, "resources/list", json!({})),
            stateless(5, "resources/templates/list", json!({})),
            stateless(6, "resources/read", json!({ "uri": "rasp://skill" })),
            stateless(7, "resources/read", json!({ "uri": "rasp://nothing" })),
            stateless(8, "ping", json!({})),
            stateless(
                9,
                "tools/call",
                json!({ "name": "check", "arguments": { "paths": ["bad.json"] } }),
            ),
        ],
    );
    let reply = |id: u32| replies.iter().find(|reply| reply["id"] == id).unwrap();
    assert_eq!(replies.len(), 9, "{replies:?}");
    assert_eq!(
        reply(1)["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    assert!(reply(1)["result"]["capabilities"]["tools"].is_object());
    for id in 1..=5 {
        let result = &reply(id)["result"];
        assert_eq!(result["cacheScope"], "public", "{result}");
        assert!(result["ttlMs"].as_u64().unwrap() > 0, "{result}");
    }
    assert_eq!(reply(6)["result"]["cacheScope"], "private");
    assert_eq!(reply(6)["result"]["ttlMs"], 0);
    assert_eq!(reply(7)["error"]["code"], -32602);
    assert_eq!(reply(8)["error"]["code"], -32601);
    assert_eq!(reply(9)["result"]["structuredContent"]["errors"], 1);
    for id in [1, 2, 3, 4, 5, 6, 9] {
        let result = &reply(id)["result"];
        assert_eq!(result["resultType"], "complete", "{result}");
        assert_eq!(
            result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "rasp",
            "{result}"
        );
    }
}

#[test]
fn mcp_names_the_supported_version_when_it_refuses_a_request() {
    let dir = git_repo();
    let replies = talk(
        dir.path(),
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": { "_meta": { VERSION: "2030-01-01", CAPABILITIES: {} } } }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": { "_meta": { VERSION: "2026-07-28" } } }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "server/discover" }),
        ],
    );
    assert_eq!(
        replies[0]["error"],
        json!({
            "code": -32022,
            "message": "Unsupported protocol version",
            "data": { "supported": ["2026-07-28"], "requested": "2030-01-01" }
        })
    );
    assert_eq!(replies[1]["error"]["code"], -32602, "{}", replies[1]);
    assert_eq!(replies[2]["error"]["code"], -32602, "{}", replies[2]);
}

#[test]
fn mcp_survives_bad_input() {
    let dir = git_repo();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"not json\n\xff\xfe\n\n   \r\n[]\n{\"id\":1}\n{}\n3\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"nope\"}\r\n[{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"ping\"}]\n{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"check\",\"arguments\":[]}}\n{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"ping\"}",
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let replies: Vec<Value> = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut codes: Vec<i64> = replies
        .iter()
        .filter_map(|reply| reply["error"]["code"].as_i64())
        .collect();
    codes.sort_unstable();
    assert_eq!(
        codes,
        [-32700, -32700, -32602, -32601, -32600, -32600],
        "{replies:?}"
    );
    let batch = replies.iter().find_map(Value::as_array).unwrap();
    assert_eq!(batch.len(), 2, "{batch:?}");
    assert!(
        replies
            .iter()
            .any(|reply| reply["id"] == 6 && reply["result"] == json!({})),
        "{replies:?}"
    );
}

#[test]
fn mcp_keeps_answering_during_a_call_and_drops_a_cancelled_one() {
    let dir = git_repo();
    for number in 0..3000 {
        std::fs::write(
            dir.path().join(format!("file{number}.json")),
            "{ \"a\": 1 }\n".repeat(20),
        )
        .unwrap();
    }
    let call = |id: u32, name: &str, arguments: Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
    let ids = |replies: &[Value]| -> Vec<u64> {
        replies
            .iter()
            .map(|reply| reply["id"].as_u64().unwrap())
            .collect()
    };
    let both = talk(
        dir.path(),
        &[
            call(1, "check", json!({})),
            call(2, "explain", json!({ "rule": "no-em-dash" })),
        ],
    );
    assert_eq!(ids(&both), [2, 1]);
    let left = talk(
        dir.path(),
        &[
            call(1, "check", json!({})),
            json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1, "reason": "test" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": "unknown" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/cancelled" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        ],
    );
    assert_eq!(ids(&left), [2]);
}

#[test]
fn calls_that_are_sent_together_see_the_files_in_the_order_of_the_calls() {
    for _ in 0..5 {
        let dir = git_repo();
        for number in 0..200 {
            let untidy = "{\"a\":1}  \n\n\n";
            std::fs::write(dir.path().join(format!("file{number}.json")), untidy).unwrap();
        }
        let call = |id: u32, name: &str, arguments: Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
        let replies = talk(
            dir.path(),
            &[
                call(1, "check", json!({})),
                call(2, "format", json!({})),
                call(3, "check", json!({})),
                call(4, "format", json!({ "dry_run": true })),
            ],
        );
        let told = |id: u32| {
            let reply = replies.iter().find(|reply| reply["id"] == id).unwrap();
            &reply["result"]["structuredContent"]
        };
        assert_eq!(told(1)["warnings"], 400, "{}", told(1));
        assert_eq!(told(2)["omitted"], 150, "{}", told(2));
        assert_eq!(told(3)["warnings"], 0, "{}", told(3));
        assert_eq!(told(4)["files"], json!([]), "{}", told(4));
    }
}

#[test]
fn a_call_that_is_cancelled_while_it_waits_writes_nothing() {
    for (name, arguments) in [
        ("lint", json!({ "fix": true })),
        ("format", json!({})),
        ("fix", json!({})),
        ("spell", json!({ "fix": true })),
    ] {
        let dir = git_repo();
        for number in 0..3000 {
            std::fs::write(
                dir.path().join(format!("file{number}.json")),
                "{ \"a\": 1 }\n".repeat(20),
            )
            .unwrap();
        }
        let untidy = concat!("import os\n# We reci", "eve it\nx  =  1  \n");
        std::fs::write(dir.path().join("app.py"), untidy).unwrap();
        let call = |id: u32, name: &str, arguments: &Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
        let replies = talk(
            dir.path(),
            &[
                call(1, "check", &json!({})),
                call(2, name, &arguments),
                json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } }),
            ],
        );
        assert_eq!(replies.len(), 1, "{name}: {replies:?}");
        assert_eq!(replies[0]["id"], 1, "{name}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("app.py")).unwrap(),
            untidy,
            "{name}"
        );
    }
}

#[test]
fn mcp_works_in_a_folder_without_git_or_rasp_toml() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bad.json"), "{\n").unwrap();
    let replies = talk(
        dir.path(),
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "check", "arguments": {} } }),
        ],
    );
    assert_eq!(replies[0]["result"]["structuredContent"]["errors"], 1);
}

fn call_tool(dir: &Path, name: &str, arguments: &Value) -> Value {
    let mut replies = talk(
        dir,
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
        ],
    );
    replies.remove(0)["result"].take()
}

fn untidy_repo() -> tempfile::TempDir {
    let dir = git_repo();
    write_files(
        dir.path(),
        &[
            (
                "package.json",
                "{ \"name\": \"demo\", \"main\": \"main.js\" }\n",
            ),
            (
                "main.js",
                "import { used } from \"./lib.js\";\nconsole.log(used);\n",
            ),
            (
                "lib.js",
                "export const used = 1;\nexport const   spare = 2;\n",
            ),
            ("app.py", "import os\nx  =  1\nprint(x)\n"),
            ("broken.ts", "const x = {\n"),
            ("notes.md", concat!("We reci", "eve the mail.\n")),
        ],
    );
    dir
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (file, content) in files {
        std::fs::write(root.join(file), content).unwrap();
    }
}

#[test]
fn mcp_lint_reports_and_fixes() {
    let dir = untidy_repo();
    let found = call_tool(dir.path(), "lint", &json!({ "paths": ["app.py"] }));
    let report = &found["structuredContent"];
    assert_eq!(report["files_checked"], 1, "{found}");
    assert_eq!(report["fixed"], 0, "{found}");
    let unused = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["rule"] == "ruff/F401")
        .unwrap();
    assert_eq!(
        (&unused["path"], &unused["line"]),
        (&json!("app.py"), &json!(1))
    );
    let fixed = call_tool(
        dir.path(),
        "lint",
        &json!({ "paths": ["app.py"], "fix": true }),
    );
    assert_eq!(fixed["structuredContent"]["errors"], 0, "{fixed}");
    assert_eq!(fixed["structuredContent"]["files_fixed"], 1, "{fixed}");
    assert_eq!(fixed["structuredContent"]["fixed"], 1, "{fixed}");
    assert_eq!(fixed["structuredContent"]["dry_run"], false, "{fixed}");
    assert!(fixed["structuredContent"].get("diff").is_none(), "{fixed}");
    let text = std::fs::read_to_string(dir.path().join("app.py")).unwrap();
    assert!(!text.contains("import os"), "{text}");
}

#[test]
fn mcp_lint_and_spell_preview_without_writing() {
    let dir = git_repo();
    write_files(
        dir.path(),
        &[
            ("app.py", "import os\nx = 1\nprint(x)\n"),
            ("web.js", "import { a as a } from \"x\";\nexport { a };\n"),
            ("Main.swift", "let abc = 1;\n"),
            ("query.sql", "SELECT a  FROM b;\n"),
            ("notes.md", concat!("We reci", "eve the mail.\n")),
        ],
    );
    std::fs::hard_link(dir.path().join("Main.swift"), dir.path().join("Twin.swift")).unwrap();
    let before = tree(dir.path());
    let edited = |diff: &str, sign: char| -> Vec<String> {
        diff.lines()
            .filter(|line| line.starts_with(sign) && !line.starts_with(&sign.to_string().repeat(3)))
            .map(str::to_owned)
            .collect()
    };
    for arguments in [
        json!({ "fix": true, "dry_run": true }),
        json!({ "dry_run": true }),
        json!({ "fix": false, "dry_run": true, "paths": ["."] }),
    ] {
        let reply = call_tool(dir.path(), "lint", &arguments);
        let report = &reply["structuredContent"];
        assert_eq!(report["dry_run"], true, "{reply}");
        assert_eq!(report["failed"], json!([]), "{reply}");
        let diff = report["diff"].as_str().unwrap();
        for header in ["a/app.py", "a/web.js", "a/query.sql"] {
            assert!(diff.contains(&format!("--- {header}\n")), "{diff}");
        }
        assert!(
            edited(diff, '-').contains(&"-import os".to_owned()),
            "{diff}"
        );
        for line in [
            "+import { a } from \"x\";",
            "+let abc = 1",
            "+SELECT a FROM b;",
        ] {
            assert!(edited(diff, '+').contains(&line.to_owned()), "{diff}");
        }
        assert!(report["fixed"].as_u64().unwrap() >= 4, "{reply}");
        let rules = report["diagnostics"].to_string();
        assert!(rules.contains("ruff/F401"), "{reply}");
        assert_eq!(tree(dir.path()), before, "a dry run wrote");
    }
    let reply = call_tool(
        dir.path(),
        "spell",
        &json!({ "fix": true, "dry_run": true }),
    );
    let report = &reply["structuredContent"];
    let diff = report["diff"].as_str().unwrap();
    assert!(diff.contains("+We receive the mail.\n"), "{reply}");
    assert_eq!(report["fixed"], 1, "{reply}");
    assert_eq!(
        report["diagnostics"].as_array().unwrap().len(),
        1,
        "{reply}"
    );
    assert_eq!(tree(dir.path()), before, "a dry run wrote");
    let written = call_tool(dir.path(), "lint", &json!({ "fix": true }));
    assert_eq!(written["structuredContent"]["dry_run"], false, "{written}");
    assert_ne!(tree(dir.path()), before, "a real run writes");
}

#[test]
fn a_tool_refuses_an_argument_it_does_not_know() {
    let dir = untidy_repo();
    let before = tree(dir.path());
    let mut replies = talk(
        dir.path(),
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })],
    );
    let listed = replies.remove(0)["result"]["tools"].take();
    let tools = listed.as_array().unwrap();
    assert!(tools.len() >= 15, "{listed}");
    let calls: Vec<Value> = tools
        .iter()
        .enumerate()
        .map(|(id, tool)| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
                "name": tool["name"], "arguments": { "fix_it_all": true }
            } })
        })
        .collect();
    let replies = talk(dir.path(), &calls);
    assert_eq!(replies.len(), tools.len());
    for reply in &replies {
        let tool = &tools[usize::try_from(reply["id"].as_u64().unwrap()).unwrap()];
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{tool}");
        assert_eq!(reply["result"]["isError"], true, "{tool}: {reply}");
        let told = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(told.contains("fix_it_all"), "{told}");
        for known in tool["inputSchema"]["properties"]
            .as_object()
            .into_iter()
            .flat_map(serde_json::Map::keys)
        {
            assert!(told.contains(known.as_str()), "{known}: {told}");
        }
    }
    let near = call_tool(
        dir.path(),
        "fix",
        &json!({ "paths": ["app.py"], "dryRun": true }),
    );
    assert_eq!(near["isError"], true, "{near}");
    assert_eq!(tree(dir.path()), before, "a refused call wrote");
}

#[test]
fn a_list_of_no_paths_never_stands_for_the_whole_project() {
    let dir = git_repo();
    let untidy = "{\"a\":1}  \n\n\n";
    std::fs::write(dir.path().join("a.json"), untidy).unwrap();
    for (paths, says) in [
        (json!([]), "`paths` is empty"),
        (json!([""]), "an entry in `paths` is empty"),
        (json!(["*.json"]), "globs are not read here"),
        (json!(["b.json"]), "relative to the project root"),
    ] {
        for name in ["check", "fix", "lint", "format", "spell", "deadcode"] {
            let reply = call_tool(dir.path(), name, &json!({ "paths": paths }));
            assert_eq!(reply["isError"], true, "{name} {paths}: {reply}");
            let told = reply["content"][0]["text"].as_str().unwrap();
            assert!(told.contains(says), "{name} {paths}: {told}");
        }
    }
    let text = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
    assert_eq!(text, untidy);
}

#[test]
fn a_tool_takes_null_for_no_arguments() {
    let dir = git_repo();
    let reply = call_tool(dir.path(), "tasks", &Value::Null);
    assert_eq!(reply["isError"], false, "{reply}");
}

#[test]
fn a_prompt_refuses_an_argument_it_does_not_know() {
    let dir = git_repo();
    let mut replies = talk(
        dir.path(),
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/list" })],
    );
    let listed = replies.remove(0)["result"]["prompts"].take();
    let prompts = listed.as_array().unwrap();
    assert!(!prompts.is_empty(), "{listed}");
    for prompt in prompts {
        let replies = talk(
            dir.path(),
            &[
                json!({ "jsonrpc": "2.0", "id": 1, "method": "prompts/get", "params": {
                "name": prompt["name"], "arguments": { "fix_it_all": "yes" }
            } }),
            ],
        );
        let told = replies[0]["error"]["message"].as_str().unwrap();
        assert!(told.contains("fix_it_all"), "{prompt}: {told}");
    }
}

#[test]
fn mcp_ci_gives_the_findings_of_a_failed_built_in_task() {
    let dir = git_repo();
    write_files(
        dir.path(),
        &[
            ("app.py", "import os\nx  =  1\nprint(x)\n"),
            ("data.json", "{\"a\": \n"),
        ],
    );
    let reply = call_tool(dir.path(), "ci", &json!({}));
    let tasks = reply["structuredContent"]["tasks"].as_array().unwrap();
    for (name, path, rule) in [
        ("check", "data.json", "json-syntax"),
        ("lint", "app.py", "ruff/F401"),
    ] {
        let task = tasks.iter().find(|task| task["id"] == name).unwrap();
        assert_eq!(task["status"], "failed", "{reply}");
        let found = task["diagnostics"].as_array().unwrap();
        assert!(
            found
                .iter()
                .any(|found| found["path"] == path && found["rule"] == rule),
            "{reply}"
        );
    }
}

#[test]
fn mcp_ci_says_how_many_failures_it_left_out() {
    let dir = git_repo();
    for number in 0..60 {
        let path = dir.path().join(format!("bad{number}.swift"));
        std::fs::write(path, "let = = (\n").unwrap();
    }
    let reply = call_tool(dir.path(), "ci", &json!({}));
    let tasks = reply["structuredContent"]["tasks"].as_array().unwrap();
    let task = tasks.iter().find(|task| task["id"] == "fmt").unwrap();
    assert_eq!(task["status"], "failed", "{task}");
    let shown = task["failed"].as_array().unwrap().len();
    assert!(shown < 60, "{task}");
    assert_eq!(task["failed_omitted"], 60 - shown, "{task}");
}

#[test]
fn a_dry_run_names_a_script_that_would_not_be_written() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    write_files(
        dir.path(),
        &[
            ("a.js", "import { a as a } from \"x\";\nexport { a };\n"),
            (
                "sub/.oxlintrc.json",
                "{ \"rules\": { \"no-useless-rename\": \"off\" } }\n",
            ),
        ],
    );
    std::fs::hard_link(dir.path().join("a.js"), dir.path().join("sub/b.js")).unwrap();
    let before = tree(dir.path());
    let reply = call_tool(dir.path(), "lint", &json!({ "dry_run": true }));
    let report = &reply["structuredContent"];
    assert_eq!(report["fixed"], 0, "{reply}");
    assert_eq!(report["diff"], "", "{reply}");
    let failed = report["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 1, "{reply}");
    assert!(failed[0]["message"].as_str().unwrap().contains("a.js"));
    assert_eq!(tree(dir.path()), before, "a dry run wrote");
}

#[cfg(unix)]
#[test]
fn a_dry_run_keeps_what_failed_before_the_fixes_were_tried() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = git_repo();
    write_files(dir.path(), &[("a.sh", "#!/bin/sh\necho hi\n")]);
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("shellcheck");
    std::fs::write(
        &tool,
        "#!/bin/sh\ncase \"$*\" in *--version*) echo 'version: 0.11.0'; exit 0 ;; esac\nif [ -z \"$RASP_PREVIEW_DIFF\" ]; then echo broken >&2; exit 3; fi\necho '{\"comments\":[]}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "lint", "arguments": { "dry_run": true }
    } });
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .env("RASP_SHELLCHECK", &tool)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    let failed = &reply["result"]["structuredContent"]["failed"];
    assert!(failed.to_string().contains("broken"), "{reply}");
}

#[test]
fn mcp_tools_name_the_files_they_could_not_write() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    write_files(
        dir.path(),
        &[
            (
                "sub/.editorconfig",
                "[*]\nindent_style = space\nindent_size = 8\n",
            ),
            ("a.js", "if (a) {\nb();   \n}\n"),
            ("c.js", "c( );   \n"),
            ("d.js", "d();   \n"),
            ("e.py", "e = \"e\"\n"),
            ("sub/ruff.toml", "format.quote-style = \"single\"\n"),
        ],
    );
    std::fs::hard_link(dir.path().join("e.py"), dir.path().join("sub/e.py")).unwrap();
    std::fs::hard_link(dir.path().join("a.js"), dir.path().join("sub/a.js")).unwrap();
    std::fs::hard_link(dir.path().join("d.js"), dir.path().join("d.min.js")).unwrap();
    write_files(
        dir.path(),
        &[(
            "rasp.toml",
            "[[overrides]]\nfiles = [\"sub/**\"]\nrules = { \"trailing-whitespace\" = \"off\" }\n",
        )],
    );
    for (tool, left, done) in [("fix", 1, 2), ("format", 3, 1)] {
        let reply = call_tool(dir.path(), tool, &json!({}));
        let report = &reply["structuredContent"];
        assert_eq!(report["failed"].as_array().unwrap().len(), left, "{reply}");
        assert!(report["failed"][0].to_string().contains("a.js"), "{reply}");
        for failed in report["failed"].as_array().unwrap() {
            let told = failed.to_string();
            assert!(told.contains("it is the same file as "), "{reply}");
        }
        assert_eq!(report["files"].as_array().unwrap().len(), done, "{reply}");
    }
}

#[test]
fn mcp_tools_answer_when_there_is_nothing_for_them_to_do() {
    let dir = git_repo();
    write_files(dir.path(), &[("data.json", "{}\n")]);
    for name in ["lint", "spell"] {
        let reply = call_tool(dir.path(), name, &json!({ "paths": ["data.json"] }));
        let report = &reply["structuredContent"];
        assert_eq!(report["errors"], 0, "{name}: {reply}");
        assert_eq!(report["diagnostics"], json!([]), "{name}: {reply}");
        assert_eq!(report["failed"], json!([]), "{name}: {reply}");
    }
    let reply = call_tool(dir.path(), "format", &json!({ "paths": ["data.json"] }));
    assert_eq!(reply["structuredContent"]["files"], json!([]), "{reply}");
    let reply = call_tool(dir.path(), "deadcode", &json!({}));
    assert_eq!(reply["structuredContent"]["unused"], json!([]), "{reply}");
}

#[test]
fn mcp_format_previews_then_writes() {
    let dir = untidy_repo();
    let read = |file: &str| std::fs::read_to_string(dir.path().join(file)).unwrap();
    let before = (read("app.py"), read("lib.js"));
    let paths = json!(["app.py", "lib.js", "broken.ts", "main.js"]);
    let preview = call_tool(
        dir.path(),
        "format",
        &json!({ "paths": paths, "dry_run": true }),
    );
    let report = &preview["structuredContent"];
    let mut files: Vec<&str> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file.as_str().unwrap())
        .collect();
    files.sort_unstable();
    assert_eq!(files, ["app.py", "lib.js"], "{preview}");
    assert_eq!(report["failed"][0]["path"], "broken.ts", "{preview}");
    let diff = report["diff"].as_str().unwrap();
    assert!(diff.contains("+x = 1\n"), "{diff}");
    assert!(diff.contains("+export const spare = 2;\n"), "{diff}");
    assert_eq!((read("app.py"), read("lib.js")), before, "dry run wrote");
    let written = call_tool(dir.path(), "format", &json!({ "paths": paths }));
    assert_eq!(written["structuredContent"]["dry_run"], false, "{written}");
    assert!(
        written["structuredContent"].get("diff").is_none(),
        "{written}"
    );
    assert!(read("app.py").contains("x = 1\n"));
    assert!(read("lib.js").contains("export const spare = 2;\n"));
    let again = call_tool(dir.path(), "format", &json!({ "paths": paths }));
    assert_eq!(again["structuredContent"]["files"], json!([]), "{again}");
}

#[test]
fn mcp_spell_and_deadcode_name_what_to_change() {
    let dir = untidy_repo();
    let spelling = call_tool(dir.path(), "spell", &json!({ "paths": ["notes.md"] }));
    let finding = &spelling["structuredContent"]["diagnostics"][0];
    assert_eq!(finding["path"], "notes.md", "{spelling}");
    assert!(finding["message"].as_str().unwrap().contains("receive"));
    drop(call_tool(
        dir.path(),
        "spell",
        &json!({ "paths": ["notes.md"], "fix": true }),
    ));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.md")).unwrap(),
        "We receive the mail.\n"
    );
    let dead = call_tool(dir.path(), "deadcode", &json!({}));
    let unused = dead["structuredContent"]["unused"].as_array().unwrap();
    assert!(
        unused
            .contains(&json!({ "path": "lib.js", "line": 2, "kind": "exports", "name": "spare" })),
        "{dead}"
    );
}

#[test]
fn mcp_answers_stay_small() {
    let dir = git_repo();
    for number in 0..300 {
        write_files(
            dir.path(),
            &[
                (format!("file{number}.json").as_str(), "{\n"),
                (
                    format!("file{number}.py").as_str(),
                    "import os\nx  =  1  \n",
                ),
            ],
        );
    }
    for (name, arguments) in [
        ("check", json!({})),
        ("lint", json!({})),
        ("format", json!({ "dry_run": true })),
        ("fix", json!({ "dry_run": true })),
        ("deadcode", json!({})),
    ] {
        let reply = call_tool(dir.path(), name, &arguments);
        let report = &reply["structuredContent"];
        assert!(report["omitted"].as_u64().unwrap() > 0, "{name}: {report}");
        assert!(
            report.to_string().len() < 50_000,
            "{name}: {}",
            report.to_string().len()
        );
    }
}

#[test]
fn mcp_never_touches_files_outside_the_project() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("a.py");
    std::fs::write(&file, "x  =  1  \n").unwrap();
    let dir = git_repo();
    for name in ["check", "fix", "lint", "format", "spell", "deadcode"] {
        let reply = call_tool(dir.path(), name, &json!({ "paths": [file] }));
        assert_eq!(reply["isError"], true, "{name}: {reply}");
        assert!(
            reply.to_string().contains("outside the project"),
            "{name}: {reply}"
        );
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "x  =  1  \n");
}

#[test]
fn mcp_audit_reports_the_static_findings_of_a_built_site() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join("dist/docs")).unwrap();
    for page in ["dist/index.html", "dist/docs/index.html"] {
        std::fs::write(
            dir.path().join(page),
            "<!doctype html>\n<html lang=\"en\"><head><title>x</title></head></html>\n",
        )
        .unwrap();
    }
    let reply = call_tool(
        dir.path(),
        "audit",
        &json!({ "target": "dist", "static_only": true }),
    );
    let report = &reply["structuredContent"];
    assert_eq!(reply["isError"], false, "{reply}");
    assert_eq!(report["passed"], false, "{report}");
    assert_eq!(report["static"].as_array().unwrap().len(), 2, "{report}");
    assert_eq!(report["static"][0]["rule"], "meta-viewport", "{report}");
    let outside = call_tool(dir.path(), "audit", &json!({ "target": ".." }));
    assert_eq!(outside["isError"], true, "{outside}");
    let nothing = call_tool(dir.path(), "audit", &json!({ "static_only": true }));
    assert!(
        nothing.to_string().contains("nothing to audit"),
        "{nothing}"
    );
}

#[test]
fn init_suggests_how_to_audit_a_site_until_it_is_configured() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join("site")).unwrap();
    std::fs::write(dir.path().join("site/hugo.toml"), "").unwrap();
    let output = rasp(dir.path(), &["init"], "");
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        shown.contains("\n[audit.web]\ndir = \"site/public\"\n"),
        "{shown}"
    );
    assert!(!dir.path().join("rasp.toml").exists());
    std::fs::write(
        dir.path().join("rasp.toml"),
        "[audit.web]\ndir = \"site/public\"\n",
    )
    .unwrap();
    let output = rasp(dir.path(), &["init"], "");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("[audit.web]"));
}

#[test]
fn init_agents_adds_a_section_about_ci_and_undo_takes_it_out() {
    let files: &[(&str, &str)] = &[
        ("AGENTS.md", "# Shop\r\n\r\nUse tabs.\r\n"),
        ("CLAUDE.md", "\u{feff}# Shop"),
        ("GEMINI.md", "See `AGENTS.md`.\n"),
        ("QWEN.md", "Read this:\n\n@./AGENTS.md\n"),
    ];
    let dir = git_repo();
    let root = dir.path();
    write_all(root, files);
    let before = tree(root);
    let printed = init(root, &["all"]);
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    for file in [
        "AGENTS.md",
        "CLAUDE.md",
        "GEMINI.md",
        ".github/copilot-instructions.md",
        ".clinerules/rasp.md",
    ] {
        assert_eq!(
            read(file).matches("Run `rasp ci` before").count(),
            1,
            "{file}"
        );
        assert_eq!(
            printed.matches(&format!("{file}: added a section")).count(),
            1,
            "{printed}"
        );
    }
    assert_eq!(
        read("QWEN.md"),
        "Read this:\n\n@./AGENTS.md\n",
        "reads AGENTS.md"
    );
    for (file, text) in files {
        assert!(read(file).starts_with(text), "{file}");
    }
    assert!(
        !read("AGENTS.md").replace("\r\n", "").contains('\n'),
        "line endings"
    );
    assert!(init(root, &["all"]).contains("nothing changed"), "twice");
    let printed = init(root, &["codex", "--undo"]);
    assert!(
        printed.contains("AGENTS.md: kept, because another agent uses it"),
        "{printed}"
    );
    drop(init(root, &["all", "--undo"]));
    assert_eq!(tree(root), before);
}

#[test]
fn a_section_someone_changed_stays() {
    let dir = git_repo();
    let root = dir.path();
    drop(init(root, &["claude"]));
    let path = root.join("CLAUDE.md");
    let text = std::fs::read_to_string(&path).unwrap() + "\n## Style\n\nUse tabs.\n";
    std::fs::write(&path, &text).unwrap();
    drop(init(root, &["claude", "--undo"]));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\n## Style\n\nUse tabs.\n"
    );
    let changed = text.replace("before every commit", "before every push");
    std::fs::write(&path, &changed).unwrap();
    let printed = init(root, &["claude", "--undo"]);
    assert!(printed.contains("CLAUDE.md: kept its section"), "{printed}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);
}

#[test]
fn an_instruction_file_rasp_cannot_edit_does_not_stop_the_rest() {
    let dir = git_repo();
    let root = dir.path();
    std::fs::write(root.join("CLAUDE.md"), b"\xe9 menu\n").unwrap();
    let printed = init_with(root, &["claude"], 1);
    assert!(
        printed.contains("CLAUDE.md: not changed, because it cannot be read"),
        "{printed}"
    );
    assert_eq!(
        std::fs::read(root.join("CLAUDE.md")).unwrap(),
        b"\xe9 menu\n"
    );
    assert!(root.join(".claude/settings.json").is_file(), "the rest");
    drop(init(root, &["claude", "--undo"]));
    assert_eq!(
        std::fs::read(root.join("CLAUDE.md")).unwrap(),
        b"\xe9 menu\n"
    );
}

#[cfg(unix)]
#[test]
fn linked_instruction_files_get_one_section_and_stay_links() {
    let dir = git_repo();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("mine.md"), "mine\n").unwrap();
    std::fs::write(root.join("AGENTS.md"), "# Shop\n").unwrap();
    std::os::unix::fs::symlink("AGENTS.md", root.join("CLAUDE.md")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("mine.md"), root.join("GEMINI.md")).unwrap();
    let printed = init_with(root, &["claude,codex,gemini"], 1);
    assert!(
        printed.contains("GEMINI.md: not changed, because it leads outside"),
        "{printed}"
    );
    assert_eq!(
        std::fs::read_to_string(outside.path().join("mine.md")).unwrap(),
        "mine\n"
    );
    let text = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert_eq!(text.matches("## Local CI").count(), 1, "{text}");
    assert!(root.join("CLAUDE.md").is_symlink(), "a link");
    drop(init(root, &["claude,codex,gemini", "--undo"]));
    assert!(root.join("CLAUDE.md").is_symlink(), "a link");
    assert_eq!(
        std::fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        "# Shop\n"
    );
}

#[test]
fn mcp_runs_the_local_ci() {
    let dir = git_repo();
    write_files(
        dir.path(),
        &[(
            "rasp.toml",
            "[tasks.good]\nrun = \"echo fine\"\ncache = true\n\n[tasks.bad]\nrun = \"echo broken && exit 3\"\n\n[pipelines.ci]\ntasks = [\"good\", \"bad\"]\n",
        )],
    );
    let all = call_tool(dir.path(), "ci", &json!({}));
    let result = &all["structuredContent"];
    assert_eq!(result["passed"], false, "{all}");
    let tasks = result["tasks"].as_array().unwrap();
    let task = |name: &str| tasks.iter().find(|task| task["id"] == name).unwrap();
    assert_eq!(task("good")["status"], "passed", "{all}");
    assert_eq!(task("good").get("log"), None, "{all}");
    assert_eq!(task("bad")["status"], "failed", "{all}");
    assert!(
        task("bad")["log"].as_str().unwrap().contains("broken"),
        "{all}"
    );
    let one = call_tool(dir.path(), "ci", &json!({ "jobs": ["good"] }));
    assert_eq!(one["structuredContent"]["passed"], true, "{one}");
    assert_eq!(
        one["structuredContent"]["tasks"][0]["status"], "cached",
        "{one}"
    );
    let none = call_tool(dir.path(), "ci", &json!({ "jobs": ["nope"] }));
    assert_eq!(none["isError"], true, "{none}");
    assert!(
        none["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("no job named"),
        "{none}"
    );
}

#[cfg(unix)]
#[test]
fn a_cancelled_ci_call_leaves_no_task_running() {
    signals::are_heard();
    let dir = git_repo();
    write_files(
        dir.path(),
        &[(
            "rasp.toml",
            "[tasks.slow]\nrun = \"echo on > started && sleep 5 && echo late > finished\"\n\n[pipelines.ci]\ntasks = [\"slow\"]\n",
        )],
    );
    let mut server = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    writeln!(
        input,
        "{}",
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "ci", "arguments": {} } })
    )
    .unwrap();
    let wait = |path: &str, seconds: u64| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while std::time::Instant::now() < until && !dir.path().join(path).exists() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        dir.path().join(path).exists()
    };
    assert!(wait("started", 60), "the task started");
    writeln!(
        input,
        "{}",
        json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 7 } })
    )
    .unwrap();
    assert!(!wait("finished", 8), "the task went on");
    drop(input);
    assert!(server.wait().unwrap().success(), "the server ends");
}

#[cfg(unix)]
fn leaves_no_task_running(
    (first, more): (&str, &str),
    leave: impl FnOnce(&mut std::process::Child),
) {
    use std::time::{Duration, Instant};
    let (dir, temporary) = (git_repo(), tempfile::tempdir().unwrap());
    write_files(
        dir.path(),
        &[(
            "rasp.toml",
            &format!(
                "[tasks.slow]\nrun = \"{first} for i in $(seq 600); do echo $i >> beats; sleep 0.1; done; echo late > finished\"\n{more}\n[pipelines.ci]\ntasks = [\"slow\"]\n"
            ),
        )],
    );
    let mut server = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir.path())
        .env("TMPDIR", temporary.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    writeln!(
        server.stdin.as_mut().unwrap(),
        "{}",
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "ci", "arguments": {} } })
    )
    .unwrap();
    let beats = || std::fs::metadata(dir.path().join("beats")).map_or(0, |file| file.len());
    let until = Instant::now() + Duration::from_mins(1);
    while beats() == 0 {
        assert!(Instant::now() < until, "the task did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    leave(&mut server);
    _ = server.wait().unwrap();
    let mut last = (beats(), Instant::now());
    while last.1.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(50));
        if beats() != last.0 {
            last = (beats(), Instant::now());
        }
    }
    assert!(!dir.path().join("finished").exists(), "the task went on");
    let left: Vec<_> = std::fs::read_dir(temporary.path()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[cfg(unix)]
#[test]
fn a_client_that_goes_away_leaves_no_task_running() {
    leaves_no_task_running(("", ""), |server| {
        drop(server.stdin.take());
        drop(server.stdout.take());
    });
}

#[cfg(unix)]
#[test]
fn a_client_that_reads_no_answer_any_more_leaves_no_task_running() {
    leaves_no_task_running(("", ""), |server| {
        drop(server.stdout.take());
        let ping = json!({ "jsonrpc": "2.0", "id": 8, "method": "ping" });
        writeln!(server.stdin.as_mut().unwrap(), "{ping}").unwrap();
    });
}

#[cfg(unix)]
#[test]
fn a_server_that_is_ended_leaves_no_task_running() {
    leaves_no_task_running(("", ""), ask_to_end);
}

#[cfg(unix)]
#[test]
fn a_server_that_is_ended_leaves_no_task_running_that_ignores_the_signal() {
    for more in ["", "source = \"ci.yml#slow\"\n"] {
        leaves_no_task_running(("trap '' TERM;", more), ask_to_end);
    }
}

#[cfg(unix)]
fn ask_to_end(server: &mut std::process::Child) {
    let pid = nix::unistd::Pid::from_raw(i32::try_from(server.id()).unwrap());
    nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM).unwrap();
}

#[test]
fn a_codex_config_keeps_its_windows_line_endings() {
    let dir = git_repo();
    let path = dir.path().join(".codex/config.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let before = "# mine\r\nmodel = \"gpt-5\"\r\n";
    std::fs::write(&path, before).unwrap();
    let added = "\r\n[mcp_servers.rasp]\r\ncommand = \"rasp\"\r\nargs = [\"mcp\"]\r\n";
    for (args, expected) in [
        (
            ["init", "--agents=codex"].as_slice(),
            format!("{before}{added}"),
        ),
        (
            ["init", "--agents=codex", "--undo"].as_slice(),
            before.to_owned(),
        ),
    ] {
        let output = rasp(dir.path(), args, "");
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            expected,
            "{args:?}"
        );
    }
}

#[test]
fn many_missing_translations_are_counted_and_not_all_listed() {
    let dir = git_repo();
    let texts = (0..3000).map(|n| (format!("key_{n}"), json!("text")));
    let source = Value::Object(texts.collect()).to_string();
    write_files(
        dir.path(),
        &[
            ("rasp.toml", "[i18n]\npaths = [\"{locale}.json\"]\n"),
            ("en.json", &source),
            ("de.json", "{}"),
        ],
    );
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "i18n_check", "arguments": { "usage": false } } });
    let output = rasp(dir.path(), &["mcp"], &request.to_string());
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    let found = &reply["result"]["structuredContent"];
    let listed = found["diagnostics"].as_array().unwrap().len();
    assert_eq!(found["errors"], 3000, "{listed} listed");
    assert_eq!(found["omitted"], 3000 - listed, "{listed} listed");
    assert_eq!(found["locales"][0]["missing"], 3000, "{listed} listed");
    assert!(output.stdout.len() < 200_000, "{}", output.stdout.len());
}

fn write_own_skill(root: &Path, folder: &str) {
    let skill = include_str!("../plugin/skills/rasp/SKILL.md");
    std::fs::create_dir_all(root.join(folder)).unwrap();
    std::fs::write(root.join(folder).join("SKILL.md"), skill).unwrap();
}

#[test]
fn undo_keeps_a_skill_that_the_skills_program_installed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_own_skill(root, ".claude/skills/rasp");
    write_own_skill(root, ".agents/skills/rasp");
    std::fs::write(
        root.join("skills-lock.json"),
        "{\"version\": 1, \"skills\": {\"rasp\": {\"source\": \"pulkitxm/rasp\"}}}\n",
    )
    .unwrap();
    let added = rasp(root, &["init", "--agents"], "");
    assert_eq!(added.status.code(), Some(0), "{}", text(&added.stderr));
    let undone = rasp(root, &["init", "--agents", "--undo"], "");
    let said = text(&undone.stdout);
    assert_eq!(undone.status.code(), Some(0), "{}", text(&undone.stderr));
    for folder in [".claude", ".agents"] {
        let skill = format!("{folder}/skills/rasp/SKILL.md");
        assert!(root.join(&skill).is_file(), "{said}");
        assert!(
            said.contains(&format!("{skill}: kept, because `npx skills` installed it")),
            "{said}"
        );
    }
    assert!(
        !root.join(".claude/skills/rasp-setup").exists(),
        "a skill that rasp wrote goes: {said}"
    );
}

#[cfg(unix)]
#[test]
fn undo_removes_a_skill_once_that_two_folders_share() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_own_skill(root, ".agents/skills/rasp");
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();
    let undone = rasp(root, &["init", "--agents", "--undo"], "");
    assert_eq!(undone.status.code(), Some(0), "{}", text(&undone.stderr));
    assert!(!root.join(".agents/skills/rasp/SKILL.md").exists(), "gone");
}

#[test]
fn mcp_deadcode_names_the_packages_it_did_not_look_at() {
    let dir = git_repo();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join("fuzz/src")).unwrap();
    let manifest = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
    write_files(
        dir.path(),
        &[
            ("Cargo.toml", &manifest("p")),
            ("src/main.rs", "fn main() {}\n"),
            ("fuzz/Cargo.toml", &manifest("fuzz")),
            ("fuzz/src/main.rs", "fn main() {}\n"),
        ],
    );
    let reply = call_tool(dir.path(), "deadcode", &json!({}));
    let report = &reply["structuredContent"];
    assert_eq!(report["not_checked"], json!(["fuzz"]), "{reply}");
}

#[cfg(unix)]
#[test]
fn a_skill_folder_that_two_agents_share_gets_each_skill_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".agents/skills")).unwrap();
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();
    let added = rasp(root, &["init", "--agents=all"], "");
    let said = text(&added.stdout);
    assert_eq!(
        added.status.code(),
        Some(0),
        "{said}{}",
        text(&added.stderr)
    );
    assert!(root.join(".agents/skills/rasp/SKILL.md").is_file());
    let shared = [".claude", ".agents"]
        .iter()
        .filter(|folder| said.contains(&format!("{folder}/skills/rasp/SKILL.md: created")));
    assert_eq!(shared.count(), 1, "{said}");
    let again = rasp(root, &["init", "--agents=all"], "");
    assert!(text(&again.stdout).contains("nothing changed"));
}

#[test]
fn skills_and_the_section_follow_the_format_of_the_project() {
    let dir = git_repo();
    let skill = ".claude/skills/rasp-config/SKILL.md";
    write_all(
        dir.path(),
        &[
            (
                ".prettierrc",
                "{ \"proseWrap\": \"always\", \"printWidth\": 60, \"tabWidth\": 4 }\n",
            ),
            ("CLAUDE.md", "# Notes\n"),
        ],
    );
    drop(init(dir.path(), &["claude"]));
    let output = rasp(dir.path(), &["fmt", "--check"], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stdout));
    let printed = init(dir.path(), &["claude"]);
    assert!(printed.contains("nothing changed"), "{printed}");
    let wrapped = std::fs::read_to_string(dir.path().join(skill)).unwrap();
    let old = include_str!("fixtures/agents/skill-config-0.1.7.md");
    std::fs::write(dir.path().join(skill), old).unwrap();
    drop(rasp(dir.path(), &["fmt", skill], ""));
    assert_ne!(
        std::fs::read_to_string(dir.path().join(skill)).unwrap(),
        old
    );
    let printed = init(dir.path(), &["claude"]);
    assert!(printed.contains(&format!("{skill}: updated")), "{printed}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join(skill)).unwrap(),
        wrapped
    );
    let printed = init(dir.path(), &["claude", "--undo"]);
    assert!(printed.contains(&format!("{skill}: removed")), "{printed}");
    assert!(!dir.path().join(skill).exists(), "{printed}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("CLAUDE.md")).unwrap(),
        "# Notes\n"
    );
}
