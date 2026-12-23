use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, bytes) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

fn answers(dir: &Path, calls: &[(&str, Value)]) -> Vec<Value> {
    let cache = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("mcp")
        .current_dir(dir)
        .env("RASP_CACHE_DIR", cache.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut requests = vec![json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" }
        }
    })];
    requests.push(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    requests.push(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    requests.extend(calls.iter().zip(2..).map(|((name, arguments), id)| {
        let method = match *name {
            "fix-findings" => "prompts/get",
            _ => "tools/call",
        };
        json!({
            "jsonrpc": "2.0", "id": id, "method": method,
            "params": { "name": name, "arguments": arguments }
        })
    }));
    let mut stdin = child.stdin.take().unwrap();
    for request in requests {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let mut answers: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    answers.sort_by_key(|answer| answer["id"].as_u64());
    answers.split_off(1)
}

#[cfg(unix)]
#[test]
fn check_counts_changed_links_that_lead_nowhere_in_every_request() {
    let dir = project(&[("a.md", b"# A\n"), ("sub/rasp.toml", b"root = true\n")]);
    std::fs::remove_dir_all(dir.path().join(".git")).unwrap();
    std::os::unix::fs::symlink("nowhere", dir.path().join("c.md")).unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(git.success());
    let found = answers(
        dir.path(),
        &[
            ("check", json!({ "changed": true })),
            ("check", json!({})),
            ("check", json!({ "changed": true, "paths": ["a.md"] })),
        ],
    );
    let skipped = |at: usize| found[at]["result"]["structuredContent"]["skipped"].clone();
    let link = json!([{ "path": "c.md", "reason": "broken link" }]);
    assert_eq!(skipped(1), link, "{found:?}");
    assert_eq!(skipped(2), link, "{found:?}");
    assert_eq!(skipped(3), json!([]), "{found:?}");
}

#[cfg(unix)]
#[test]
fn the_prompt_leaves_out_what_the_config_excludes() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[
        ("a.md", b"# A\n"),
        ("secret/b.md", b"# B\n"),
        ("rasp.toml", b"[files]\nexclude = [\"secret/**\"]\n"),
    ]);
    let secret = dir.path().join("secret");
    let close = |mode| {
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    close(0o000);
    let found = answers(
        dir.path(),
        &[
            ("fix-findings", json!({})),
            ("fix-findings", json!({ "paths": "." })),
        ],
    );
    close(0o755);
    for answer in &found[1..] {
        assert!(
            answer.to_string().contains("rasp reports no errors"),
            "{found:?}"
        );
    }
}

fn follows(value: &Value, schema: &Value) -> Result<(), String> {
    for key in schema["required"].as_array().into_iter().flatten() {
        if value.get(key.as_str().unwrap()).is_none() {
            return Err(format!("{value} has no {key}"));
        }
    }
    for (key, inner) in schema["properties"].as_object().into_iter().flatten() {
        if let Some(found) = value.get(key) {
            follows(found, inner)?;
        }
    }
    if let Some(items) = schema.get("items") {
        for item in value.as_array().into_iter().flatten() {
            follows(item, items)?;
        }
    }
    Ok(())
}

#[test]
fn every_tool_names_the_files_it_left_out_and_keeps_to_its_schema() {
    let project = project(&[
        ("bad.js", b"const = ;\n"),
        ("late.js", b"const a = \"\xe9t\xe9\";\n"),
        ("ok.js", b"const a = 1;\n"),
    ]);
    let calls = [
        ("check", json!({})),
        ("check", json!({})),
        ("format", json!({ "dry_run": true })),
        ("fix", json!({ "dry_run": true })),
        ("deadcode", json!({})),
        ("i18n_check", json!({})),
        ("i18n_missing", json!({})),
    ];
    let mut answers = answers(project.path(), &calls);
    let listed = answers.remove(0);
    let tools = listed["result"]["tools"].as_array().unwrap();
    for ((name, _), answer) in calls.iter().zip(&answers) {
        let tool = tools.iter().find(|tool| tool["name"] == *name).unwrap();
        let content = &answer["result"]["structuredContent"];
        if let Err(problem) = follows(content, &tool["outputSchema"]) {
            panic!("{name}: {problem}");
        }
    }
    let content = |at: usize| &answers[at]["result"]["structuredContent"];
    let late = json!([{ "path": "late.js", "reason": "not UTF-8 text" }]);
    assert_eq!(content(0)["skipped"], late);
    assert_eq!(content(1)["skipped"], late);
    assert_eq!(content(3)["skipped"], late);
    assert_eq!(content(2)["failed"][0]["path"], "bad.js", "{}", content(2));
    assert_eq!(
        content(2)["skipped"][0]["path"],
        "late.js",
        "{}",
        content(2)
    );
}

#[test]
fn every_tool_names_what_was_asked_for_and_left_out() {
    let project = project(&[
        ("rasp.toml", b"[files]\nexclude = [\"data\"]\n"),
        ("data/a.json", b"{ \"a\": 1 }\n"),
        ("n.txt", b"hello\n"),
    ]);
    let calls = [
        ("check", json!({ "paths": ["data/a.json"] })),
        ("spell", json!({ "paths": ["data/a.json"] })),
        ("fix", json!({ "paths": ["data/a.json"], "dry_run": true })),
        (
            "format",
            json!({ "paths": ["data/a.json"], "dry_run": true }),
        ),
        ("lint", json!({ "paths": ["n.txt"] })),
    ];
    let mut answers = answers(project.path(), &calls);
    let listed = answers.remove(0);
    let tools = listed["result"]["tools"].as_array().unwrap();
    for ((name, _), answer) in calls.iter().zip(&answers) {
        let tool = tools.iter().find(|tool| tool["name"] == *name).unwrap();
        let content = &answer["result"]["structuredContent"];
        if let Err(problem) = follows(content, &tool["outputSchema"]) {
            panic!("{name}: {problem}");
        }
        let skipped = content["skipped"].as_array().unwrap();
        assert_eq!(skipped.len(), 1, "{name}: {answer}");
    }
}

#[cfg(unix)]
#[test]
fn every_tool_names_what_it_cannot_read() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = project(&[
        (
            "package.json",
            b"{ \"name\": \"a\", \"main\": \"index.js\" }\n",
        ),
        ("index.js", b"import \"./shut.js\";\n"),
        ("shut.js", b"export const a = 1;\n"),
        ("locales/en/app.json", b"{ \"a\": \"A\" }\n"),
    ]);
    let set = |name: &str, mode: u32| {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(project.path().join(name), permissions).unwrap();
    };
    set("shut.js", 0o000);
    set("locales", 0o000);
    if std::fs::File::open(project.path().join("shut.js")).is_ok() {
        return;
    }
    let calls = [
        ("check", "shut.js"),
        ("fix", "shut.js"),
        ("format", "shut.js"),
        ("deadcode", "shut.js"),
        ("i18n_check", "locales"),
        ("i18n_missing", "locales"),
        ("check", "shut.js"),
    ];
    let requests = calls.map(|(name, _)| (name, json!({})));
    let answers = answers(project.path(), &requests);
    set("locales", 0o755);
    for ((name, path), answer) in calls.iter().zip(answers.iter().skip(1)) {
        let failed = &answer["result"]["structuredContent"]["failed"];
        assert!(failed.to_string().contains(path), "{name}: {answer}");
    }
}

#[test]
fn fix_leaves_binary_files_alone_and_names_the_folders_it_left_out() {
    let binary = b"x=\0 y  \n\n\n";
    let project = project(&[
        ("bin.txt", binary),
        ("ok.js", b"export const a = 1;\n"),
        ("vendor/d.js", b"const d = 1  \n"),
    ]);
    let calls = [
        ("fix", json!({})),
        ("lint", json!({})),
        ("format", json!({ "dry_run": true })),
        ("spell", json!({})),
    ];
    let answers = answers(project.path(), &calls);
    let fixed = &answers[1]["result"]["structuredContent"];
    let left = json!([{ "path": "bin.txt", "reason": "binary" }]);
    assert_eq!(fixed["skipped"], left, "{fixed}");
    for answer in answers.iter().skip(1) {
        let left_out = &answer["result"]["structuredContent"]["left_out"];
        assert_eq!(left_out, &json!(["vendor"]), "{answer}");
    }
    assert_eq!(
        std::fs::read(project.path().join("bin.txt")).unwrap(),
        binary
    );
}
