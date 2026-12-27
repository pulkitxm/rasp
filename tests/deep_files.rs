#![cfg(feature = "js")]

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const LEVELS: usize = 60_000;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (file, text) in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn printed(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|text| String::from_utf8_lossy(text))
        .concat()
}

#[test]
fn patterns_that_are_too_deep_are_named_and_the_rest_is_linted() {
    let groups = |open: &str, close: &str| open.repeat(900_000) + "a" + &close.repeat(900_000);
    let literal = format!("x = /{}/;\n", groups("(", ")"));
    let text = format!("x = new RegExp(\"{}\");\n", groups("(", ")"));
    let escaped = format!("x = RegExp('{}');\n", groups("\\050", "\\051"));
    let dir = project(&[
        ("literal.js", &literal),
        ("text.js", &text),
        ("escaped.js", &escaped),
        ("flat.js", "debugger;\n"),
    ]);
    let output = rasp(dir.path(), &["lint", "--format", "json"], "");
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    let reason = "nested more than 20000 levels deep, too deep to lint";
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut refused: Vec<&str> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["message"] == reason)
        .map(|one| one["path"].as_str().unwrap())
        .collect();
    refused.sort_unstable();
    assert_eq!(refused, ["escaped.js", "literal.js", "text.js"], "{text}");
    assert!(text.contains("no-debugger"), "{text}");
}

#[test]
fn a_refused_script_that_is_only_imported_changes_no_exit_code() {
    let deep = format!(
        "export default {}1{};\n",
        "[".repeat(LEVELS),
        "]".repeat(LEVELS)
    );
    let cases = "case c: b();\n".repeat(100_000);
    let large = format!("export default 1;\nswitch (a) {{\n{cases}}}\n");
    let page = "import deep from \"./deep.js\";\nimport large from \"./large.js\";\n\
                console.log(deep, large);\n";
    let config = "{ \"plugins\": [\"import\"], \"rules\": { \"import/default\": \"error\" } }\n";
    let dir = project(&[
        ("a.js", page),
        ("deep.js", &deep),
        ("large.js", &large),
        (".oxlintrc.json", config),
    ]);
    for (args, code) in [(["lint", "a.js"], 0), (["lint", "."], 2)] {
        let output = rasp(dir.path(), &args, "");
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {text}");
        assert_eq!(text.contains("too deep to lint"), code == 2, "{text}");
        assert_eq!(text.contains("too large to lint"), code == 2, "{text}");
    }
}

#[test]
fn deep_python_is_named_and_the_rest_is_linted() {
    let dir = project(&[
        ("nots.py", &format!("x = {}a\n", "not ".repeat(40_000))),
        (
            "brackets.py",
            &format!("x = {}{}\n", "[".repeat(40_000), "]".repeat(40_000)),
        ),
        ("flat.py", "import os\n"),
    ]);
    let output = rasp(dir.path(), &["lint", "--format", "json"], "");
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    let reason = "nested more than 10000 levels deep, too deep to lint";
    assert_eq!(text.matches(reason).count(), 2, "{text}");
    assert!(text.contains("F401"), "{text}");
    let deep = format!("x = {}a\n", "not ".repeat(40_000));
    let output = rasp(
        dir.path(),
        &["lint", "--fix", "--stdin-filename", "a.py", "-"],
        &deep,
    );
    let text = printed(&output);
    assert_eq!(output.status.code(), Some(1), "{text:.300}");
    assert!(text.contains(&deep) && text.contains(reason), "{text:.300}");
}

#[test]
fn no_mode_of_lint_passes_over_deep_python() {
    let dir = project(&[("a.py", &format!("x = {}a\n", "not ".repeat(40_000)))]);
    let reason = "nested more than 10000 levels deep, too deep to lint";
    for flag in ["--diff", "--fix-only", "--add-noqa"] {
        let output = rasp(dir.path(), &["lint", flag, "."], "");
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(2), "{flag}: {text}");
        assert!(text.contains(reason), "{flag}: {text}");
    }
}

#[test]
fn brackets_in_the_strings_of_flat_data_are_no_nesting() {
    let entry = "  { \"text\": \":( :( :( :( :( :( :( :(\" }";
    let data = format!("[\n{}\n]\n", vec![entry; 40_000].join(",\n"));
    let dir = project(&[("a.json", &data)]);
    let output = rasp(dir.path(), &["fmt", "--check", "."], "");
    let text = printed(&output);
    assert!(!text.contains("levels deep"), "{text:.300}");
}

#[test]
fn a_deep_script_does_not_stop_the_doctor() {
    let deep = |levels: usize| format!("x = {}{};\n", "[".repeat(levels), "]".repeat(levels));
    let dir = project(&[
        ("package.json", "{ \"name\": \"a\" }\n"),
        ("a.js", &deep(3000)),
        ("b.js", &deep(30_000)),
        ("c.js", &format!("x = {}a;\n", "a + ".repeat(60_000))),
    ]);
    let output = rasp(dir.path(), &["doctor"], "");
    let text = printed(&output);
    assert!(output.status.code().is_some_and(|code| code < 3), "{text}");
}

#[test]
#[cfg(target_os = "linux")]
fn a_limited_address_space_is_enough_for_an_ordinary_project() {
    let dir = project(&[
        ("a.js", "debugger;\n"),
        ("b.py", "import os\n"),
        ("c.json", "{ \"a\": 1 }\n"),
    ]);
    for limit in [
        "-v 3000000",
        "-v 4000000",
        "-v 6000000",
        "-v 16000000",
        "-d 3000000",
        "-d 8000000",
    ] {
        for (command, expected) in [
            ("fmt --check .", 0),
            ("lint --threads 4 .", 1),
            ("check .", 0),
        ] {
            let output = Command::new("sh")
                .arg("-c")
                .arg(format!("ulimit {limit} && exec \"$0\" {command}"))
                .arg(env!("CARGO_BIN_EXE_rasp"))
                .env("RAYON_NUM_THREADS", "4")
                .current_dir(dir.path())
                .output()
                .unwrap();
            let text = printed(&output);
            assert_eq!(
                output.status.code(),
                Some(expected),
                "{limit} {command}: {text}"
            );
        }
    }
}

fn translated(levels: usize) -> tempfile::TempDir {
    let source = format!(
        "import {{ t }} from \"i18next\";\nt(\"a\");\nx = {}1{};\n",
        "[".repeat(levels),
        "]".repeat(levels)
    );
    project(&[
        (
            "package.json",
            "{\"name\":\"a\",\"dependencies\":{\"i18next\":\"1\"}}\n",
        ),
        ("locales/en.json", "{ \"a\": \"x\" }\n"),
        ("locales/de.json", "{ \"b\": \"y\" }\n"),
        ("src/a.js", &source),
    ])
}

#[test]
fn translations_are_checked_next_to_deep_scripts() {
    for levels in [3_000, 19_000, LEVELS] {
        let dir = translated(levels);
        let output = rasp(dir.path(), &["i18n", "check"], "");
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(1), "{levels}: {text}");
        assert!(text.contains("i18n/missing-key"), "{levels}: {text}");
        assert_eq!(
            text.contains("warning: src/a.js is nested more than 20000 levels deep"),
            levels > 20_000,
            "{levels}: {text}"
        );
    }
}

#[test]
fn the_mcp_server_checks_translations_next_to_deep_scripts() {
    for levels in [3_000, LEVELS] {
        let dir = translated(levels);
        let input: String = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"i18n_check","arguments":{}}}),
        ]
        .map(|message| format!("{message}\n"))
        .concat();
        let output = rasp(dir.path(), &["mcp"], &input);
        let text = printed(&output);
        assert!(output.status.success(), "{levels}: {text}");
        let answer: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
        assert_eq!(
            answer["result"]["structuredContent"]["errors"], 1,
            "{levels}: {text}"
        );
    }
}

#[test]
fn a_deep_config_file_is_an_error_and_not_an_abort() {
    let config = |levels: usize| {
        format!(
            "module.exports = {{ a: {}1{}, singleQuote: true }};\n",
            "[".repeat(levels),
            "]".repeat(levels)
        )
    };
    for levels in [3_000, LEVELS] {
        let dir = project(&[
            ("prettier.config.cjs", &config(levels)),
            ("a.js", "a = \"b\"\n"),
        ]);
        let output = rasp(dir.path(), &["fmt", "a.js"], "");
        let text = printed(&output);
        assert_eq!(output.status.code(), Some(2), "{levels}: {text}");
        assert!(text.contains("prettier.config.cjs"), "{levels}: {text}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.js")).unwrap(),
            "a = \"b\"\n"
        );
    }
}

fn frame(message: &Value) -> String {
    let text = message.to_string();
    format!("Content-Length: {}\r\n\r\n{text}", text.len())
}

fn next_message(output: &mut impl Read, wanted: impl Fn(&Value) -> bool) -> Value {
    loop {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            output.read_exact(&mut byte).unwrap();
            head.extend(byte);
        }
        let head = String::from_utf8(head).unwrap();
        let length = head.trim().rsplit(' ').next().unwrap().parse().unwrap();
        let mut body = vec![0; length];
        output.read_exact(&mut body).unwrap();
        let message: Value = serde_json::from_slice(&body).unwrap();
        if wanted(&message) {
            return message;
        }
    }
}

fn next_diagnostics(output: &mut impl Read) -> Value {
    let published = |message: &Value| message["method"] == "textDocument/publishDiagnostics";
    next_message(output, published)["params"]["diagnostics"].take()
}

#[test]
fn the_language_server_names_a_deep_file_and_goes_on() {
    let dir = project(&[("a.js", "a;\n")]);
    let deep = format!("x = {}1{};\n", "[".repeat(LEVELS), "]".repeat(LEVELS));
    let root = url::Url::from_directory_path(dir.path()).unwrap();
    let file = root.join("a.js").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--lsp"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let mut send = |message: Value| input.write_all(frame(&message).as_bytes()).unwrap();
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":root,"capabilities":{},"workspaceFolders":[{"uri":root,"name":"a"}]}}),
    );
    drop(next_message(&mut output, |message| message["id"] == 1));
    send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}));
    send(
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":file,"languageId":"javascript","version":1,"text":deep}}}),
    );
    let found = next_diagnostics(&mut output);
    assert_eq!(
        found[0]["message"], "nested more than 20000 levels deep, too deep to lint",
        "{found}"
    );
    send(
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":file,"version":2},"contentChanges":[{"text":"debugger;\n"}]}}),
    );
    let found = next_diagnostics(&mut output);
    assert_eq!(found[0]["code"], "eslint(no-debugger)", "{found}");
    send(json!({"jsonrpc":"2.0","id":2,"method":"shutdown"}));
    send(json!({"jsonrpc":"2.0","method":"exit"}));
    assert!(child.wait().unwrap().success());
}
