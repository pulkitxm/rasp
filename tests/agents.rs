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
    assert_eq!(printed.lines().count(), 8, "{printed}");
    assert!(
        printed
            .lines()
            .last()
            .unwrap()
            .starts_with("Wrote 7 agent settings in "),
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
        names,
        [
            "check",
            "fix",
            "explain",
            "rules",
            "context",
            "i18n_check",
            "i18n_missing",
            "i18n_apply"
        ],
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
    assert!(
        rules["result"]["structuredContent"]["rules"]
            .as_array()
            .unwrap()
            .len()
            > 10,
        "{rules}"
    );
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
            assert_eq!(v["decision"], "block", "{v}");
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
        for skill in ["rasp", "rasp-config", "rasp-setup"] {
            let file = format!("{folder}/skills/{skill}/SKILL.md");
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
    let uris: Vec<&str> = replies[0]["result"]["resources"]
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
        replies[1]["result"]["resourceTemplates"][0]["uriTemplate"],
        "rasp://rules/{id}"
    );
    let prompts: Vec<&str> = replies[2]["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(prompts, ["fix-findings", "explain-rule", "setup-rasp"]);
    let explained = &replies[3]["result"];
    assert_eq!(
        explained["structuredContent"]["id"], "no-em-dash",
        "{explained}"
    );
    assert_eq!(
        explained["structuredContent"]["fixable"], true,
        "{explained}"
    );
    assert_eq!(replies[4]["result"]["isError"], true);
    assert!(
        replies[4]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unknown rule `nope`"),
        "{}",
        replies[4]
    );
    let errors: Vec<(Value, i64)> = replies[5..]
        .iter()
        .map(|r| (r["id"].clone(), r["error"]["code"].as_i64().unwrap()))
        .collect();
    assert_eq!(
        errors,
        [
            (json!(6), -32601),
            (Value::Null, -32700),
            (json!(8), -32602),
            (json!(9), -32602),
            (json!(10), -32602),
        ],
        "{replies:#?}"
    );
    assert!(
        replies[8]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("available: fix-findings, explain-rule, setup-rasp"),
        "{}",
        replies[8]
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
    let output = rasp(root, &[&["init", "--agents"], args].concat(), "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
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
