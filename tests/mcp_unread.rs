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
        json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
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

fn follows(value: &Value, schema: &Value) -> Result<(), String> {
    for key in schema["required"].as_array().into_iter().flatten() {
        if value.get(key.as_str().unwrap()).is_none() {
            return Err(format!("{value} has no {key}"));
        }
    }
    if let Some((described, found)) = schema["properties"].as_object().zip(value.as_object()) {
        for (key, inner) in found {
            let Some(schema) = described.get(key) else {
                return Err(format!("the schema does not describe `{key}` of {value}"));
            };
            follows(inner, schema)?;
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
        ("late.js", b"const a = \"\0\";\n"),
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
        ("i18n_apply", json!({ "translations": {} })),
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
    let late = json!([{ "path": "late.js", "reason": "contains a NUL byte" }]);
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
        assert_eq!(skipped[0]["byDesign"], true, "{name}: {answer}");
        let note = content["note"].as_str().unwrap_or_default();
        assert!(note.contains("no file"), "{name}: {answer}");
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
        ("i18n_apply", "locales"),
        ("check", "shut.js"),
    ];
    let requests = calls.map(|(name, _)| match name {
        "i18n_apply" => (name, json!({ "translations": {} })),
        _ => (name, json!({})),
    });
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
    let calls = [("fix", json!({})), ("lint", json!({}))];
    let answers = answers(project.path(), &calls);
    let content = |at: usize| &answers[at]["result"]["structuredContent"];
    let left = json!([{ "path": "bin.txt", "reason": "binary", "byDesign": true }]);
    assert_eq!(content(1)["skipped"], left, "{}", content(1));
    for at in [1, 2] {
        assert_eq!(
            content(at)["left_out"],
            json!(["vendor"]),
            "{}",
            answers[at]
        );
    }
    assert_eq!(
        std::fs::read(project.path().join("bin.txt")).unwrap(),
        binary
    );
}

#[test]
fn mcp_lint_names_the_files_it_skipped() {
    let mut big = b"const a = 1;\n".to_vec();
    big.resize(11 * 1024 * 1024, b' ');
    let project = project(&[("big.js", &big), ("ok.js", b"export const a = 1;\n")]);
    let answers = answers(project.path(), &[("lint", json!({}))]);
    let listed = &answers[0]["result"]["tools"];
    let tool = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "lint")
        .unwrap();
    let content = &answers[1]["result"]["structuredContent"];
    if let Err(problem) = follows(content, &tool["outputSchema"]) {
        panic!("{problem}");
    }
    assert_eq!(content["skipped"][0]["path"], "big.js", "{content}");
}

#[test]
fn a_long_list_says_how_many_entries_it_left_out() {
    let names: Vec<String> = (0..60).map(|at| format!("late{at:02}.js")).collect();
    let bad: Vec<String> = (0..55).map(|at| format!("bad{at:02}.js")).collect();
    let mut files: Vec<(&str, &[u8])> = Vec::new();
    for name in &names {
        files.push((name, b"const a = \"\0\";\n"));
    }
    for name in &bad {
        files.push((name, b"const = ;\n"));
    }
    let project = project(&files);
    let calls = [
        ("check", json!({})),
        ("fix", json!({ "dry_run": true })),
        ("format", json!({ "dry_run": true })),
    ];
    let answers = answers(project.path(), &calls);
    for ((name, _), answer) in calls.iter().zip(answers.iter().skip(1)) {
        let content = &answer["result"]["structuredContent"];
        assert_eq!(content["skipped"].as_array().unwrap().len(), 50, "{name}");
        assert_eq!(content["skipped_omitted"], 10, "{name}: {content}");
        assert!(content.get("left_out_omitted").is_none(), "{name}");
    }
    let formatted = &answers[3]["result"]["structuredContent"];
    assert_eq!(formatted["failed"].as_array().unwrap().len(), 50);
    assert_eq!(formatted["failed_omitted"], 5, "{formatted}");
}

#[test]
fn a_tool_says_when_there_was_nothing_to_look_at() {
    let empty = project(&[("a.txt", b"hello\n")]);
    let calls = [
        ("deadcode", json!({})),
        ("i18n_check", json!({})),
        ("i18n_missing", json!({})),
    ];
    let notes = |dir: &Path| -> Vec<String> {
        answers(dir, &calls)
            .iter()
            .skip(1)
            .map(|answer| answer["result"]["structuredContent"]["note"].to_string())
            .collect()
    };
    let found = notes(empty.path());
    assert!(found[0].contains("nothing to analyze"), "{found:?}");
    assert!(found[1].contains("no locale files found"), "{found:?}");
    assert_eq!(found[1], found[2]);
    let used = project(&[
        ("package.json", b"{ \"name\": \"a\", \"main\": \"a.js\" }\n"),
        ("a.js", b"export const a = 1;\n"),
        ("locales/en.json", b"{ \"hello\": \"Hello\" }\n"),
        ("locales/fr.json", b"{ \"hello\": \"Bonjour\" }\n"),
    ]);
    assert_eq!(notes(used.path()), ["null"; 3]);
}

#[test]
fn explain_knows_every_id_that_a_tool_answers_with() {
    let project = project(&[
        (
            "rasp.toml",
            b"[[custom]]\nid = \"no-legacy\"\npattern = \"legacy\"\nmessage = \"Use the new client\"\n",
        ),
        ("a.py", b"import os\n"),
        ("b.js", b"debugger;\nlegacy();\n"),
        ("Dockerfile", b"FROM alpine\n"),
        ("c.txt", b"recieve\n"),
        ("locales/en.json", b"{ \"a\": \"Hello\" }\n"),
        ("locales/fr.json", b"{}\n"),
    ]);
    let calls = ["check", "lint", "spell", "i18n_check"].map(|tool| (tool, json!({})));
    let found = answers(project.path(), &calls);
    let mut ids: Vec<String> = found
        .iter()
        .skip(1)
        .flat_map(|answer| {
            let content = &answer["result"]["structuredContent"]["diagnostics"];
            content.as_array().unwrap().clone()
        })
        .map(|found| found["rule"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids.dedup();
    for family in ["ruff/", "oxlint/", "hadolint/", "typos", "custom/", "i18n/"] {
        assert!(ids.iter().any(|id| id.starts_with(family)), "{ids:?}");
    }
    ids.push("F401".to_owned());
    let calls: Vec<(&str, Value)> = ids
        .iter()
        .map(|id| ("explain", json!({ "rule": id })))
        .collect();
    let answers = answers(project.path(), &calls);
    let tools = answers[0]["result"]["tools"].as_array().unwrap();
    let schema = &tools.iter().find(|tool| tool["name"] == "explain").unwrap()["outputSchema"];
    for (id, answer) in ids.iter().zip(answers.iter().skip(1)) {
        let content = &answer["result"]["structuredContent"];
        assert!(content["summary"].is_string(), "{id}: {answer}");
        if let Err(problem) = follows(content, schema) {
            panic!("{id}: {problem}");
        }
    }
}

#[test]
fn a_fix_that_no_tool_applies_is_named_and_described() {
    let project = project(&[("a.py", b"def f(a=[]):\n    return a == None\n")]);
    std::fs::write(
        project.path().join("ruff.toml"),
        "[lint]\nselect = [\"E711\"]\n",
    )
    .unwrap();
    let answers = answers(project.path(), &[("lint", json!({ "fix": true }))]);
    let tools = answers[0]["result"]["tools"].as_array().unwrap();
    let schema = &tools.iter().find(|tool| tool["name"] == "lint").unwrap()["outputSchema"];
    let content = &answers[1]["result"]["structuredContent"];
    assert_eq!(content["diagnostics"][0]["unsafe_fix"], true, "{content}");
    if let Err(problem) = follows(content, schema) {
        panic!("{problem}");
    }
}

#[test]
fn a_wrong_list_is_answered_with_an_example_that_fits_the_tool() {
    let project = project(&[("a.js", b"export const a = 1;\n")]);
    let calls = [
        ("ci", json!({ "jobs": "test" })),
        ("i18n_check", json!({ "locales": "fr" })),
    ];
    let answers = answers(project.path(), &calls);
    for (answer, example) in answers[1..]
        .iter()
        .zip(["{\"jobs\": [\"test\"]}", "{\"locales\": [\"fr\"]}"])
    {
        let told = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(told.contains(example), "{told}");
    }
}

#[test]
fn a_file_that_should_have_been_checked_is_named_before_those_left_out_on_purpose() {
    let mut files: Vec<(String, &[u8])> = (0..80)
        .map(|number| (format!("a{number}.png"), &b"\x89PNG\0\0"[..]))
        .collect();
    files.push(("z.js".to_owned(), b"const a = \"\0\";\n"));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), *bytes))
        .collect();
    let project = project(&files);
    for name in ["check", "spell"] {
        let answer = answers(project.path(), &[(name, json!({}))]).remove(1);
        let content = &answer["result"]["structuredContent"];
        let skipped = content["skipped"].as_array().unwrap();
        assert_eq!(skipped[0]["path"], "z.js", "{name}: {content}");
        assert_eq!(skipped.len(), 11, "{name}: {content}");
        assert_eq!(content["skipped_omitted"], 70, "{name}: {content}");
    }
}

#[test]
fn lint_writes_nothing_unless_asked_though_the_config_of_ruff_says_to_fix() {
    let source = b"import os\n\nprint(\"a\")\n";
    let project = project(&[("a.py", source), ("ruff.toml", b"fix = true\n")]);
    for arguments in [json!({ "dry_run": true }), json!({})] {
        let answer = answers(project.path(), &[("lint", arguments.clone())]).remove(1);
        let content = &answer["result"]["structuredContent"];
        assert_eq!(content["diagnostics"][0]["rule"], "ruff/F401", "{content}");
        assert_eq!(
            std::fs::read(project.path().join("a.py")).unwrap(),
            source,
            "{arguments}"
        );
        let is_preview = arguments["dry_run"] == true;
        let diff = content["diff"].as_str().unwrap_or_default();
        assert_eq!(diff.contains("-import os"), is_preview, "{content}");
    }
}

#[test]
fn lint_names_what_it_did_not_look_at() {
    let project = project(&[
        ("a.md", b"# A\n\n[x](/docs/missing.md)\n"),
        ("a.js", b"export const a = 1;\n"),
        ("eslint.config.mjs", b"export default [];\n"),
        ("b.png", b"\x89PNG\0\0"),
    ]);
    let answer = answers(project.path(), &[("lint", json!({}))]).remove(1);
    let content = &answer["result"]["structuredContent"];
    let notes = content["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 2, "{content}");
    let notes = content["notes"].to_string();
    assert!(
        notes.contains("eslint.config.mjs sets up ESLint"),
        "{notes}"
    );
    assert!(notes.contains("1 link starts at the root"), "{notes}");
    std::fs::remove_file(project.path().join("a.md")).unwrap();
    std::fs::remove_file(project.path().join("eslint.config.mjs")).unwrap();
    for tool in ["lint", "check", "spell"] {
        let answer = answers(project.path(), &[(tool, json!({}))]).remove(1);
        let content = &answer["result"]["structuredContent"];
        assert!(content.get("notes").is_none(), "{tool}: {content}");
    }
}

fn commit_all(dir: &Path) {
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-qm", "start"],
    ] {
        let output = Command::new("git")
            .args(["-c", "user.name=dev", "-c", "user.email=dev@example.com"])
            .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

#[test]
fn a_call_for_changed_files_says_when_nothing_changed() {
    let project = project(&[("a.py", b"import os\n")]);
    commit_all(project.path());
    let changed = json!({ "changed": true });
    let calls = ["check", "lint", "spell", "format"].map(|tool| (tool, changed.clone()));
    for answer in &answers(project.path(), &calls)[1..] {
        let note = &answer["result"]["structuredContent"]["note"];
        assert!(note.to_string().contains("no file changed"), "{answer}");
    }
    std::fs::write(project.path().join("b.py"), "import os\n").unwrap();
    for answer in &answers(project.path(), &calls)[1..] {
        let content = &answer["result"]["structuredContent"];
        assert!(content.get("note").is_none(), "{answer}");
    }
}

#[test]
fn a_call_for_changed_files_counts_what_the_call_before_it_changed() {
    let project = project(&[("a.py", b"import os\nx  =  1\n")]);
    commit_all(project.path());
    let changed = json!({ "changed": true });
    let calls = [
        ("format", json!({})),
        ("lint", changed.clone()),
        ("check", changed),
        ("format", json!({ "changed": true, "dry_run": true })),
    ];
    let answers = answers(project.path(), &calls);
    for answer in &answers[2..] {
        let content = &answer["result"]["structuredContent"];
        assert!(content.get("note").is_none(), "{answer}");
    }
    let linted = &answers[2]["result"]["structuredContent"];
    assert_eq!(linted["files_checked"], 1, "{linted}");
    assert_eq!(linted["diagnostics"][0]["rule"], "ruff/F401", "{linted}");
}

#[test]
fn long_texts_to_translate_come_in_parts() {
    let text = "A long sentence. ".repeat(60);
    let messages: serde_json::Map<String, Value> = (0..150)
        .map(|at| (format!("key{at:03}"), json!(text)))
        .collect();
    let english = serde_json::to_vec_pretty(&messages).unwrap();
    let project = project(&[("locales/en.json", &english), ("locales/fr.json", b"{}\n")]);
    let answers = answers(project.path(), &[("i18n_missing", json!({}))]);
    let content = &answers[1]["result"]["structuredContent"];
    let items = content["items"].as_array().unwrap();
    assert_eq!(content["total"], 150);
    assert!((1..150).contains(&items.len()), "{}", items.len());
    assert!(content.to_string().len() < 45_000);
}

#[test]
fn lint_counts_the_files_of_languages_without_a_linter() {
    let project = project(&[
        ("a.py", b"print(1)\n"),
        ("a.cs", b"class A { void f( {\n"),
        ("b.cs", b"class B {}\n"),
        ("src/a.lua", b"function f( {\n"),
        ("vendor/b.lua", b"x = 1\n"),
        ("gen/c.lua", b"x = 1\n"),
        (".raspignore", b"gen/\n"),
    ]);
    let told = "Did not lint 3 files in languages without a linter in rasp: 2 .cs, 1 .lua";
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .current_dir(project.path())
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{shown}");
        assert!(shown.contains(told), "{shown}");
    }
    let calls = [("lint", json!({})), ("check", json!({}))];
    let answers = answers(project.path(), &calls);
    let notes = |at: usize| &answers[at]["result"]["structuredContent"]["notes"];
    let of_lint = notes(1).as_array().unwrap();
    assert!(of_lint.contains(&json!(told)), "{answers:?}");
    assert!(notes(2).as_array().is_none_or(Vec::is_empty), "{answers:?}");
}
