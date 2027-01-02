#[path = "lsp/client.rs"]
mod client;
#[cfg(unix)]
#[path = "support/running.rs"]
mod running;

use std::path::Path;

use client::{Client, apply, apply_as, cli, everywhere, modern, project, slice, uri};
#[cfg(unix)]
use running::runs;
use serde_json::{Value, json};

const MARK: char = '\u{feff}';
#[cfg(unix)]
const FAKE_CARGO: &str = "case \"$1\" in\nlocate-project) echo \"$PWD/Cargo.toml\"; exit ;;\nmetadata) exec cargo \"$@\" ;;\nesac\n";
#[cfg(unix)]
const CARGO_TOML: &str =
    "[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[lib]\npath = \"src/a.rs\"\n";
const NOISY_PYTHON: &str = "import os\nx = 1 \nprint(f\"a teh word\")\n";

fn rules(diagnostics: &[Value]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|item| item["code"].as_str().unwrap())
        .collect()
}

fn from_cli(dir: &Path, name: &str) -> Vec<(String, u64, u64, String, u64)> {
    let mut found = Vec::new();
    for command in ["check", "lint", "spell"] {
        let output = cli(dir, &[command, "--format", "json", name]);
        if output.stdout.is_empty() {
            continue;
        }
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        for item in report["diagnostics"].as_array().unwrap() {
            found.push((
                item["rule"].as_str().unwrap().to_owned(),
                item["line"].as_u64().unwrap() - 1,
                item["column"].as_u64().unwrap() - 1,
                item["message"].as_str().unwrap().to_owned(),
                if item["severity"] == "error" { 1 } else { 2 },
            ));
        }
    }
    found.sort_unstable();
    found
}

fn from_server(diagnostics: &[Value]) -> Vec<(String, u64, u64, String, u64)> {
    let mut found: Vec<_> = diagnostics
        .iter()
        .map(|item| {
            (
                item["code"].as_str().unwrap().to_owned(),
                item["range"]["start"]["line"].as_u64().unwrap(),
                item["range"]["start"]["character"].as_u64().unwrap(),
                item["message"].as_str().unwrap().to_owned(),
                item["severity"].as_u64().unwrap(),
            )
        })
        .collect();
    found.sort_unstable();
    found
}

const SAMPLES: &[(&str, &str)] = &[
    ("a.py", NOISY_PYTHON),
    (
        "b.ts",
        "const a = 1;\nvar b = 2;\nif (a == b) {\n  debugger;\n}\n// a recieve note \n",
    ),
    (
        "c.jsx",
        "export const C = () => {\n  console.log('x');\n  return <img src='a.png' />;\n};\n",
    ),
    ("d.sql", "select a,b from t where a = 1\n"),
    ("e.md", "# Title  \n\nteh text\n"),
    ("f.json", "{\"a\": 1, \"a\": 2}\n"),
    ("g.yml", "a: 1 \nb: 2\n"),
    ("h.toml", "a = 1 \n"),
    (
        "i.vue",
        "<template><p>teh</p></template>\n<script>\nlet a = 1;\ndebugger;\n</script>\n",
    ),
    ("j.css", "a { color: red; } \n"),
    ("k.rs", "fn main() {\n    dbg!(1);\n}\n"),
    ("empty.py", ""),
    ("broken.py", "def f(:\n"),
    ("broken.ts", "const = ;\n"),
    ("crlf.py", "import os\r\nx = 1 \r\n"),
    ("no_newline.py", "import os"),
    ("sub dir/a b.py", "import sys\n"),
    ("manage", "#!/usr/bin/env python3\nimport os\n"),
    ("serve", "#!/usr/bin/env node\ndebugger;\n"),
];

#[test]
fn findings_match_the_command_line() {
    let dir = project(SAMPLES);
    let mut client = Client::start(dir.path(), &modern());
    let mut total = 0;
    for (name, text) in SAMPLES {
        if *name == "k.rs" {
            continue;
        }
        let path = dir.path().join(name);
        client.open(&path, text);
        let found = from_server(&client.published(&path, 1));
        total += found.len();
        assert_eq!(found, from_cli(dir.path(), name), "{name}");
    }
    assert!(total > 20, "only {total} findings, so little was compared");
    assert_eq!(client.stop(), Some(0));
}

#[cfg(target_os = "linux")]
#[test]
fn files_below_a_folder_that_is_not_text_are_checked() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = project(&[]);
    let folder = dir
        .path()
        .join(std::ffi::OsStr::from_bytes(b"folder\xe9 \xff"));
    std::fs::create_dir_all(&folder).unwrap();
    let mut client = Client::start(&folder, &modern());
    for (name, text) in &SAMPLES[..4] {
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        client.open(&path, text);
        let found = from_server(&client.published(&path, 1));
        assert!(!found.is_empty(), "{name}");
        assert_eq!(found, from_cli(&folder, name), "{name}");
    }
    let edits = client.format(&folder.join("a.py")).unwrap();
    assert!(!edits.as_array().unwrap().is_empty(), "{edits}");
    assert_eq!(client.stop(), Some(0));
}

#[test]
fn an_unsaved_buffer_is_what_gets_checked() {
    let dir = project(&[("a.py", "x = 1\n"), ("b.ts", "let a = 1;\nexport { a };\n")]);
    let mut client = Client::start(dir.path(), &json!({}));
    let path = dir.path().join("a.py");
    client.open(&path, "x = 1\n");
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    client.replace(&path, 2, NOISY_PYTHON);
    let found = client.published(&path, 2);
    assert!(rules(&found).contains(&"ruff/F401"), "{found:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x = 1\n");
    let script = dir.path().join("b.ts");
    client.open(&script, "debugger;\n");
    let found = client.published(&script, 1);
    assert!(
        rules(&found).contains(&"oxlint/eslint/no-debugger"),
        "{found:?}"
    );
    client.replace(&path, 3, "x = 1\n");
    assert_eq!(client.published(&path, 3), Vec::<Value>::new());
}

#[test]
fn a_deeply_nested_script_is_checked_on_large_stacks() {
    let dir = project(&[("deep.js", "")]);
    let mut client = Client::start(dir.path(), &modern());
    let path = dir.path().join("deep.js");
    let deep = format!("{}{}", "[".repeat(6_000), "]".repeat(6_000));
    client.open(&path, &format!("export const deep = {deep};\ndebugger;\n"));
    let found = client.published(&path, 1);
    assert_eq!(
        rules(&found),
        ["debug-leftovers", "oxlint/eslint/no-debugger"]
    );
}

#[test]
fn typing_quickly_publishes_the_last_version() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let mut client = Client::start(dir.path(), &json!({}));
    let path = dir.path().join("a.py");
    client.open(&path, "");
    let text = "import os\nimport sys\n";
    for (at, c) in text.char_indices() {
        let before = text.get(..at).unwrap();
        let line = before.matches('\n').count();
        let character = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
        let place = json!({ "line": line, "character": character });
        client.change(
            &path,
            i64::try_from(at).unwrap() + 2,
            &json!([{ "range": { "start": place, "end": place }, "text": c.to_string() }]),
        );
    }
    let last = i64::try_from(text.len()).unwrap() + 1;
    let found = client.published(&path, last);
    assert_eq!(rules(&found), ["ruff/F401", "ruff/F401"]);
}

#[test]
fn positions_count_utf16_by_default_and_utf8_when_offered() {
    let text = "a = 1; b = '\u{1f600}\u{6f22}\u{5b57}'; import os\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &modern());
    client.open(&path, text);
    let found = client.published(&path, 1);
    let unused = found
        .iter()
        .find(|item| item["code"] == "ruff/F401")
        .unwrap();
    assert_eq!(slice(text, &unused["range"]), "os");
    assert_eq!(unused["range"]["start"]["character"], 26);
    let offered = json!({ "general": { "positionEncodings": ["utf-16", "utf-8"] } });
    let mut client = Client::start(dir.path(), &offered);
    assert_eq!(client.ready()["capabilities"]["positionEncoding"], "utf-8");
    client.open(&path, text);
    let found = client.published(&path, 1);
    let unused = found
        .iter()
        .find(|item| item["code"] == "ruff/F401")
        .unwrap();
    assert_eq!(unused["range"]["start"]["character"], 32);
    let edits = client.format(&path).unwrap();
    let updated = apply_as(text, &edits, char::len_utf8);
    assert!(
        updated.contains("\"\u{1f600}\u{6f22}\u{5b57}\"\n"),
        "{updated}"
    );
}

#[test]
fn formatting_matches_the_command_line_and_is_stable() {
    let files = [
        ("a.py", "x = {  'a':1 }\r\ny=2"),
        ("b.ts", "const  a = '\u{1f600}' ;\nlet b=[1,2]\n"),
        ("c.json", "{\"a\":1,\n\n\"b\":[1,2]}"),
        ("d.css", "a{color:red}"),
        ("e.md", "* a\n* b\n"),
        ("f.yml", "a:   1\n"),
        ("g.toml", "a   =   1\n"),
        ("sp ace.html", "<div   ><p>a</p>   </div>\n"),
        ("h.hbs", "<p   >{{a   \"b\"}}</p>"),
        ("i.handlebars", "<p   >{{#if a}}b{{/if}}</p>\n"),
        ("pre-commit", "#!/bin/sh\necho   1\n"),
        ("manage", "#!/usr/bin/env python3\nx  =  1\n"),
        ("serve", "#!/usr/bin/env node\nconst  a=1\n"),
        ("task", "#!/usr/bin/env ruby\nputs  'a'\n"),
    ];
    let dir = project(&files);
    let mut client = Client::start(dir.path(), &json!({}));
    for (name, text) in files {
        let path = dir.path().join(name);
        client.open(&path, text);
        let edits = client.format(&path).unwrap();
        let updated = apply(text, &edits);
        client.replace(&path, 2, &updated);
        assert_eq!(client.format(&path).unwrap(), json!([]), "{name}");
        let output = cli(dir.path(), &["fmt", name]);
        assert!(output.status.success(), "{name}");
        assert_eq!(updated, std::fs::read_to_string(&path).unwrap(), "{name}");
        assert_ne!(updated, text, "{name}");
    }
}

#[test]
fn broken_code_is_refused_and_left_alone() {
    let dir = project(&[("a.py", ""), ("b.ts", "")]);
    let mut client = Client::start(dir.path(), &json!({}));
    for (name, text) in [("a.py", "def f(:\n"), ("b.ts", "const = ;\n")] {
        let path = dir.path().join(name);
        client.open(&path, text);
        let error = client.format(&path).unwrap_err();
        assert_eq!(error["code"], -32803, "{error}");
        assert!(!error["message"].as_str().unwrap().is_empty(), "{error}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }
}

#[test]
fn a_range_is_formatted_alone() {
    let text = "a   =   1\nb   =   2\nc   =   3\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    let edits = client
        .ask(
            "textDocument/rangeFormatting",
            &json!({
                "textDocument": { "uri": uri(&path) },
                "range": { "start": { "line": 1, "character": 0 }, "end": { "line": 2, "character": 0 } },
                "options": { "tabSize": 2, "insertSpaces": true },
            }),
        )
        .unwrap();
    assert_eq!(apply(text, &edits), "a   =   1\nb = 2\nc   =   3\n");
}

#[test]
fn a_range_in_a_file_with_windows_line_endings_leaves_the_far_lines_alone() {
    let many = "para\r\n\r\n".repeat(20);
    let text = format!("x\r\n\r\n1) x\r\n2) y\r\n\r\n{many}* far\r\n\r\n\r\n");
    let dir = project(&[("a.md", &text)]);
    let path = dir.path().join("a.md");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &text);
    let params = |last: u32| {
        json!({
            "textDocument": { "uri": uri(&path) },
            "range": { "start": { "line": 2, "character": 0 }, "end": { "line": last, "character": 0 } },
            "options": { "tabSize": 2, "insertSpaces": true },
        })
    };
    for last in [3, 4] {
        let edits = client.ask("textDocument/rangeFormatting", &params(last));
        let updated = apply(&text, &edits.unwrap());
        assert_eq!(
            updated.replace("\r\n", "\n"),
            text.replace("1) x\r\n2) y", "1. x\r\n2. y")
                .replace("\r\n", "\n")
        );
        let far = format!("{many}* far\r\n\r\n\r\n");
        assert!(updated.ends_with(&far), "{updated:?}");
    }
}

#[test]
fn a_range_that_ends_on_a_wide_character_stays_alone() {
    let text = "const  a = 1 // \u{e9}\nconst  b = 2\nconst  c = 3\n";
    let dir = project(&[("a.ts", text)]);
    let path = dir.path().join("a.ts");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    let edits = client
        .ask(
            "textDocument/rangeFormatting",
            &json!({
                "textDocument": { "uri": uri(&path) },
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 17 } },
                "options": { "tabSize": 2, "insertSpaces": true },
            }),
        )
        .unwrap();
    let updated = apply(text, &edits);
    assert!(updated.starts_with("const a = 1"), "{updated}");
    assert!(
        updated.ends_with("\nconst  b = 2\nconst  c = 3\n"),
        "{updated}"
    );
}

fn edits_of(action: &Value, path: &Path) -> Value {
    let change = &action["edit"]["documentChanges"][0];
    assert_eq!(change["textDocument"]["uri"], uri(path).as_str());
    change["edits"].clone()
}

#[test]
fn every_fix_is_offered_and_fix_all_matches_the_command_line() {
    let files = [
        ("a.py", "import os\nx = 1 \n"),
        (
            "b.ts",
            "const a = 1;\nif (!!a) {\n  debugger;\n}\n\u{200b}\n",
        ),
        ("d.sql", "select a from t where a = 1 \n"),
        ("web/a.py", "import os\nx = 1 \n"),
        (
            "web/b.ts",
            "const a = 1;\nif (!!a) {\n  debugger;\n}\n\u{200b}\n",
        ),
    ];
    let own = [("web/rasp.toml", "[rules]\ntodo-comments = \"off\"\n")];
    let dir = project(&[&files[..], &own[..]].concat());
    let mut client = Client::start(dir.path(), &modern());
    for (name, text) in files {
        let path = dir.path().join(name);
        client.open(&path, text);
        let found = client.published(&path, 1);
        let quick = client.actions(&path, &everywhere(), &["quickfix"]);
        assert!(!quick.is_empty(), "{name}: {found:?}");
        for action in &quick {
            assert_eq!(action["kind"], "quickfix");
            assert_ne!(apply(text, &edits_of(action, &path)), text, "{action}");
            assert!(found.contains(&action["diagnostics"][0]), "{action}");
        }
        let all = client.actions(&path, &everywhere(), &["source.fixAll"]);
        assert_eq!(all.len(), 1, "{name}: {all:?}");
        let fixed = client.ask("codeAction/resolve", &all[0]).unwrap();
        let updated = apply(text, &edits_of(&fixed, &path));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        for command in ["lint", "check"] {
            drop(cli(dir.path(), &[command, "--fix", name]));
        }
        assert_eq!(updated, std::fs::read_to_string(&path).unwrap(), "{name}");
        assert_ne!(updated, text, "{name}");
    }
}

#[test]
fn an_editor_that_cannot_resolve_gets_the_whole_edit() {
    let text = "import os\nx = 1\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    let all = client.actions(&path, &everywhere(), &["source.fixAll.rasp"]);
    let edits = &all[0]["edit"]["changes"][uri(&path)];
    assert_eq!(apply(text, edits), "x = 1\n");
}

#[test]
fn config_edits_take_effect_at_once() {
    let text = "import os\n";
    let dir = project(&[("a.py", text), ("ruff.toml", "")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
    let config = dir.path().join("ruff.toml");
    std::fs::write(&config, "[lint]\nignore = [\"F401\"]\n").unwrap();
    client.tell(
        "workspace/didChangeWatchedFiles",
        &json!({ "changes": [{ "uri": uri(&config), "type": 2 }] }),
    );
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    std::fs::write(&config, "").unwrap();
    client.save(&config);
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
}

fn is_changed_elsewhere(client: &mut Client, path: &Path) {
    client.tell(
        "workspace/didChangeWatchedFiles",
        &json!({ "changes": [{ "uri": uri(path), "type": 2 }] }),
    );
}

#[test]
fn a_file_that_chooses_the_sql_dialect_takes_effect_at_once() {
    let text = "SELECT `name` FROM `shop`;\n";
    let of =
        |engine: &str| format!("version: \"2\"\nsql:\n  - engine: {engine}\n    schema: a.sql\n");
    let dir = project(&[("a.sql", text), ("sqlc.yaml", &of("postgresql"))]);
    let path = dir.path().join("a.sql");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(rules(&client.published(&path, 1)), ["rasp/unchecked"]);
    let config = dir.path().join("sqlc.yaml");
    std::fs::write(&config, of("mysql")).unwrap();
    is_changed_elsewhere(&mut client, &config);
    let found = client.published(&path, 1);
    assert!(!rules(&found).contains(&"rasp/unchecked"), "{found:?}");
}

#[cfg(unix)]
#[test]
fn the_compile_commands_that_a_build_writes_take_effect_at_once() {
    use std::os::unix::fs::PermissionsExt as _;
    let text = "#include \"dep.h\"\nint a = DEP;\n";
    let dir = project(&[("main.c", text), ("inc/dep.h", "#define DEP 1\n")]);
    let tools = tempfile::tempdir().unwrap();
    let tidy = tools.path().join("clang-tidy");
    let path = dir.path().join("main.c");
    std::fs::write(
        &tidy,
        format!(
            "#!/bin/sh\ncase \"$*\" in *' -p '*) exit 0;; esac\necho \"{}:1:10: error: 'dep.h' file not found [clang-diagnostic-error]\"\nexit 1\n",
            path.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tidy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let env = [("RASP_CLANG_TIDY", tidy.as_path())];
    let mut client = Client::start_with(dir.path(), &json!({}), &env);
    client.open(&path, text);
    while client.published(&path, 1).is_empty() {}
    let database = dir.path().join("build/compile_commands.json");
    std::fs::create_dir_all(dir.path().join("build")).unwrap();
    std::fs::write(
        &database,
        json!([{ "directory": dir.path(), "file": "main.c", "command": "cc -Iinc -c main.c" }])
            .to_string(),
    )
    .unwrap();
    is_changed_elsewhere(&mut client, &database);
    while !client.published(&path, 1).is_empty() {}
}

#[test]
fn a_broken_config_is_reported_and_never_clean() {
    let dir = project(&[("a.py", "x = 1\n"), ("rasp.toml", "nonsense = [\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "x = 1\n");
    let found = client.published(&path, 1);
    assert!(rules(&found).contains(&"rasp/unchecked"), "{found:?}");
}

#[test]
fn a_setting_that_ruff_does_not_know_is_named() {
    let dir = project(&[
        ("a.py", "import os\n"),
        ("rasp.toml", "[lint.python]\nbogus = 1\n"),
    ]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "import os\n");
    let found = client.published(&path, 1);
    assert_eq!(rules(&found), ["rasp/unchecked"]);
    let message = found[0]["message"].as_str().unwrap();
    assert!(message.contains("unknown field `bogus`"), "{message}");
}

#[test]
fn each_folder_uses_its_own_config() {
    let one = project(&[
        ("a.py", "import os\n"),
        ("ruff.toml", "[lint]\nignore = [\"F401\"]\n"),
    ]);
    let two = project(&[("a.py", "import os\n")]);
    let mut client = Client::start(one.path(), &json!({}));
    client.tell(
        "workspace/didChangeWorkspaceFolders",
        &json!({ "event": { "added": [{ "uri": uri(two.path()), "name": "two" }], "removed": [] } }),
    );
    let (first, second) = (one.path().join("a.py"), two.path().join("a.py"));
    client.open(&first, "import os\n");
    client.open(&second, "import os\n");
    assert_eq!(client.published(&first, 1), Vec::<Value>::new());
    assert_eq!(rules(&client.published(&second, 1)), ["ruff/F401"]);
}

#[test]
fn closing_a_file_clears_its_findings() {
    let dir = project(&[("a.py", "import os\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "import os\n");
    assert_eq!(client.published(&path, 1).len(), 1);
    client.tell(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": uri(&path) } }),
    );
    let cleared = client.wait(|message| {
        message["method"] == "textDocument/publishDiagnostics"
            && message["params"].get("version").is_none()
    });
    assert_eq!(cleared["params"]["diagnostics"], json!([]));
}

#[test]
fn a_byte_order_mark_moves_nothing() {
    let text = "\u{feff}import os\nx = 1 \n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &modern());
    client.open(&path, text);
    let found = client.published(&path, 1);
    let unused = found
        .iter()
        .find(|item| item["code"] == "ruff/F401")
        .unwrap();
    assert_eq!(slice(text, &unused["range"]), "os");
    let quick = client.actions(&path, &unused["range"], &["quickfix"]);
    let removal = quick
        .iter()
        .find(|action| action["diagnostics"][0]["code"] == "ruff/F401")
        .unwrap();
    let updated = apply(text, &edits_of(removal, &path));
    assert_eq!(updated, "\u{feff}x = 1 \n");
}

#[test]
fn protocol_edges_are_answered() {
    let dir = project(&[("a.py", "import os\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::spawn(dir.path());
    let early = client
        .ask("textDocument/formatting", &json!({}))
        .unwrap_err();
    assert_eq!(early["code"], -32002);
    drop(client);
    let mut client = Client::start(dir.path(), &json!({}));
    let unknown = client.ask("rasp/nothing", &json!({})).unwrap_err();
    assert_eq!(unknown["code"], -32601);
    let invalid = client
        .ask("textDocument/formatting", &json!({ "a": 1 }))
        .unwrap_err();
    assert_eq!(invalid["code"], -32602);
    assert_eq!(client.format(&path).unwrap_err()["code"], -32602);
    client.tell("rasp/nothing", &json!({}));
    client.tell("$/setTrace", &json!({ "value": "off" }));
    client.replace(&path, 2, "never opened");
    client.open(&path, "import os\n");
    client.change(
        &path,
        2,
        &json!([{
            "range": {
                "start": { "line": 700, "character": 9000 },
                "end": { "line": 4_000_000_000_u32, "character": 4_000_000_000_u32 },
            },
            "text": "import sys\n",
        }]),
    );
    let found = client.published(&path, 2);
    assert_eq!(rules(&found), ["ruff/F401", "ruff/F401"]);
    assert_eq!(
        client.actions(
            &path,
            &json!({
                "start": { "line": 500, "character": 9000 },
                "end": { "line": 400, "character": 0 },
            }),
            &["source.organizeImports"]
        ),
        Vec::<Value>::new()
    );
    assert_eq!(client.ask("shutdown", &Value::Null), Ok(Value::Null));
    let late = client.ask("textDocument/hover", &json!({})).unwrap_err();
    assert_eq!(late["code"], -32600);
    client.tell("exit", &Value::Null);
    assert_eq!(client.code(), Some(0));
}

#[test]
fn leaving_without_shutdown_is_an_error_exit() {
    let dir = project(&[]);
    let mut client = Client::start(dir.path(), &json!({}));
    client.tell("exit", &Value::Null);
    assert_eq!(client.code(), Some(1));
    let mut client = Client::start(dir.path(), &json!({}));
    client.hang_up();
    assert_eq!(client.code(), Some(1));
}

#[test]
fn a_cancelled_request_is_answered_as_cancelled() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &"x  =  1\n".repeat(20_000));
    let id = client.begin(
        "textDocument/formatting",
        &json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } }),
    );
    client.tell("$/cancelRequest", &json!({ "id": id }));
    assert_eq!(client.finish(id).unwrap_err()["code"], -32800);
}

#[test]
fn an_id_can_be_used_again_after_it_was_cancelled() {
    let dir = project(&[("a.py", "x  =  1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "x  =  1\n");
    drop(client.published(&path, 1));
    let params = json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } });
    for _ in 0..5 {
        let id = client.begin("textDocument/formatting", &params);
        client.tell("$/cancelRequest", &json!({ "id": id }));
        let again = json!({ "jsonrpc": "2.0", "id": id, "method": "textDocument/formatting", "params": params });
        let again = again.to_string();
        client.raw(format!("Content-Length: {}\r\n\r\n{again}", again.len()).as_bytes());
        assert_eq!(client.finish(id).unwrap_err()["code"], -32800);
        let edits = client.finish(id).unwrap();
        assert_eq!(apply("x  =  1\n", &edits), "x = 1\n");
    }
}

#[test]
fn an_answer_for_an_older_text_is_refused() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &"x  =  1\n".repeat(20_000));
    let id = client.begin(
        "textDocument/formatting",
        &json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } }),
    );
    client.replace(&path, 2, "x  =  1\n");
    assert_eq!(client.finish(id).unwrap_err()["code"], -32801);
}

#[cfg(unix)]
const UNQUOTED: &str = r#"{"comments":[{"file":"a.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"info","code":2086,"message":"Double quote to prevent globbing and word splitting.","fix":null}]}"#;

#[cfg(unix)]
const BACKTICKS: &str = r#"{"comments":[{"file":"a.sh","line":2,"endLine":2,"column":6,"endColumn":12,"level":"style","code":2006,"message":"Use $(...) notation instead of legacy backticks.","fix":{"replacements":[{"line":2,"endLine":2,"column":6,"endColumn":7,"precedence":1,"insertionPoint":"beforeStart","replacement":"$("},{"line":2,"endLine":2,"column":11,"endColumn":12,"precedence":1,"insertionPoint":"beforeStart","replacement":")"}]}}]}"#;

#[cfg(unix)]
fn fake_shellcheck(dir: &Path, found: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("shellcheck");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\ncd '{}'\necho run >> log\nif mv hold held 2> /dev/null; then\nwhile [ -e held ]; do sleep 0.01; done\nfi\necho '{found}'\nexit 1\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn a_mark_in_only_the_editor_or_only_the_file_moves_no_fix_of_an_outside_tool() {
    let plain = "#!/bin/sh\necho `date`\n";
    let marked = format!("{MARK}{plain}");
    let texts = [plain, marked.as_str()];
    for (saved, open) in texts
        .iter()
        .flat_map(|saved| texts.map(|open| (saved, open)))
    {
        let dir = project(&[("a.sh", saved)]);
        let path = dir.path().join("a.sh");
        let tools = tempfile::tempdir().unwrap();
        let tool = fake_shellcheck(tools.path(), BACKTICKS);
        let cache = tools.path().join("cache");
        let mut client = Client::start_with(
            dir.path(),
            &json!({}),
            &[("RASP_SHELLCHECK", &tool), ("RASP_CACHE_DIR", &cache)],
        );
        client.open(&path, open);
        let is_found = |item: &Value| item["code"].as_str().unwrap().contains("SC2006");
        while !client.published(&path, 1).iter().any(is_found) {}
        for only in ["quickfix", "source.fixAll"] {
            let actions = client.actions(&path, &everywhere(), &[only]);
            let edits = &actions[0]["edit"]["changes"][uri(&path)];
            let expected = open.replace("`date`", "$(date)");
            assert_eq!(apply(open, edits), expected, "{saved:?} {open:?} {only}");
        }
    }
}

#[cfg(unix)]
const EDITED: &str = "#!/bin/sh\n# note\necho $1\n";
#[cfg(unix)]
const WHERE_THE_TOOL_ALWAYS_MARKS: &str = "e";

#[cfg(unix)]
struct Shell {
    dir: tempfile::TempDir,
    tools: tempfile::TempDir,
    path: std::path::PathBuf,
    client: Client,
}

#[cfg(unix)]
impl Shell {
    fn open() -> Self {
        let text = "#!/bin/sh\necho $1\n";
        let dir = project(&[("a.sh", text)]);
        let path = dir.path().join("a.sh");
        let tools = tempfile::tempdir().unwrap();
        let tool = fake_shellcheck(tools.path(), UNQUOTED);
        let cache = tools.path().join("cache");
        let mut client = Client::start_with(
            dir.path(),
            &json!({}),
            &[
                ("RASP_SHELLCHECK", &tool),
                ("RASP_CACHE_DIR", &cache),
                ("RASP_PAUSE_SAVES", tools.path()),
            ],
        );
        client.open(&path, text);
        assert_eq!(Self::unquoted(&client.published(&path, 1)), None);
        let found = client.published(&path, 1);
        assert_eq!(slice(text, &Self::unquoted(&found).unwrap()), "$1");
        Self {
            dir,
            tools,
            path,
            client,
        }
    }

    fn unquoted(found: &[Value]) -> Option<Value> {
        let is_shellcheck = |item: &&Value| item["code"].as_str().unwrap().contains("SC2086");
        found
            .iter()
            .find(is_shellcheck)
            .map(|item| item["range"].clone())
    }

    fn edit_until(&mut self, point: &str) -> std::path::PathBuf {
        std::fs::write(self.tools.path().join(point), "").unwrap();
        let start = json!({ "line": 1, "character": 0 });
        self.client.change(
            &self.path,
            2,
            &json!([{ "range": { "start": start, "end": start }, "text": "# note\n" }]),
        );
        assert_eq!(self.marked(), "$1");
        self.wait_for(&format!("{point}.reached"))
    }

    fn wait_for(&self, name: &str) -> std::path::PathBuf {
        let path = self.tools.path().join(name);
        let started = std::time::Instant::now();
        while !path.exists() {
            assert!(started.elapsed() < client::PATIENCE, "never {name}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        path
    }

    fn marked(&mut self) -> String {
        let found = self.client.published(&self.path, 2);
        slice(EDITED, &Self::unquoted(&found).unwrap()).to_owned()
    }

    fn runs_until_the_end(self) -> usize {
        assert_eq!(self.client.stop(), Some(0));
        let log = std::fs::read_to_string(self.tools.path().join("log")).unwrap();
        drop(self.dir);
        log.lines().filter(|line| *line == "run").count()
    }
}

#[cfg(unix)]
#[test]
fn an_outside_tool_reads_the_saved_file_and_its_findings_move_with_edits() {
    let mut shell = Shell::open();
    let old_file_is_read = shell.edit_until("read a saved file");
    std::fs::remove_file(old_file_is_read).unwrap();
    std::fs::write(&shell.path, EDITED).unwrap();
    shell.client.save(&shell.path);
    assert_eq!(shell.marked(), WHERE_THE_TOOL_ALWAYS_MARKS);
    assert_eq!(shell.runs_until_the_end(), 2);
}

#[cfg(unix)]
#[test]
fn a_save_runs_an_outside_tool_again_that_it_stops_but_not_one_that_is_done() {
    for (is_stopped, runs) in [(false, 2), (true, 3)] {
        let mut shell = Shell::open();
        let check_starts = shell.edit_until("reading a saved file");
        std::fs::write(&shell.path, EDITED).unwrap();
        if is_stopped {
            std::fs::write(shell.tools.path().join("hold"), "").unwrap();
        }
        std::fs::remove_file(check_starts).unwrap();
        if is_stopped {
            drop(shell.wait_for("held"));
        } else {
            assert_eq!(shell.marked(), WHERE_THE_TOOL_ALWAYS_MARKS);
        }
        shell.client.save(&shell.path);
        assert_eq!(shell.marked(), WHERE_THE_TOOL_ALWAYS_MARKS);
        assert_eq!(shell.runs_until_the_end(), runs, "{is_stopped}");
    }
}

#[test]
fn a_built_in_linter_that_reads_the_disk_waits_for_the_save() {
    for (name, text, rule) in [
        (
            "main.tf",
            "variable \"unused\" {\n  type = string\n}\n",
            "tflint/terraform_unused_declarations",
        ),
        (
            "a.proto",
            "syntax = \"proto3\";\n\nmessage bad_name {}\n",
            "buf/MESSAGE_PASCAL_CASE",
        ),
    ] {
        let dir = project(&[(name, text)]);
        let path = dir.path().join(name);
        let mut client = Client::start(dir.path(), &json!({}));
        client.open(&path, text);
        let uri = uri(&path);
        let said = client.wait(|message| {
            let found = message["params"]["diagnostics"].as_array();
            message["params"]["uri"] == uri.as_str()
                && found.is_some_and(|found| rules(found).contains(&rule))
        });
        let found = said["params"]["diagnostics"].as_array().unwrap();
        assert_eq!(from_server(found), from_cli(dir.path(), name));
        let typed = format!("\n{text}");
        client.replace(&path, 2, &typed);
        let found = client.published(&path, 2);
        assert!(rules(&found).contains(&rule), "{found:?}");
        std::fs::write(&path, &typed).unwrap();
        client.save(&path);
        let found = client.published(&path, 2);
        assert_eq!(from_server(&found), from_cli(dir.path(), name));
        assert_eq!(client.stop(), Some(0));
    }
}

#[test]
fn a_file_in_a_skipped_folder_stays_quiet_and_says_so() {
    let dir = project(&[
        ("node_modules/a/b.js", "debugger;\n"),
        (".gitignore", "node_modules/\n"),
    ]);
    let path = dir.path().join("node_modules/a/b.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "debugger;\n");
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    let said = client.wait(|message| message["method"] == "window/logMessage");
    assert!(
        said["params"]["message"].as_str().unwrap().contains("skip"),
        "{said}"
    );
}

fn from_project_runs(dir: &Path, name: &str) -> Vec<(String, u64, u64, String, u64)> {
    let whole = |command: &str| {
        let output = cli(dir, &[command, "--format", "json"]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = report["diagnostics"].as_array().unwrap().clone();
        found.into_iter().filter(|item| item["path"] == name)
    };
    let mut found: Vec<_> = ["check", "lint", "spell"]
        .into_iter()
        .flat_map(whole)
        .map(|item| {
            (
                item["rule"].as_str().unwrap().to_owned(),
                item["line"].as_u64().unwrap() - 1,
                item["column"].as_u64().unwrap() - 1,
                item["message"].as_str().unwrap().to_owned(),
                if item["severity"] == "error" { 1 } else { 2 },
            )
        })
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn a_file_left_out_of_spelling_shows_what_a_run_on_the_project_finds() {
    let text = "import os\nx = 'a teh word'\n";
    let dir = project(&[
        ("rasp.toml", "[spell]\nexclude = [\"old/\", \"b.py\"]\n"),
        ("old/a.py", text),
        ("b.py", text),
        ("c.py", text),
        (
            "nested/rasp.toml",
            "root = true\n[spell]\nexclude = [\"d.py\"]\n",
        ),
        ("nested/d.py", text),
    ]);
    let mut client = Client::start(dir.path(), &modern());
    for name in ["old/a.py", "b.py", "c.py", "nested/d.py"] {
        let path = dir.path().join(name);
        client.open(&path, text);
        let found = from_server(&client.published(&path, 1));
        assert_eq!(found, from_project_runs(dir.path(), name), "{name}");
        let is_spelled = rules_of(&found).contains(&"typos");
        assert_eq!(is_spelled, name == "c.py", "{name}: {found:?}");
    }
}

#[test]
fn spelling_reads_an_ignored_file_where_the_settings_say_so() {
    let text = "a teh word\n";
    for (setting, is_spelled) in [
        ("", false),
        ("no_ignore = true", true),
        ("no_ignore_dot = true", true),
        ("no_ignore = true\nno_ignore_dot = false", false),
    ] {
        let dir = project(&[
            ("rasp.toml", &format!("[spell]\n{setting}\n")),
            (".ignore", "a.txt\n"),
            ("a.txt", text),
        ]);
        let path = dir.path().join("a.txt");
        let mut client = Client::start(dir.path(), &modern());
        client.open(&path, text);
        let found = from_server(&client.published(&path, 1));
        assert_eq!(found, from_project_runs(dir.path(), "a.txt"), "{setting}");
        assert_eq!(!found.is_empty(), is_spelled, "{setting}: {found:?}");
    }
}

#[test]
fn a_python_file_left_out_by_a_table_is_not_formatted() {
    let text = "x = {  'a':1 }\n";
    let dir = project(&[
        (
            "rasp.toml",
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n\n[[fmt.overrides]]\nfiles = [\"long/**\"]\noptions = { max_size = 5 }\n",
        ),
        ("old/a.py", text),
        ("long/a.py", text),
        ("a.py", text),
    ]);
    let mut client = Client::start(dir.path(), &json!({}));
    for (name, is_formatted) in [("old/a.py", false), ("long/a.py", false), ("a.py", true)] {
        let path = dir.path().join(name);
        client.open(&path, text);
        let edits = client.format(&path).unwrap();
        let is_changed = edits.as_array().is_some_and(|edits| !edits.is_empty());
        assert_eq!(is_changed, is_formatted, "{name}: {edits}");
    }
}

#[test]
fn max_size_counts_the_text_in_the_editor() {
    let (short, long) = ("x = {  'a':1 }\n", "y = {  'a':1 }\n".repeat(9));
    for name in ["a.py", "a.js"] {
        for (on_disk, in_editor, is_formatted) in [(&*long, short, true), (short, &*long, false)] {
            let config = "[fmt]\nmax_size = 60\n";
            let dir = project(&[("rasp.toml", config), (name, on_disk)]);
            let mut client = Client::start(dir.path(), &json!({}));
            let path = dir.path().join(name);
            client.open(&path, in_editor);
            let edits = client.format(&path).unwrap();
            let is_changed = edits.as_array().is_some_and(|edits| !edits.is_empty());
            assert_eq!(is_changed, is_formatted, "{name}: {edits}");
        }
    }
}

#[test]
fn a_file_shows_what_a_run_on_the_whole_project_finds_in_it() {
    let python = "import os \n";
    let script = "debugger; \n";
    let dir = project(&[
        ("rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        (".ignore", "back.py\nleft.py\nleft.ts\n"),
        (".eslintignore", "old.js\n"),
        (".raspignore", "!back.py\nown/\n"),
        (".gitignore", "node_modules/\n"),
        ("back.py", python),
        ("left.py", python),
        ("left.ts", script),
        ("own/a.js", script),
        ("own/a.py", python),
        ("gen/a.js", script),
        ("gen/a.py", python),
        ("dist/a.py", python),
        ("old.js", script),
        ("build/a.js", script),
        ("coverage/a.ts", script),
        ("vendor/a.js", script),
        ("node_modules/a/b.js", script),
        ("nested/.raspignore", "*.js\n!kept.js\n"),
        ("nested/kept.js", script),
        ("nested/a.js", script),
    ]);
    let mut client = Client::start(dir.path(), &json!({}));
    let mut open = |name: &str| {
        let path = dir.path().join(name);
        client.open(&path, &std::fs::read_to_string(&path).unwrap());
        from_server(&client.published(&path, 1))
    };
    for (name, count) in [
        ("left.py", 0),
        ("left.ts", 1),
        ("own/a.js", 0),
        ("own/a.py", 0),
        ("back.py", 1),
        ("gen/a.js", 0),
        ("gen/a.py", 0),
        ("dist/a.py", 0),
        ("old.js", 2),
        ("build/a.js", 1),
        ("coverage/a.ts", 1),
        ("vendor/a.js", 0),
        ("node_modules/a/b.js", 0),
        ("nested/kept.js", 3),
        ("nested/a.js", 0),
    ] {
        let found = open(name);
        assert_eq!(found, from_project_runs(dir.path(), name), "{name}");
        assert_eq!(found.len(), count, "{name}");
    }
}

#[test]
fn an_ignore_file_that_a_linter_does_not_read_hides_nothing() {
    let python = "import os\n";
    let script = "debugger;\n";
    let home = project(&[
        (".gitignore", "*\n"),
        ("work/.git/HEAD", ""),
        ("work/ruff.toml", "respect-gitignore = false\n"),
        ("work/.ignore", "/a.py\n"),
        ("work/a.py", python),
        ("work/build/a.js", script),
        ("work/coverage/a.py", python),
        ("work/a.js", script),
    ]);
    let dir = home.path().join("work");
    let mut client = Client::start(&dir, &json!({}));
    for (name, rule) in [
        ("a.py", "ruff/F401"),
        ("coverage/a.py", "ruff/F401"),
        ("a.js", "oxlint/eslint/no-debugger"),
        ("build/a.js", "oxlint/eslint/no-debugger"),
    ] {
        let path = dir.join(name);
        client.open(&path, &std::fs::read_to_string(&path).unwrap());
        assert!(rules(&client.published(&path, 1)).contains(&rule), "{name}");
        let whole = from_project_runs(&dir, name);
        assert!(whole.iter().any(|found| found.0 == rule), "{name}");
    }
}

#[test]
fn a_config_that_cannot_be_read_is_said_in_a_skipped_folder_too() {
    let dir = project(&[
        ("rasp.toml", "[files]\nvendored = true\nbroken\n"),
        ("vendor/a.py", "import os\n"),
        ("node_modules/a.js", "debugger;\n"),
    ]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in ["vendor/a.py", "node_modules/a.js"] {
        let path = dir.path().join(name);
        client.open(&path, &std::fs::read_to_string(&path).unwrap());
        let found = client.published(&path, 1);
        assert!(!found.is_empty(), "{name}");
        assert!(rules(&found).iter().all(|rule| *rule == "rasp/unchecked"));
    }
}

#[test]
fn a_file_that_the_config_excludes_says_so() {
    let dir = project(&[
        ("rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("gen/a.js", "debugger; \n"),
    ]);
    let path = dir.path().join("gen/a.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "debugger; \n");
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    let named = from_cli(dir.path(), "gen/a.js");
    assert_eq!(rules_of(&named), ["oxlint/eslint/no-debugger"]);
    for command in ["rasp lint", "rasp check", "rasp spell"] {
        let said = client.wait(|message| {
            let said = message["params"]["message"].as_str();
            said.is_some_and(|said| said.contains(command) && said.contains("skip"))
        });
        assert_eq!(said["method"], "window/logMessage");
    }
}

#[test]
fn an_image_file_that_was_empty_is_linted_after_its_first_save() {
    let dir = project(&[("Containerfile.dev", "")]);
    let path = dir.path().join("Containerfile.dev");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "");
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    let text = "FROM debian\n";
    client.replace(&path, 2, text);
    assert_eq!(client.published(&path, 2), Vec::<Value>::new());
    std::fs::write(&path, text).unwrap();
    client.save(&path);
    let found = client.wait(|message| {
        let found = &message["params"]["diagnostics"];
        found.as_array().is_some_and(|found| !found.is_empty())
    });
    let found = found["params"]["diagnostics"].as_array().unwrap();
    assert_eq!(rules(found), ["hadolint/DL3006"]);
    client.replace(&path, 3, "F\n");
    assert_eq!(rules(&client.published(&path, 3)), ["hadolint/DL3006"]);
}

#[test]
fn a_new_file_is_checked_once_it_is_saved() {
    let dir = project(&[]);
    let path = dir.path().join("new.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "import os\n");
    let found = client.published(&path, 1);
    assert_eq!(rules(&found), ["rasp/unchecked"]);
    assert_eq!(found[0]["severity"], 3);
    std::fs::write(&path, "import os\n").unwrap();
    client.save(&path);
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
}

#[test]
fn a_client_that_writes_everything_before_it_reads_is_served() {
    let dir = project(&[("a.py", "")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    let ids: Vec<i64> = (0..3000)
        .map(|_| client.begin("rasp/nothing", &json!({ "pad": "x".repeat(200) })))
        .collect();
    client.open(&path, "import os\n");
    for id in ids {
        assert_eq!(client.finish(id).unwrap_err()["code"], -32601);
    }
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
    assert_eq!(client.stop(), Some(0));
}

#[test]
fn a_reply_that_says_nothing_does_not_end_the_server() {
    let dir = project(&[("a.py", "import os\n"), ("a.min.js", "a( 1 )\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    for body in ["{}", r#"{"jsonrpc":"2.0","id":"rasp/watch"}"#] {
        client.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    }
    let body =
        r#"{"jsonrpc":"2.0","id":2147483648,"method":"textDocument/formatting","params":{}}"#;
    client.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    let logs = |text: &'static str| {
        move |message: &Value| {
            message["method"] == "window/logMessage"
                && message["params"]["message"]
                    .as_str()
                    .unwrap()
                    .contains(text)
        }
    };
    drop(client.wait(logs("cannot answer textDocument/formatting")));
    client.open(&path, "import os\n");
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
    let small = dir.path().join("a.min.js");
    client.open(&small, "a( 1 )\n");
    assert_eq!(client.format(&small), Ok(json!([])));
    drop(client.wait(logs("a.min.js is not formatted")));
    assert_eq!(client.stop(), Some(0));
}

#[test]
fn a_rust_file_with_an_unusual_name_is_formatted() {
    let text = "fn  a() {}\n";
    let dir = project(&[("a.min.rs", text)]);
    let path = dir.path().join("a.min.rs");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_ne!(client.format(&path).unwrap(), json!([]));
    assert_eq!(client.stop(), Some(0));
}

#[test]
fn malformed_messages_end_the_server_with_an_error() {
    let dir = project(&[]);
    let mut client = Client::start(dir.path(), &json!({}));
    client.raw(b"Content-Length: 5\r\n\r\n{{{{{");
    assert_eq!(client.code(), Some(2));
}

#[test]
fn an_editor_that_says_something_unknown_is_still_served() {
    let dir = project(&[("a.py", "import os\n")]);
    let path = dir.path().join("a.py");
    let html =
        json!({ "textDocument": { "hover": { "contentFormat": ["html"] }, "codeAction": 3 } });
    for params in [
        json!(null),
        json!({ "capabilities": 3 }),
        json!({ "capabilities": html, "trace": "compact", "rootUri": "", "workspaceFolders": [{ "uri": 7 }, null] }),
    ] {
        let mut client = Client::spawn(dir.path());
        let taken = client.ask("initialize", &params).unwrap();
        assert_eq!(taken["serverInfo"]["name"], "rasp", "{params}");
        client.tell("initialized", &json!({}));
        client.open(&path, "import os\n");
        assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
        assert_eq!(client.stop(), Some(0), "{params}");
    }
}

#[test]
fn findings_carry_the_name_the_editor_gave_the_file() {
    let dir = project(&[("sp ace.py", "import os\n")]);
    let mut client = Client::start(dir.path(), &json!({}));
    let name = uri(&dir.path().join("sp ace.py")).replace("%20", " ");
    client.tell(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": name, "languageId": "python", "version": 1, "text": "import os\n" } }),
    );
    let is_named = |message: &Value| message["params"]["uri"] == name.as_str();
    let found = client.wait(is_named);
    assert_eq!(found["params"]["diagnostics"][0]["code"], "ruff/F401");
    client.tell(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": name } }),
    );
    assert_eq!(client.wait(is_named)["params"]["diagnostics"], json!([]));
}

#[test]
fn a_mark_that_no_edit_reaches_is_not_offered_as_a_fix() {
    let config = r#"{ "rules": { "unicode-bom": "error" } }"#;
    let saved = format!("{MARK}export const a = 1;\n");
    let dir = project(&[(".oxlintrc.json", config), ("a.ts", &saved)]);
    let path = dir.path().join("a.ts");
    for text in [saved.trim_start_matches(MARK), &saved] {
        let mut client = Client::start(dir.path(), &modern());
        client.open(&path, text);
        let found = client.published(&path, 1);
        assert_eq!(rules(&found), ["oxlint/eslint/unicode-bom"]);
        assert_eq!(
            client.actions(&path, &everywhere(), &[]),
            Vec::<Value>::new()
        );
    }
}

#[cfg(unix)]
fn until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..6000 {
        if is_so() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{what}");
}

#[cfg(unix)]
#[test]
fn a_project_without_a_lockfile_is_said_to_be_unchecked_and_gets_none() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[("src/a.rs", ""), ("Cargo.toml", CARGO_TOML)]);
    let path = dir.path().join("src/a.rs");
    let lock = dir.path().join("Cargo.lock");
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("cargo");
    std::fs::write(&tool, format!("#!/bin/sh\n{FAKE_CARGO}: > Cargo.lock\n")).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_CARGO", &tool)]);
    client.open(&path, "");
    let found = client.wait(|message| {
        let found = message["params"]["diagnostics"].as_array();
        found.is_some_and(|found| !found.is_empty())
    });
    let found = found["params"]["diagnostics"].as_array().unwrap();
    assert_eq!(rules(found), ["rasp/unchecked"]);
    let said = found[0]["message"].as_str().unwrap();
    assert!(said.contains("cargo generate-lockfile"), "{said}");
    assert!(!lock.exists());
    std::fs::write(&lock, "version = 4\n").unwrap();
    client.save(&path);
    drop(client.wait(|message| message["params"]["diagnostics"] == json!([])));
    assert_eq!(client.stop(), Some(0));
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), "version = 4\n");
}

#[cfg(unix)]
#[test]
fn runs_that_make_no_lockfile_do_not_wait_for_each_other() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[
        ("src/a.rs", ""),
        ("src/b.rs", ""),
        ("Cargo.toml", CARGO_TOML),
        ("Cargo.lock", "version = 4\n"),
    ]);
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("cargo");
    let log = tools.path().join("log");
    let shown = log.display();
    let script = format!("#!/bin/sh\n{FAKE_CARGO}echo \"$@\" >> '{shown}'\nexec sleep 600\n");
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_CARGO", &tool)]);
    client.open(&dir.path().join("src/a.rs"), "");
    client.open(&dir.path().join("src/b.rs"), "");
    until("one run waited for the other", || {
        std::fs::read_to_string(&log).is_ok_and(|runs| runs.lines().count() == 2)
    });
    assert_eq!(client.stop(), Some(0));
    assert!(dir.path().join("Cargo.lock").exists());
}

#[cfg(unix)]
#[test]
fn a_link_neither_hides_findings_nor_leads_formatting_into_a_skipped_folder() {
    let text = "debugger  ;\n";
    let dir = project(&[
        (".eslintignore", "gen/\n"),
        (".gitignore", "listed/\n"),
        ("gen/a.ts", text),
        ("listed/a.ts", text),
        (".prettierignore", "pretty/\n"),
        ("pretty/a.ts", text),
        ("kept/a.ts", text),
    ]);
    std::os::unix::fs::symlink("kept/a.ts", dir.path().join("k.ts")).unwrap();
    std::os::unix::fs::symlink("gen", dir.path().join("linked")).unwrap();
    let outside = project(&[("c.ts", text)]);
    for (link, target) in [
        ("b.ts", Path::new("listed/a.ts")),
        ("p.ts", Path::new("pretty/a.ts")),
        ("out.ts", &outside.path().join("c.ts")),
        ("out", outside.path()),
    ] {
        std::os::unix::fs::symlink(target, dir.path().join(link)).unwrap();
    }
    let mut client = Client::start(dir.path(), &json!({}));
    let path = dir.path().join("linked/a.ts");
    client.open(&path, text);
    let found = client.published(&path, 1);
    assert!(
        rules(&found).contains(&"oxlint/eslint/no-debugger"),
        "{found:?}"
    );
    let skipped = ["b.ts", "p.ts", "out.ts", "out/c.ts"].map(|name| dir.path().join(name));
    for path in &skipped {
        client.open(path, text);
        assert_eq!(client.format(path).unwrap(), json!([]), "{path:?}");
    }
    let kept = dir.path().join("k.ts");
    client.open(&kept, text);
    assert_ne!(client.format(&kept).unwrap(), json!([]));
    assert!(cli(dir.path(), &["fmt"]).status.success());
    for path in &skipped {
        assert_eq!(std::fs::read_to_string(path).unwrap(), text, "{path:?}");
    }
    assert_ne!(std::fs::read_to_string(&kept).unwrap(), text);
}

#[cfg(unix)]
#[test]
fn a_project_opened_through_a_link_keeps_its_excludes() {
    let dir = project(&[
        ("real/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("real/gen/a.py", "import os \n"),
        ("real/b.py", "import os \n"),
    ]);
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path().join("real"), &link).unwrap();
    let mut client = Client::start(&link, &json!({}));
    let left_out = link.join("gen/a.py");
    client.open(&left_out, "import os \n");
    assert_eq!(client.published(&left_out, 1), Vec::<Value>::new());
    let checked = link.join("b.py");
    client.open(&checked, "import os \n");
    let found = client.published(&checked, 1);
    assert!(rules(&found).contains(&"ruff/F401"), "{found:?}");
}

#[cfg(unix)]
#[test]
fn a_tool_that_reads_the_whole_project_ends_with_its_run_and_leaves_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    for (env, name, manifest, script) in [
        (
            "RASP_GO",
            "a.go",
            "go.mod",
            "case \"$1\" in list) exit 1 ;; esac\n",
        ),
        ("RASP_CARGO", "src/a.rs", "Cargo.toml", FAKE_CARGO),
    ] {
        let dir = project(&[
            (name, ""),
            (
                manifest,
                if manifest == "Cargo.toml" {
                    CARGO_TOML
                } else {
                    ""
                },
            ),
            ("Cargo.lock", "version = 4\n"),
        ]);
        let path = dir.path().join(name);
        let tools = tempfile::tempdir().unwrap();
        let tool = tools.path().join("tool");
        let log = tools.path().join("log");
        let shown = log.display();
        let script = format!("#!/bin/sh\n{script}sleep 600 &\necho $$ $! >> '{shown}'\nwait\n");
        std::fs::write(&tool, script).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = || std::fs::read_to_string(&log).unwrap_or_default();
        let running = || {
            let pids = started();
            let pids = pids.split_whitespace();
            let ours = [tools.path().to_str().unwrap(), "sleep 600"];
            pids.filter(|pid| runs(pid, &ours)).count()
        };
        let cache = tools.path().join("cache");
        let mut client = Client::start_with(
            dir.path(),
            &json!({}),
            &[(env, &tool), ("RASP_CACHE_DIR", &cache)],
        );
        client.open(&path, "");
        for run in 1..=3 {
            until("the tool never started", || {
                started().matches('\n').count() == run
            });
            until("an earlier run was left behind", || running() == 2);
            client.save(&path);
        }
        until("the tool never started", || {
            started().matches('\n').count() == 4
        });
        assert_eq!(client.stop(), Some(0));
        until("a run outlived the server", || running() == 0);
    }
}

#[cfg(unix)]
#[test]
fn an_outside_tool_runs_when_only_line_endings_or_encoding_differ() {
    let dir = project(&[]);
    let tools = tempfile::tempdir().unwrap();
    let tool = fake_shellcheck(tools.path(), UNQUOTED);
    let cache = tools.path().join("cache");
    let path = dir.path().join("a.sh");
    let cases: [(&[u8], &str); 3] = [
        (b"#!/bin/sh\r\necho $1\r\n", "#!/bin/sh\necho $1\n"),
        (b"#!/bin/sh\necho $1", "#!/bin/sh\necho $1\n"),
        (
            b"#!/bin/sh\necho $1 # ol\xe9\n",
            "#!/bin/sh\necho $1 # ol\u{e9}\n",
        ),
    ];
    for (disk, text) in cases {
        std::fs::write(&path, disk).unwrap();
        let mut client = Client::start_with(
            dir.path(),
            &json!({}),
            &[("RASP_SHELLCHECK", &tool), ("RASP_CACHE_DIR", &cache)],
        );
        client.open(&path, text);
        drop(client.published(&path, 1));
        let found = client.published(&path, 1);
        let mut expected = vec!["shellcheck/SC2086"];
        if std::str::from_utf8(disk).is_err() {
            expected.insert(0, "rasp/unchecked");
        }
        assert_eq!(rules(&found), expected, "{text:?}");
        assert_eq!(slice(text, &found.last().unwrap()["range"]), "$1");
    }
}

#[cfg(unix)]
#[test]
fn a_saved_file_that_is_not_the_open_text_is_never_clean() {
    let dir = project(&[("a.sh", "#!/bin/sh\n")]);
    let tools = tempfile::tempdir().unwrap();
    let tool = fake_shellcheck(tools.path(), UNQUOTED);
    let path = dir.path().join("a.sh");
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_SHELLCHECK", &tool)]);
    client.open(&path, "#!/bin/sh\necho $1\n");
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    let said = client.wait(|message| message["method"] == "window/logMessage");
    assert!(
        said["params"]["message"]
            .as_str()
            .unwrap()
            .contains("saved"),
        "{said}"
    );
    client.save(&path);
    assert_eq!(rules(&client.published(&path, 1)), ["rasp/unchecked"]);
}

#[test]
fn every_file_without_its_tool_says_so() {
    let rules = "<module name=\"Checker\"><module name=\"TreeWalker\"><module name=\"org.example.OwnCheck\"/></module></module>\n";
    let dir = project(&[
        ("checkstyle.xml", rules),
        ("A.java", "class A {}\n"),
        ("B.java", "class A {}\n"),
    ]);
    let nowhere = dir.path().join("nowhere");
    let environment = ["PATH", "JAVA_HOME", "RASP_JAVA"].map(|name| (name, nowhere.as_path()));
    let mut client = Client::start_with(dir.path(), &json!({}), &environment);
    for name in ["A.java", "B.java"] {
        let path = dir.path().join(name);
        client.open(&path, "class A {}\n");
        client.save(&path);
        let found = client.wait(|message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["uri"] == uri(&path).as_str()
                && message["params"]["diagnostics"][0]["code"] == "rasp/unchecked"
        });
        let first = &found["params"]["diagnostics"][0];
        let text = first["message"].as_str().unwrap();
        assert!(text.contains("Java is not installed"), "{text}");
        assert_eq!(first["severity"], 3);
    }
}

#[cfg(unix)]
#[test]
fn cancelling_a_format_ends_the_tool_it_started() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[("a.rb", "a  = 1\n")]);
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("rubocop");
    let started = tools.path().join("started");
    std::fs::write(
        &tool,
        format!(
            "#!/bin/sh\ncase \"$*\" in *--fix-layout*) ;; *) exit ;; esac\necho $$ > '{}'\nexec sleep 600\n",
            started.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.path().join("a.rb");
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_RUBOCOP", &tool)]);
    client.open(&path, "a  = 1\n");
    let id = client.begin(
        "textDocument/formatting",
        &json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } }),
    );
    let mut pid = String::new();
    for _ in 0..6000 {
        pid = std::fs::read_to_string(&started).unwrap_or_default();
        if pid.ends_with('\n') {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(pid.ends_with('\n'), "the formatter never started");
    client.tell("$/cancelRequest", &json!({ "id": id }));
    assert_eq!(client.finish(id).unwrap_err()["code"], -32800);
    let ours = [tools.path().to_str().unwrap(), "sleep 600"];
    until("the formatter still runs", || !runs(&pid, &ours));
}

#[test]
fn only_files_are_read_from_disk() {
    let text = "import os\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    let old = uri(&path).replace("file://", "git://");
    client.tell(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": old, "languageId": "python", "version": 1, "text": text } }),
    );
    client.open(&path, text);
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
    client.tell(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": old } }),
    );
    let first = client.wait(|message| message["params"]["uri"] == old.as_str());
    assert_eq!(first["params"]["diagnostics"], json!([]));
}

#[test]
fn requests_that_wait_at_shutdown_are_answered() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &"x  =  1\n".repeat(20_000));
    let format = client.begin(
        "textDocument/formatting",
        &json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } }),
    );
    let actions = client.begin(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&path) }, "range": everywhere(), "context": { "diagnostics": [] } }),
    );
    assert_eq!(client.ask("shutdown", &Value::Null), Ok(Value::Null));
    for id in [format, actions] {
        assert_eq!(client.finish(id).unwrap_err()["code"], -32800);
    }
    client.tell("exit", &Value::Null);
    assert_eq!(client.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_linked_file_in_a_linked_folder_is_the_open_file() {
    let text = "import os\n";
    let dir = project(&[("real/a.py", text)]);
    let real = dir.path().join("real");
    std::os::unix::fs::symlink(&real, dir.path().join("link")).unwrap();
    std::os::unix::fs::symlink(real.join("a.py"), real.join("l.py")).unwrap();
    let path = dir.path().join("link/l.py");
    let unsaved = "x = 1\nimport os\nprint(x)\n";
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, unsaved);
    let found = client.published(&path, 1);
    let unused = found
        .iter()
        .find(|item| item["code"] == "ruff/F401")
        .unwrap();
    assert_eq!(slice(unsaved, &unused["range"]), "os");
}

#[test]
fn changes_in_skipped_folders_do_not_stop_the_findings() {
    let text = "import os\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    let mut is_done = false;
    client.open(&path, text);
    let started = std::time::Instant::now();
    for at in 0.. {
        if started.elapsed() > client::PATIENCE {
            break;
        }
        let name = if at % 2 == 0 {
            format!("node_modules/p{at}/package.json")
        } else {
            "package.json".to_owned()
        };
        client.tell(
            "workspace/didChangeWatchedFiles",
            &json!({ "changes": [{ "uri": uri(&dir.path().join(name)), "type": 1 }] }),
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        if client.has_published(&path) {
            is_done = true;
            break;
        }
    }
    assert!(is_done, "nothing was published during changes");
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
}

#[test]
fn findings_of_other_servers_do_not_matter() {
    let text = "import os\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &modern());
    client.open(&path, text);
    let actions = client
        .ask(
            "textDocument/codeAction",
            &json!({
                "textDocument": { "uri": uri(&path) },
                "range": everywhere(),
                "context": { "diagnostics": [{ "message": "m", "codeDescription": { "href": "docs/x" } }] },
            }),
        )
        .unwrap();
    assert_ne!(actions, json!([]));
}

#[test]
fn a_change_that_cannot_be_read_never_answers_for_the_old_text() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "x  =  1\n");
    client.tell(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": uri(&path), "version": null }, "contentChanges": [{ "text": "y  =  2\n" }] }),
    );
    let edits = client.format(&path).unwrap();
    assert_eq!(apply("y  =  2\n", &edits), "y = 2\n");
    let start = json!({ "line": -1, "character": 0 });
    client.change(
        &path,
        3,
        &json!([{ "range": { "start": start, "end": start }, "text": "z" }]),
    );
    assert_eq!(client.format(&path).unwrap_err()["code"], -32801);
    let lost = client.wait(|message| {
        message["method"] == "textDocument/publishDiagnostics"
            && message["params"]["diagnostics"][0]["code"] == "rasp/unchecked"
    });
    assert_eq!(lost["params"]["uri"], uri(&path));
    client.replace(&path, 4, "import os\n");
    assert_eq!(rules(&client.published(&path, 4)), ["ruff/F401"]);
}

#[test]
fn half_an_emoji_does_not_end_the_server() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    let body = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"python","version":1,"text":"import os\nx = '\ud83d'\nprint(x)\n"}}}}}}"#,
        uri(&path)
    );
    client.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    assert!(rules(&client.published(&path, 1)).contains(&"ruff/F401"));
}

#[test]
fn an_edit_that_cuts_a_character_is_not_guessed() {
    let dir = project(&[("a.py", "import os\nx = '\u{1f600}'\n")]);
    let path = dir.path().join("a.py");
    let text = "import os\nx = '\u{1f600}'\n";
    let place = |character: u64| json!({ "line": 1, "character": character });
    let change = |start: u64, end: u64, text: &str| {
        json!([{ "range": { "start": place(start), "end": place(end) }, "text": text }]).to_string()
    };
    let halves = [
        change(6, 7, "b"),
        change(5, 6, ""),
        change(6, 6, "b"),
        change(7, 7, "HALF").replace("HALF", "\\ud83d"),
    ];
    for changes in halves {
        let mut client = Client::start(dir.path(), &json!({}));
        client.open(&path, text);
        assert!(rules(&client.published(&path, 1)).contains(&"ruff/F401"));
        let body = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":{changes}}}}}"#,
            uri(&path)
        );
        client.raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
        let lost = client.wait(|message| {
            message["method"] == "textDocument/publishDiagnostics"
                && message["params"]["diagnostics"][0]["code"] == "rasp/unchecked"
        });
        assert_eq!(lost["params"]["version"], 2, "{changes}");
        let told = lost["params"]["diagnostics"][0]["message"].as_str();
        assert!(told.unwrap().contains("open the file again"), "{changes}");
        let refused = client.format(&path).unwrap_err();
        assert_eq!(refused["code"], -32801, "{changes}: {refused}");
        client.change(&path, 3, &json!([{ "text": text }]));
        assert!(rules(&client.published(&path, 3)).contains(&"ruff/F401"));
    }
}

#[test]
fn the_last_whole_text_of_a_message_wins() {
    let text = "s = '\u{1f600}'\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    drop(client.published(&path, 1));
    let place = |character: u64| json!({ "line": 0, "character": character });
    let cut = json!({ "start": place(5), "end": place(6) });
    let changes = json!([{ "range": cut, "text": "" }, { "text": "import os\n" }]);
    client.change(&path, 2, &changes);
    assert_eq!(rules(&client.published(&path, 2)), ["ruff/F401"]);
}

#[test]
fn an_edit_past_the_end_of_a_line_lands_on_its_end() {
    let dir = project(&[("a.py", "x = '\u{1f600}'\r\ny = 1\r\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "x = '\u{1f600}'\r\ny = 1\r\n");
    drop(client.published(&path, 1));
    let far = json!({ "line": 0, "character": 99 });
    let changes = json!([{ "range": { "start": far, "end": far }, "text": "\r\nimport os" }]);
    client.change(&path, 2, &changes);
    assert!(rules(&client.published(&path, 2)).contains(&"ruff/F401"));
}

fn fix_all(name: &str, text: &str) -> (String, String) {
    let dir = project(&[(name, text)]);
    let path = dir.path().join(name);
    let mut client = Client::start(dir.path(), &modern());
    client.open(&path, text);
    let actions = client.actions(&path, &everywhere(), &["source.fixAll"]);
    assert_eq!(actions.len(), 1, "{name}: {actions:?}");
    let action = client.ask("codeAction/resolve", &actions[0]).unwrap();
    let updated = apply(text, &edits_of(&action, &path));
    drop(cli(dir.path(), &["lint", "--fix", name]));
    drop(cli(dir.path(), &["check", "--fix", name]));
    (updated, std::fs::read_to_string(&path).unwrap())
}

#[test]
fn fix_all_covers_notebooks_and_sql() {
    let notebook = "{\"cells\":[{\"cell_type\":\"code\",\"execution_count\":null,\"id\":\"a\",\"metadata\":{},\"outputs\":[],\"source\":[\"import os\"]}],\"metadata\":{\"z\":123456789012345678901234567890,\"a\":1},\"nbformat\":4,\"nbformat_minor\":5}";
    for (name, text) in [
        ("a.ipynb", notebook),
        ("a.sql", "select  a,b from t where x=1\n"),
    ] {
        let (server, line) = fix_all(name, text);
        assert_eq!(server, line, "{name}");
        assert_ne!(server, text, "{name}");
    }
}

#[test]
fn a_file_that_a_fix_must_leave_alone_gets_no_edit() {
    let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let files = [
        ("a.py", "import os\nx  = 1 \n"),
        ("b.ts", "const  a = 1;\nif (!!a) {\n  debugger;\n}\n"),
        ("c.txt", "trailing  \n"),
        ("d.sql", "select  a from t where a=1 \n"),
        ("e.php", "<?php\n$a   =  1 ;\n"),
    ];
    let sums = files
        .map(|(name, _)| format!("{digest}  {name}"))
        .join("\n")
        + "\n";
    let dir = project(&[&files[..], &[("SHA256SUMS", &sums)]].concat());
    let mut client = Client::start(dir.path(), &modern());
    for (name, text) in files {
        let path = dir.path().join(name);
        client.open(&path, text);
        let found = client.published(&path, 1);
        assert!(!found.is_empty() || name == "e.php", "{name}");
        let quick = client.actions(&path, &everywhere(), &["quickfix"]);
        assert!(quick.is_empty(), "{name}: {quick:?}");
        for all in client.actions(&path, &everywhere(), &["source.fixAll"]) {
            let edits = client.ask("codeAction/resolve", &all).map_or_else(
                |_| text.to_owned(),
                |all| apply(text, &edits_of(&all, &path)),
            );
            assert_eq!(edits, text, "{name}");
        }
        let edits = client.format(&path).unwrap_or_else(|_| json!([]));
        assert_eq!(edits, json!([]), "{name}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{name}");
    }
}

#[test]
fn a_range_counts_every_kind_of_line_end() {
    let text = "a  =  1\rb  =  2\rc  =  3\rd  =  4\ne  =  5\nf  =  6\n";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    let edits = client
        .ask(
            "textDocument/rangeFormatting",
            &json!({
                "textDocument": { "uri": uri(&path) },
                "range": { "start": { "line": 4, "character": 0 }, "end": { "line": 4, "character": 7 } },
                "options": { "tabSize": 2, "insertSpaces": true },
            }),
        )
        .unwrap();
    assert_ne!(edits, json!([]));
    for edit in edits.as_array().unwrap() {
        assert_eq!(edit["range"]["start"]["line"], 4, "{edit}");
    }
}

#[test]
fn a_minified_file_is_left_alone() {
    let dir = project(&[("a.min.js", "let a=1;let b=2\n")]);
    let path = dir.path().join("a.min.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "let a=1;let b=2\n");
    assert_eq!(client.format(&path), Ok(json!([])));
}

#[test]
fn a_mark_on_disk_changes_no_finding_and_no_place() {
    let cases = [
        ("a.py", "import os; x = 1 \nimport sys\n"),
        ("b.js", "debugger; var a = 1;  \ndebugger;\n"),
        ("c.md", "teh word  \n"),
        ("d.sql", "select  a,b from t where x=1\n"),
    ];
    for (name, text) in cases {
        let dir = project(&[(name, text)]);
        let path = dir.path().join(name);
        let mut client = Client::start(dir.path(), &modern());
        client.open(&path, text);
        let plain = client.published(&path, 1);
        let marked = dir.path().join("marked");
        std::fs::write(&marked, format!("{MARK}{text}")).unwrap();
        std::fs::rename(&marked, &path).unwrap();
        client.replace(&path, 2, text);
        assert_eq!(client.published(&path, 2), plain, "{name}");
        let actions = client.actions(&path, &everywhere(), &["source.fixAll"]);
        for action in actions {
            let action = client.ask("codeAction/resolve", &action).unwrap();
            let updated = apply(text, &edits_of(&action, &path));
            drop(cli(dir.path(), &["lint", "--fix", name]));
            drop(cli(dir.path(), &["check", "--fix", name]));
            let fixed = std::fs::read_to_string(&path).unwrap();
            assert_eq!(updated, fixed.trim_start_matches('\u{feff}'), "{name}");
        }
    }
    let text = "{\"name\":\"x\"}\n";
    let dir = project(&[("package.json", &format!("{MARK}{text}"))]);
    let path = dir.path().join("package.json");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(
        rules(&client.published(&path, 1)),
        rules_of(&from_cli(dir.path(), "package.json"))
    );
}

fn rules_of(found: &[(String, u64, u64, String, u64)]) -> Vec<&str> {
    found.iter().map(|item| item.0.as_str()).collect()
}

#[cfg(unix)]
#[test]
fn findings_of_an_outside_tool_end_when_the_file_is_no_longer_checked() {
    let text = "#!/bin/sh\necho $1\n";
    let dir = project(&[("a.sh", text)]);
    let path = dir.path().join("a.sh");
    let tools = tempfile::tempdir().unwrap();
    let tool = fake_shellcheck(tools.path(), UNQUOTED);
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_SHELLCHECK", &tool)]);
    client.open(&path, text);
    drop(client.published(&path, 1));
    assert_eq!(rules(&client.published(&path, 1)), ["shellcheck/SC2086"]);
    let place =
        json!({ "start": { "line": 1, "character": 6 }, "end": { "line": 1, "character": 7 } });
    client.change(&path, 2, &json!([{ "range": place, "text": "9" }]));
    assert_eq!(rules(&client.published(&path, 2)), ["shellcheck/SC2086"]);
    let ignore = dir.path().join(".ignore");
    std::fs::write(&ignore, "a.sh\n").unwrap();
    client.save(&ignore);
    let uri = uri(&path);
    let ended = client.wait(|message| {
        message["params"]["uri"] == uri.as_str() && message["params"]["diagnostics"] == json!([])
    });
    assert_eq!(ended["params"]["version"], 2);
    client.change(&path, 3, &json!([{ "range": place, "text": "8" }]));
    assert_eq!(client.published(&path, 3), Vec::<Value>::new());
}

#[test]
fn a_folder_opened_inside_a_skipped_name_is_checked() {
    let text = "import os\n";
    let dir = project(&[("build/app/x.py", text)]);
    let folder = dir.path().join("build/app");
    let path = folder.join("x.py");
    let mut client = Client::start(&folder, &json!({}));
    client.open(&path, text);
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
}

#[test]
fn formatting_a_file_without_a_formatter_changes_nothing() {
    let dir = project(&[]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in ["a.txt", "Makefile", "LICENSE"] {
        let path = dir.path().join(name);
        client.open(&path, "a  b\n");
        assert_eq!(client.format(&path), Ok(json!([])), "{name}");
    }
}

#[test]
fn sql_that_does_not_parse_is_left_alone_with_a_reason() {
    let text = "select a,, from from (\n";
    let dir = project(&[("a.sql", text)]);
    let path = dir.path().join("a.sql");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    for _ in 0..2 {
        let refused = client.format(&path).unwrap_err();
        let said = refused["message"].as_str().unwrap();
        assert!(said.contains("a.sql could not be parsed"), "{said}");
    }
}

#[test]
fn the_dialect_of_unsaved_sql_comes_from_its_own_text_and_not_from_the_old_file() {
    let text = "cluster  t using i;\n";
    let answers = ["CREATE EXTENSION hstore;\n", text].map(|saved| {
        let dir = project(&[("a.sql", saved)]);
        let path = dir.path().join("a.sql");
        let mut client = Client::start(dir.path(), &json!({}));
        client.open(&path, text);
        let found = client.published(&path, 1);
        (json!(found), client.format(&path))
    });
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn a_reused_or_untitled_document_starts_clean() {
    let dir = project(&[("a.py", "x = 1\n")]);
    let path = dir.path().join("a.py");
    let mut client = Client::spawn(dir.path());
    let ready = client.ask("initialize", &json!({ "capabilities": {} }));
    assert!(ready.is_ok(), "{ready:?}");
    client.tell("$/setTrace", &json!({ "value": "off" }));
    client.tell("initialized", &json!({}));
    client.open(&path, "import os\n");
    let waiting = client.begin(
        "textDocument/codeAction",
        &json!({ "textDocument": { "uri": uri(&path) }, "range": everywhere(), "context": { "diagnostics": [] } }),
    );
    client.open(&path, "import sys\n");
    assert_eq!(client.finish(waiting).unwrap_err()["code"], -32801);
    let untitled = "untitled:Untitled-1";
    client.tell(
        "textDocument/didOpen",
        &json!({ "textDocument": { "uri": untitled, "languageId": "python", "version": 1, "text": "x" } }),
    );
    client.tell(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": untitled, "version": 2 }, "contentChanges": [{ "text": 3 }] }),
    );
    client.tell(
        "textDocument/didChange",
        &json!({ "textDocument": { "uri": untitled, "version": 3 }, "contentChanges": [{ "text": "y" }] }),
    );
    for (version, found) in [(2, 1), (3, 0)] {
        let next = client.wait(|message| message["params"]["uri"] == untitled);
        assert_eq!(next["params"]["version"], version);
        assert_eq!(
            next["params"]["diagnostics"].as_array().unwrap().len(),
            found
        );
    }
}

#[test]
fn a_large_reformat_is_answered() {
    let blocks: Vec<String> = (0..12_000)
        .map(|at| format!("function f{at}() {{\n      return {at};\n}}\n"))
        .collect();
    let text = blocks.concat();
    let dir = project(&[("a.js", "")]);
    let path = dir.path().join("a.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &text);
    let edits = client.format(&path).unwrap();
    let expected = text.replace("      return", "  return");
    assert!(
        apply_lines(&text, &edits) == expected,
        "the edits are wrong"
    );
}

fn apply_lines(text: &str, edits: &Value) -> String {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    for edit in edits.as_array().unwrap().iter().rev() {
        let line = |end: &str| {
            assert_eq!(edit["range"][end]["character"], 0);
            usize::try_from(edit["range"][end]["line"].as_u64().unwrap()).unwrap()
        };
        drop(lines.splice(
            line("start")..line("end"),
            [edit["newText"].as_str().unwrap()],
        ));
    }
    lines.concat()
}

#[test]
fn a_notebook_that_is_not_python_is_left_as_it_is() {
    let text = "{\"cells\":[],\"metadata\":{\"language_info\":{\"name\":\"R\"}},\"nbformat\":4,\"nbformat_minor\":5}\n";
    let dir = project(&[("r.ipynb", text)]);
    let path = dir.path().join("r.ipynb");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(client.format(&path), Ok(json!([])));
}

#[test]
fn python_in_markdown_is_formatted_like_the_command_line_does() {
    let text = "# T\n\n```python\nf( 'a' )\n```\n";
    let dir = project(&[("a.md", text)]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in ["a.md", "unsaved.md"] {
        let path = dir.path().join(name);
        client.open(&path, text);
        let edits = client.format(&path).unwrap();
        assert_eq!(
            apply_lines(text, &edits),
            "# T\n\n```python\nf(\"a\")\n```\n",
            "{name}"
        );
    }
}

#[test]
fn a_formatter_that_is_not_installed_is_named_as_missing() {
    let dir = project(&[(".rubocop.yml", "require: ./own_cops.rb\n")]);
    let nowhere = dir.path().join("nowhere");
    let environment = [
        ("PATH", nowhere.as_path()),
        ("RASP_TOOLS_DIR", &nowhere),
        ("RASP_OFFLINE", Path::new("1")),
    ];
    let mut client = Client::start_with(dir.path(), &json!({}), &environment);
    let path = dir.path().join("a.rb");
    client.open(&path, "a  = 1\n");
    let refused = client.format(&path).unwrap_err();
    let message = refused["message"].as_str().unwrap();
    assert!(message.contains("a.rb"), "{refused}");
    assert!(message.contains("RuboCop"), "{refused}");
}

#[test]
fn kotlin_and_java_are_checked_and_formatted_without_java() {
    let dir = project(&[("A.kt", "val a = 1\n"), ("A.java", "class A {}\n")]);
    let environment = ["PATH", "JAVA_HOME", "RASP_JAVA"].map(|name| (name, Path::new("")));
    let mut client = Client::start_with(dir.path(), &json!({}), &environment);
    for (name, text, wanted, rule) in [
        (
            "A.kt",
            "val a=1\n",
            "val a = 1\n",
            "ktlint/standard/op-spacing",
        ),
        (
            "A.java",
            "class A{}\n",
            "class A {}\n",
            "checkstyle/WhitespaceBeforeEmptyBody",
        ),
    ] {
        let path = dir.path().join(name);
        client.open(&path, text);
        let published = client.published(&path, 1);
        assert!(rules(&published).contains(&rule), "{name}: {published:?}");
        let edits = client.format(&path).unwrap();
        assert_eq!(apply_lines(text, &edits), wanted, "{name}");
    }
}

#[test]
fn a_file_in_a_folder_that_does_not_exist_yet_is_formatted() {
    let dir = project(&[]);
    let elsewhere = tempfile::tempdir().unwrap();
    let path = elsewhere.path().join("new/deep/a.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "let a  = 1;\n");
    assert_eq!(rules(&client.published(&path, 1)), ["rasp/unchecked"]);
    let edits = client.format(&path).unwrap();
    assert_eq!(edits[0]["newText"], "let a = 1;\n");
}

#[test]
fn many_findings_on_one_long_line_have_exact_places() {
    let text = "// \u{e9} teh \u{1f600} teh ".to_owned() + &"\u{e9} teh ".repeat(3000) + "\n";
    let dir = project(&[("a.js", &text)]);
    let path = dir.path().join("a.js");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, &text);
    let found = client.published(&path, 1);
    let words = found
        .iter()
        .filter(|item| slice(&text, &item["range"]) == "teh")
        .count();
    assert_eq!(words, 3002, "{} findings", found.len());
}

#[test]
fn python_is_formatted_like_the_command_line_whatever_the_file_is_called() {
    let script = "#!/usr/bin/env python3\nx  = 1\n";
    let dir = project(&[("a.pyw", script), ("tool", script)]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in ["a.pyw", "tool"] {
        let path = dir.path().join(name);
        client.open(&path, script);
        let edits = client.format(&path).unwrap();
        assert_eq!(apply_lines(script, &edits), script.replace("  =", " ="));
    }
}

#[test]
fn a_formatted_notebook_keeps_its_layout() {
    let text = "{\"nbformat\":4,\"nbformat_minor\":5,\"metadata\":{},\"cells\":[{\"cell_type\":\"code\",\"execution_count\":null,\"id\":\"a\",\"metadata\":{},\"outputs\":[],\"source\":[\"x = 1\"]}]}";
    let dir = project(&[("a.ipynb", text)]);
    let path = dir.path().join("a.ipynb");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(client.format(&path), Ok(json!([])));
}

#[test]
fn python_blocks_that_ruff_excludes_are_left_alone_before_the_file_is_saved() {
    let text = "```python\nf( 'a' )\n```\n";
    let ruff = "force-exclude = true\nextend-exclude = [\"docs\"]\n";
    let dir = project(&[("ruff.toml", ruff), ("docs/a.md", text)]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in ["docs/a.md", "docs/unsaved.md"] {
        let path = dir.path().join(name);
        client.open(&path, text);
        assert_eq!(client.format(&path), Ok(json!([])), "{name}");
    }
}

#[test]
fn a_folder_added_later_gets_findings() {
    let text = "import os\n";
    let dir = project(&[
        ("build/app/x.py", text),
        ("other/a.py", ""),
        (".gitignore", "build/\n"),
    ]);
    let path = dir.path().join("build/app/x.py");
    let mut client = Client::start(&dir.path().join("other"), &json!({}));
    client.open(&path, text);
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
    let added = json!([{ "uri": uri(&dir.path().join("build/app")), "name": "app" }]);
    client.tell(
        "workspace/didChangeWorkspaceFolders",
        &json!({ "event": { "added": added, "removed": [] } }),
    );
    assert_eq!(rules(&client.published(&path, 1)), ["ruff/F401"]);
}

#[test]
fn python_blocks_that_cannot_be_formatted_are_named() {
    let text = "*  a\n\n```python\nf( 1 )\n```\n";
    let dir = project(&[("ruff.toml", "line-length = \"x\"\n"), ("a.md", text)]);
    let path = dir.path().join("a.md");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    let edits = client.format(&path).unwrap();
    assert_eq!(apply_lines(text, &edits), text.replace("*  a", "- a"));
    let said = client.wait(|message| message["method"] == "window/showMessage");
    let said = said["params"]["message"].as_str().unwrap();
    assert!(
        said.contains("a.md: its Python code was left as written"),
        "{said}"
    );
}

#[test]
fn a_message_that_ends_early_never_reserves_what_it_announced() {
    let dir = project(&[]);
    let mut client = Client::start(dir.path(), &json!({}));
    client.raw(b"Content-Length: 18446744073709551615\r\n\r\n{}");
    client.hang_up();
    assert_eq!(client.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn a_file_that_is_closed_or_opened_again_waits_for_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[("a.rb", "a  = 1\n")]);
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("rubocop");
    std::fs::write(&tool, "#!/bin/sh\nexec sleep 600\n").unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.path().join("a.rb");
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_RUBOCOP", &tool)]);
    let params = json!({ "textDocument": { "uri": uri(&path) }, "options": { "tabSize": 2, "insertSpaces": true } });
    client.open(&path, "a  = 1\n");
    let format = client.begin("textDocument/formatting", &params);
    client.open(&path, "b  = 1\n");
    assert_eq!(client.finish(format).unwrap_err()["code"], -32801);
    let format = client.begin("textDocument/formatting", &params);
    client.tell(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": uri(&path) } }),
    );
    assert_eq!(client.finish(format).unwrap_err()["code"], -32801);
}

#[cfg(unix)]
fn framed(kind: u8, message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut bytes = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
    bytes.push(kind);
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

#[cfg(unix)]
#[test]
fn a_type_aware_run_ends_with_the_text_it_was_started_for() {
    use std::os::unix::fs::PermissionsExt as _;
    let config = r#"{ "plugins": ["typescript"], "options": { "typeAware": true }, "rules": { "typescript/await-thenable": "error" } }"#;
    let dir = project(&[(".oxlintrc.json", config), ("a.ts", "f();\n")]);
    let path = dir.path().join("a.ts");
    let tools = tempfile::tempdir().unwrap();
    let (tool, log) = (tools.path().join("tsgolint"), tools.path().join("log"));
    let script = format!(
        "#!/bin/sh\necho $$ >> '{}'\nexec sleep 600\n",
        log.display()
    );
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let started = || std::fs::read_to_string(&log).unwrap_or_default();
    let ours = [tools.path().to_str().unwrap(), "sleep 600"];
    let running = || started().lines().filter(|pid| runs(pid, &ours)).count();
    let mut client = Client::start_with(dir.path(), &json!({}), &[("OXLINT_TSGOLINT_PATH", &tool)]);
    client.open(&path, "f();\n");
    for run in 1..=3 {
        until("the linter never started", || {
            started().lines().count() == run
        });
        until("an earlier run was left behind", || running() == 1);
        client.replace(&path, i64::try_from(run).unwrap() + 1, "g();\n");
    }
    until("the linter never started", || {
        started().lines().count() == 4
    });
    assert_eq!(client.stop(), Some(0));
    until("a run outlived the server", || running() == 0);
    if cfg!(target_os = "linux") {
        let mut client =
            Client::start_with(dir.path(), &json!({}), &[("OXLINT_TSGOLINT_PATH", &tool)]);
        client.open(&path, "f();\n");
        until("the linter never started", || {
            started().lines().count() == 5
        });
        drop(client);
        until("a run outlived a killed server", || running() == 0);
    }
}

#[cfg(unix)]
#[test]
fn type_aware_rules_read_and_fix_the_unsaved_text() {
    use std::os::unix::fs::PermissionsExt as _;
    let config = r#"{ "plugins": ["typescript"], "options": { "typeAware": true }, "rules": { "typescript/await-thenable": "error" } }"#;
    let saved = "export async function f() {\n  await 1;\n}\n";
    let typed = "export const kept = 'unsaved';\nexport async function f() {\n  await 1;\n}\n";
    let dir = project(&[(".oxlintrc.json", config), ("a.ts", saved)]);
    let path = dir.path().join("a.ts").canonicalize().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let link = tools.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let start = typed.find("await 1").unwrap();
    let range = json!({ "pos": start, "end": start + 7 });
    let reply = framed(
        1,
        &json!({
            "kind": 0,
            "file_path": path.canonicalize().unwrap(),
            "rule": "await-thenable",
            "range": range,
            "message": { "id": "await", "description": "Unexpected await" },
            "fixes": [{ "text": "", "range": { "pos": start, "end": start + 6 } }],
            "suggestions": [],
        }),
    );
    std::fs::write(tools.path().join("reply"), reply).unwrap();
    let tool = tools.path().join("tsgolint");
    let folder = tools.path().display();
    std::fs::write(
        &tool,
        format!("#!/bin/sh\ncat > '{folder}/asked'\ncase \"$*\" in *-fix*) cat '{folder}/reply' ;; esac\n"),
    )
    .unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    for root in [dir.path(), &link] {
        let path = root.join("a.ts");
        let mut client = Client::start_with(root, &json!({}), &[("OXLINT_TSGOLINT_PATH", &tool)]);
        client.open(&path, typed);
        let found = client.published(&path, 1);
        let found = found.iter().find(|item| {
            item["message"]
                .as_str()
                .unwrap()
                .contains("Unexpected await")
        });
        assert_eq!(slice(typed, &found.unwrap()["range"]), "await 1");
        let asked: Value =
            serde_json::from_slice(&std::fs::read(tools.path().join("asked")).unwrap()).unwrap();
        let overrides = asked["source_overrides"].as_object().unwrap();
        assert_eq!(overrides.values().collect::<Vec<_>>(), [&json!(typed)]);
        let actions = client.actions(&path, &everywhere(), &["source.fixAll"]);
        let edits = &actions[0]["edit"]["changes"][uri(&path)];
        assert_eq!(apply(typed, edits), typed.replace("await 1", "1"));
    }
}

#[test]
fn a_file_that_runs_on_the_project_skip_is_not_formatted() {
    let script = "var  a=1;\n";
    let python = "x = {  }\n";
    let dir = project(&[
        ("rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("ruff.toml", "extend-exclude = [\"migrations\"]\n"),
        (".raspignore", "own/\n"),
        (".gitignore", "node_modules/\n"),
        ("gen/a.ts", script),
        ("gen/a.md", "a  *x*\n\n\n* a\n"),
        ("gen/a.py", python),
        ("own/a.ts", script),
        ("node_modules/a/a.js", script),
        ("migrations/a.py", python),
        ("src/a.py", python),
        ("src/a.ts", script),
    ]);
    let mut client = Client::start(dir.path(), &json!({}));
    for name in [
        "gen/a.ts",
        "gen/a.md",
        "gen/a.py",
        "own/a.ts",
        "node_modules/a/a.js",
        "migrations/a.py",
    ] {
        let path = dir.path().join(name);
        client.open(&path, &std::fs::read_to_string(&path).unwrap());
        assert_eq!(client.format(&path), Ok(json!([])), "{name}");
    }
    for name in ["src/a.py", "src/a.ts", "src/new.ts"] {
        let path = dir.path().join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| script.to_owned());
        client.open(&path, &text);
        assert_ne!(client.format(&path), Ok(json!([])), "{name}");
    }
}

#[test]
fn a_file_that_ruff_excludes_shows_no_ruff_findings() {
    let text = "import os\n";
    let dir = project(&[
        ("ruff.toml", "extend-exclude = [\"migrations\"]\n"),
        ("migrations/a.py", text),
    ]);
    let path = dir.path().join("migrations/a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, text);
    assert_eq!(client.published(&path, 1), Vec::<Value>::new());
}

#[cfg(unix)]
#[test]
fn a_config_that_fixes_by_itself_moves_no_finding_and_no_fix() {
    let text = "import os\nimport sys\nprint(f'a')\nif sys == None: pass\n";
    let rules_only = "[lint]\nselect = ['E', 'F']\n";
    let expected = {
        let dir = project(&[("ruff.toml", rules_only), ("a.py", text)]);
        from_cli(dir.path(), "a.py")
    };
    assert!(expected.len() > 3, "{expected:?}");
    for setting in [
        "fix = true",
        "fix-only = true",
        "fix = true\nunsafe-fixes = true",
    ] {
        let config = format!("{setting}\n{rules_only}");
        let dir = project(&[("ruff.toml", &config), ("a.py", text)]);
        let path = dir.path().join("a.py");
        let mut client = Client::start(dir.path(), &json!({}));
        client.open(&path, text);
        assert_eq!(
            from_server(&client.published(&path, 1)),
            expected,
            "{setting}"
        );
        let actions = client.actions(&path, &everywhere(), &["quickfix"]);
        let fixed = actions
            .iter()
            .find(|action| action["title"].as_str().unwrap().contains("E711"));
        let edits = &fixed.unwrap()["edit"]["changes"][uri(&path)];
        assert_eq!(
            apply(text, edits),
            text.replace("sys == None", "sys is None")
        );
        let actions = client.actions(&path, &everywhere(), &["source.fixAll"]);
        assert_eq!(actions.len(), 1, "{setting}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

#[cfg(unix)]
#[test]
fn a_repaired_config_clears_its_error_for_unsaved_text_too() {
    let text = "#!/bin/sh\necho 1\n";
    let dir = project(&[("rasp.toml", "[x\n"), ("c.sh", text)]);
    let tools = tempfile::tempdir().unwrap();
    let tool = fake_shellcheck(tools.path(), UNQUOTED);
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_SHELLCHECK", &tool)]);
    let path = dir.path().join("c.sh");
    let uri = uri(&path);
    client.open(&path, text);
    let is_broken = |message: &Value, count: usize| {
        let found = message["params"]["diagnostics"].as_array();
        message["params"]["uri"] == uri.as_str()
            && found.is_some_and(|found| {
                found.len() == count && found.iter().all(|item| item["code"] == "rasp/unchecked")
            })
    };
    drop(client.wait(|message| is_broken(message, 3)));
    client.replace(&path, 2, "#!/bin/sh\necho 2\n");
    drop(client.wait(|message| is_broken(message, 3) && message["params"]["version"] == 2));
    let config = dir.path().join("rasp.toml");
    std::fs::write(&config, "").unwrap();
    client.tell(
        "workspace/didChangeWatchedFiles",
        &json!({ "changes": [{ "uri": client::uri(&config), "type": 2 }] }),
    );
    drop(client.wait(|message| {
        is_broken(message, 1) && message["params"]["diagnostics"][0]["severity"] == 3
    }));
}

#[test]
fn a_saved_config_that_another_config_extends_takes_effect() {
    let dir = project(&[
        ("ruff.toml", "extend = \"base.toml\"\n"),
        ("base.toml", "[lint]\nselect = [\"F\"]\n"),
        ("a.py", "import os \n"),
    ]);
    let path = dir.path().join("a.py");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "import os \n");
    let before = client.published(&path, 1);
    assert!(rules(&before).contains(&"ruff/F401"));
    let base = dir.path().join("base.toml");
    std::fs::write(&base, "[lint]\nselect = [\"W\"]\n").unwrap();
    client.save(&base);
    let after = client.published(&path, 1);
    assert!(rules(&after).contains(&"ruff/W291"), "{after:?}");
    assert!(!rules(&after).contains(&"ruff/F401"), "{after:?}");
}

#[cfg(unix)]
#[test]
fn a_saved_data_file_keeps_what_a_linter_said_and_lets_it_finish() {
    let dir = project(&[("a.sh", "echo 1\n"), ("data.json", "{}\n")]);
    let missing = dir.path().join("nowhere");
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_SHELLCHECK", &missing)]);
    let path = dir.path().join("a.sh");
    let uri = uri(&path);
    client.open(&path, "echo 1\n");
    drop(client.wait(|message| {
        let found = message["params"]["diagnostics"].as_array();
        message["params"]["uri"] == uri.as_str() && found.is_some_and(|found| !found.is_empty())
    }));
    client.replace(&path, 2, "echo 2\n");
    assert_eq!(rules(&client.published(&path, 2)), ["rasp/unchecked"]);
    client.save(&dir.path().join("data.json"));
    assert_eq!(rules(&client.published(&path, 2)), ["rasp/unchecked"]);
}

#[cfg(unix)]
#[test]
fn a_linter_that_a_config_change_stopped_is_still_owed() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = project(&[("a.sh", "echo 1\n"), ("rasp.toml", "")]);
    let tools = tempfile::tempdir().unwrap();
    let tool = tools.path().join("shellcheck");
    let log = tools.path().join("log");
    let script = format!("#!/bin/sh\necho >> '{}'\nexec sleep 600\n", log.display());
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.path().join("a.sh");
    let mut client = Client::start_with(dir.path(), &json!({}), &[("RASP_SHELLCHECK", &tool)]);
    client.open(&path, "echo 1\n");
    until("the linter never started", || log.exists());
    client.replace(&path, 2, "echo 2\n");
    client.save(&dir.path().join("rasp.toml"));
    let said = client.wait(|message| message["params"]["diagnostics"][0]["severity"] == 3);
    let said = said["params"]["diagnostics"][0]["message"].as_str();
    assert!(said.unwrap().contains("once it is saved"), "{said:?}");
}

#[test]
fn a_folder_with_an_excluded_name_is_checked_and_formatted() {
    let text = "import os\nx = {  }\n";
    let home = project(&[
        ("dist/.git/HEAD", ""),
        ("dist/a.py", text),
        ("docs/ruff.toml", "extend-exclude = [\"docs\"]\n"),
        ("docs/a.py", text),
        ("vendor/a.py", text),
    ]);
    for name in ["dist", "docs", "vendor"] {
        let dir = home.path().join(name);
        let path = dir.join("a.py");
        let mut client = Client::start(&dir, &json!({}));
        client.open(&path, text);
        let found = client.published(&path, 1);
        assert!(rules(&found).contains(&"ruff/F401"), "{name}");
        assert_ne!(client.format(&path).unwrap(), json!([]), "{name}");
    }
}

#[test]
fn formatting_leaves_alone_what_runs_on_the_whole_project_leave_alone() {
    let script = "let a  = 1;\n";
    let python = "x = {  }\n";
    let home = project(&[
        (".gitignore", "sub/\n"),
        ("work/.git/HEAD", ""),
        ("work/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
        ("work/.gitignore", "listed/\n"),
        ("work/.raspignore", "v/x/\n"),
        ("work/.prettierignore", "old/\n"),
        ("work/listed/a.ts", script),
        ("work/listed/a.py", python),
        ("work/sub/a.ts", script),
        ("work/v/x/a.ts", script),
        ("work/v/a.ts", script),
        ("work/v/a.py", python),
        ("work/old/a.ts", script),
        ("work/gen/a.py", python),
        ("work/a.ts", script),
    ]);
    let dir = home.path().join("work");
    let names = [
        "listed/a.ts",
        "listed/a.py",
        "sub/a.ts",
        "v/x/a.ts",
        "v/a.ts",
        "v/a.py",
        "old/a.ts",
        "gen/a.py",
        "a.ts",
    ];
    let mut covered = Vec::new();
    let mut servers = vec![(dir.clone(), dir.clone()), (dir.join("v/x"), dir.clone())];
    if cfg!(unix) {
        let link = home.path().join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        servers.push((link.clone(), link));
    }
    for (folder, above) in servers {
        let mut client = Client::start(&folder, &json!({}));
        let formatted: Vec<bool> = names
            .iter()
            .map(|name| {
                let path = above.join(name);
                client.open(&path, &std::fs::read_to_string(&path).unwrap());
                client.format(&path).unwrap() != json!([])
            })
            .collect();
        covered.push(formatted);
    }
    assert!(cli(&dir, &["fmt"]).status.success());
    let changed: Vec<bool> = names
        .iter()
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(name)).unwrap();
            text != script && text != python
        })
        .collect();
    assert_eq!(
        changed,
        [false, false, false, false, true, true, false, false, true]
    );
    for formatted in covered {
        assert_eq!(formatted, changed);
    }
}

#[test]
fn python_goes_by_the_excludes_of_ruff() {
    let python = "import os\nx = {  }\n";
    let script = "#!/usr/bin/env python3\nimport os\nx = {  }\n";
    let notes = "# Notes\n\n```python\nf( 1 )\n```\n";
    let dir = project(&[
        ("ruff.toml", "extend-exclude = [\"sk\"]\n"),
        ("sk/x.pyw", python),
        ("sk/tool", script),
        ("sk/x.md", notes),
        ("build/x.py", python),
        ("x.md", notes),
    ]);
    let mut client = Client::start(dir.path(), &json!({}));
    let output = cli(dir.path(), &["fmt", "--list-different"]);
    let changed = String::from_utf8(output.stdout).unwrap().replace('\\', "/");
    for (name, is_covered) in [
        ("sk/x.pyw", false),
        ("sk/tool", false),
        ("sk/x.md", false),
        ("build/x.py", true),
        ("x.md", true),
    ] {
        let path = dir.path().join(name);
        client.open(&path, &std::fs::read_to_string(&path).unwrap());
        let found = client.published(&path, 1);
        let is_found = rules(&found).contains(&"ruff/F401");
        assert_eq!(is_found, name == "build/x.py", "{name}");
        let is_formatted = client.format(&path).unwrap() != json!([]);
        assert_eq!(is_formatted, is_covered, "{name}");
        assert_eq!(
            changed.lines().any(|line| line == name),
            is_covered,
            "{name}"
        );
    }
    let said = client.wait(|message| {
        let said = message["params"]["message"].as_str();
        said.is_some_and(|said| said.contains("rasp lint"))
    });
    assert_eq!(said["method"], "window/logMessage");
}

#[test]
fn a_byte_order_mark_goes_where_the_command_line_removes_it() {
    let dir = project(&[("a.py", ""), ("a.ts", "")]);
    let mut client = Client::start(dir.path(), &json!({}));
    for (name, text, expected) in [
        ("a.py", "\u{feff}x = {  }\ny = 1\n", "x = {}\ny = 1\n"),
        ("a.py", "\u{feff}x = {}\n", "x = {}\n"),
        ("a.ts", "\u{feff}let a  =1\n", "\u{feff}let a = 1;\n"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        client.open(&path, text);
        let edits = client.format(&path).unwrap();
        assert_eq!(apply(text, &edits), expected);
        let output = cli(dir.path(), &["fmt", name]);
        assert!(output.status.success());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        client.tell(
            "textDocument/didClose",
            &json!({ "textDocument": { "uri": uri(&path) } }),
        );
    }
}

#[test]
fn a_file_follows_the_config_of_its_own_folder() {
    let python = "import os \nx = \"a\"\n";
    let script = "let a  = \"1\"; \ndebugger;\n";
    let notes = "# Notes\n\n```python\nx  = \"a\"\n```\n";
    let quotes = "[fmt]\nsingle_quote = true\n[rules]\ntrailing-whitespace = \"off\"\n";
    let own = format!("{quotes}[files]\nexclude = [\"gen/**\"]\n");
    let ruff = "[lint.python]\nexclude = [\"old\"]\nextend-select = [\"E\", \"W\"]\n";
    let files = [
        ("a.py", python),
        ("a.ts", script),
        ("a.md", notes),
        ("web/a.py", python),
        ("web/a.ts", script),
        ("web/a.md", notes),
        ("web/gen/a.py", python),
        ("web/gen/a.ts", script),
        ("web/gen/a.md", notes),
        ("py/a.py", python),
        ("py/old/a.py", python),
        ("py/old/a.md", notes),
        ("gen/a.py", python),
        ("top/a.py", python),
        ("top/py/a.py", python),
        ("top/py/a.md", notes),
    ];
    let configs = [
        ("rasp.toml", "[lint.python]\nexclude = [\"top\"]\n"),
        ("web/rasp.toml", own.as_str()),
        ("py/rasp.toml", ruff),
        ("top/py/rasp.toml", "[lint.python]\nexclude = []\n"),
    ];
    let dir = project(&[&files[..], &configs[..]].concat());
    let mut client = Client::start(dir.path(), &json!({}));
    let formatted: Vec<String> = files
        .iter()
        .map(|(name, text)| {
            let path = dir.path().join(name);
            client.open(&path, text);
            assert_eq!(
                from_server(&client.published(&path, 1)),
                from_project_runs(dir.path(), name),
                "{name}"
            );
            let edits = client.format(&path).unwrap();
            apply_lines(text, &edits)
        })
        .collect();
    assert!(cli(dir.path(), &["fmt"]).status.success());
    for ((name, _), formatted) in files.iter().zip(&formatted) {
        let expected = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(formatted, &expected, "{name}");
    }
    let path = dir.path().join("web/new.md");
    client.open(&path, notes);
    let edits = client.format(&path).unwrap();
    assert_eq!(
        apply_lines(notes, &edits),
        notes.replace("x  = \"a\"", "x = 'a'")
    );
}

#[cfg(unix)]
#[test]
fn a_project_opened_through_a_link_follows_the_configs_in_it() {
    let dir = project(&[
        ("rasp.toml", ""),
        ("py/rasp.toml", "[lint.python]\nexclude = [\"old\"]\n"),
        ("py/a.py", "import os\n"),
        ("py/old/a.py", "import os\n"),
    ]);
    let beside = tempfile::tempdir().unwrap();
    let link = beside.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let mut client = Client::start(&link, &json!({}));
    for (name, found) in [("py/a.py", &["ruff/F401"][..]), ("py/old/a.py", &[])] {
        let path = link.join(name);
        client.open(&path, "import os\n");
        assert_eq!(rules(&client.published(&path, 1)), found, "{name}");
    }
    assert_eq!(client.stop(), Some(0));
}

#[test]
fn a_nested_config_hides_only_what_the_command_line_leaves_out() {
    let python = "import os \nx = \"a\"\n";
    let notes = "# Notes\n\n```python\nx  = \"a\"\n```\n";
    let root = "[files]\nexclude = [\"**/made/**\"]\n[lint.python]\nexclude = [\"zzz\"]\n";
    let own = "root = true\n[lint.python]\nextend-select = [\"W\"]\n";
    let files = [
        ("own/made/a.py", python),
        ("own/made/a.md", notes),
        ("own/venv/a.py", python),
        ("own/old/a.py", python),
        ("vendor/x/a.py", python),
        ("vendor/x/a.ts", "let a  = 1;\ndebugger;\n"),
        ("vendor/x/a.md", notes),
        ("web/gen/a.py", python),
        ("b.py", python),
    ];
    let configs = [
        ("rasp.toml", root),
        ("own/rasp.toml", own),
        ("own/ruff.toml", "exclude = [\"old\"]\n"),
        ("vendor/x/rasp.toml", "[fmt"),
        ("web/rasp.toml", "[files]\nexclude = [\"gen/**\"]\n"),
    ];
    let dir = project(&[&files[..], &configs[..]].concat());
    let mut client = Client::start(dir.path(), &json!({}));
    let links: &[(&str, &str)] = if cfg!(unix) {
        &[
            ("../web/gen/a.py", "k/l.py"),
            ("../../b.py", "web/gen/o.py"),
        ]
    } else {
        &[]
    };
    std::fs::create_dir_all(dir.path().join("k")).unwrap();
    #[cfg(unix)]
    for (target, link) in links {
        std::os::unix::fs::symlink(target, dir.path().join(link)).unwrap();
    }
    let linked = links.iter().map(|(_, link)| (*link, python));
    let ruff_only = |found: Vec<(String, u64, u64, String, u64)>| -> Vec<_> {
        let is_ruff = |item: &(String, u64, u64, String, u64)| item.0.starts_with("ruff/");
        found.into_iter().filter(is_ruff).collect()
    };
    for (name, text) in files.into_iter().chain(linked) {
        let path = dir.path().join(name);
        client.open(&path, text);
        let found = from_server(&client.published(&path, 1));
        let expected = from_project_runs(dir.path(), name);
        if path.is_symlink() {
            assert_eq!(ruff_only(found), ruff_only(expected), "{name}");
        } else {
            assert_eq!(found, expected, "{name}");
        }
    }
    let formatted: Vec<String> = files
        .iter()
        .map(|(name, text)| apply_lines(text, &client.format(&dir.path().join(name)).unwrap()))
        .collect();
    assert!(cli(dir.path(), &["fmt"]).status.success());
    for ((name, _), formatted) in files.iter().zip(&formatted) {
        let expected = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(formatted, &expected, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_in_a_new_folder_is_formatted_through_a_link_too() {
    let home = project(&[("work/web/rasp.toml", "[fmt]\nsingle_quote = true\n")]);
    let link = home.path().join("link");
    std::os::unix::fs::symlink(home.path().join("work"), &link).unwrap();
    let mut client = Client::start(&link, &json!({}));
    let path = link.join("web/fresh/a.py");
    let text = "x  = \"a\"\n";
    client.open(&path, text);
    let edits = client.format(&path).unwrap();
    assert_eq!(apply_lines(text, &edits), "x = 'a'\n");
}

#[test]
fn an_editor_that_miscounts_line_endings_sends_the_whole_text() {
    let dir = project(&[]);
    for (name, change) in [("helix", 1), ("Neovim", 2), ("Visual Studio Code", 2)] {
        let client = Client::start_as(dir.path(), &json!({}), name);
        let sync = &client.ready()["capabilities"]["textDocumentSync"];
        assert_eq!(sync["change"], change, "{name}: {sync}");
    }
}

#[test]
fn an_edit_at_the_end_of_a_file_without_a_final_newline_adds_no_empty_line_in_neovim() {
    let files = [
        ("a.py", "x = {  'a':1 }", [0, 14], [1, 0]),
        ("b.json", "{\"a\":1}", [0, 7], [1, 0]),
        ("c.py", "x = {  'a':1 }\n", [1, 0], [1, 0]),
    ];
    let dir = project(&files.map(|(name, text, ..)| (name, text)));
    for is_neovim in [true, false] {
        let name = if is_neovim { "Neovim" } else { "Emacs" };
        let mut client = Client::start_as(dir.path(), &json!({}), name);
        for (file, text, end, past) in files {
            let path = dir.path().join(file);
            client.open(&path, text);
            let edits = client.format(&path).unwrap();
            let [line, character] = if is_neovim { past } else { end };
            let last = edits.as_array().unwrap().last().unwrap();
            assert_eq!(
                last["range"]["end"],
                json!({ "line": line, "character": character }),
                "{name} {file}: {edits}"
            );
        }
    }
}

#[test]
fn a_fix_at_the_end_of_a_file_without_a_final_newline_adds_no_empty_line_in_neovim() {
    let text = "x = 1";
    let dir = project(&[("a.py", text)]);
    let path = dir.path().join("a.py");
    for (name, [line, character]) in [("Neovim", [1, 0]), ("Emacs", [0, 5])] {
        let mut client = Client::start_as(dir.path(), &json!({}), name);
        client.open(&path, text);
        assert_eq!(rules(&client.published(&path, 1)), ["final-newline"]);
        let actions = client.actions(&path, &everywhere(), &["quickfix"]);
        let edit = &actions[0]["edit"]["changes"][uri(&path)][0];
        assert_eq!(
            edit["range"]["end"],
            json!({ "line": line, "character": character }),
            "{name}: {actions:?}"
        );
    }
}

#[test]
fn a_file_without_a_linter_is_logged_and_not_shown_to_the_user() {
    let dir = project(&[("a.css", "a {\n  color: red;\n}\n")]);
    let path = dir.path().join("a.css");
    let mut client = Client::start(dir.path(), &json!({}));
    client.open(&path, "a {\n  color: red;\n}\n");
    let said = client.wait(|message| {
        let text = message["params"]["message"].as_str();
        text.is_some_and(|text| text.contains("has no linter"))
    });
    assert_eq!(said["method"], "window/logMessage", "{said}");
}

#[test]
fn a_buffer_without_a_name_is_formatted_and_has_no_findings() {
    let dir = project(&[]);
    let mut client = Client::start(dir.path(), &json!({}));
    let text = "import os\nx = {  'a':1 }\n";
    for uri in ["file://", "file:///", "untitled:Untitled-1"] {
        client.tell(
            "textDocument/didOpen",
            &json!({ "textDocument": { "uri": uri, "languageId": "python", "version": 1, "text": text } }),
        );
        let edits = client
            .ask(
                "textDocument/formatting",
                &json!({ "textDocument": { "uri": uri }, "options": { "tabSize": 4, "insertSpaces": true } }),
            )
            .unwrap();
        assert_eq!(
            apply(text, &edits),
            "import os\n\nx = {\"a\": 1}\n",
            "{uri}"
        );
    }
    client.tell(
        "textDocument/didClose",
        &json!({ "textDocument": { "uri": "file://" } }),
    );
    let gone = client.wait(|message| message["method"] == "textDocument/publishDiagnostics");
    assert_eq!(gone["params"]["diagnostics"], json!([]), "{gone}");
}
