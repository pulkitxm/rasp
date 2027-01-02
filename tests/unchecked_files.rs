use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const CONFLICT: &str = "let a = 1;\n<<<<<<< HEAD\nlet b = 1;\n=======\nlet b = 2;\n>>>>>>> x\n";

fn folder(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = folder(files);
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

fn command(dir: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[track_caller]
fn expect(dir: &Path, arguments: &[&str], code: i32, names: &str) {
    drop(heard(dir, arguments, code, names));
}

#[track_caller]
fn heard(dir: &Path, arguments: &[&str], code: i32, names: &str) -> String {
    let output = command(dir, arguments).output().unwrap();
    let said = said(&output);
    assert_eq!(output.status.code(), Some(code), "{arguments:?}\n{said}");
    assert!(said.contains(names), "{arguments:?}\n{said}");
    said
}

fn ask_mcp(dir: &Path, calls: &[(&str, Value)]) -> Vec<Value> {
    let mut server = command(dir, &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut lines = BufReader::new(server.stdout.take().unwrap()).lines();
    let mut ask = |request: Value| -> Value {
        writeln!(input, "{request}").unwrap();
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
    };
    drop(ask(
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "t", "version": "1"}
        }}),
    ));
    let answers = calls
        .iter()
        .map(|(name, arguments)| {
            let answer = ask(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}));
            answer
                .pointer("/result/structuredContent")
                .unwrap_or_else(|| panic!("{answer}"))
                .clone()
        })
        .collect();
    server.kill().unwrap();
    drop(server.wait());
    answers
}

#[test]
fn text_in_another_encoding_is_checked_and_never_written() {
    let latin = |text: &str| [b"// Ren\xe9\n", text.as_bytes()].concat();
    let wide = |text: &str| {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    };
    for (name, bytes) in [
        ("a.js", latin(CONFLICT)),
        ("a.py", latin(CONFLICT)),
        ("a.md", latin(CONFLICT)),
        ("a.txt", latin(CONFLICT)),
        ("a.cs", wide(CONFLICT)),
    ] {
        let dir = project(&[(name, &bytes)]);
        for arguments in [
            &["check"][..],
            &["check", "--fix"],
            &["check", "--format", "json"],
            &["check", name],
        ] {
            expect(dir.path(), arguments, 1, "conflict-markers");
        }
        assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), bytes);
        std::fs::write(dir.path().join(name), latin("let a = 1;\n")).unwrap();
        expect(dir.path(), &["check"], 0, "");
    }
}

#[test]
fn a_blank_that_a_fix_cannot_remove_stays_a_finding() {
    let bytes = b"const a = '\xe9';   \n";
    let dir = project(&[("a.js", bytes)]);
    let arguments = ["check", "--fix", "--deny-warnings"];
    expect(dir.path(), &arguments, 1, "trailing-whitespace");
    assert_eq!(std::fs::read(dir.path().join("a.js")).unwrap(), bytes);
}

#[test]
fn source_with_a_nul_byte_fails_a_strict_run_and_is_named() {
    let dir = project(&[
        ("null.js", b"\0let a = 1;\n// b\n"),
        ("data.bin", b"\0\x01\x02"),
        ("logo.ai", b"%PDF-1.5\r%\xe2\xe3  \n"),
    ]);
    for arguments in [
        &["check", "--strict"][..],
        &["check", "--fix", "--strict"],
        &["check", "--format", "json", "--strict"],
        &["spell", "--strict"],
        &["spell", "--fix", "--strict"],
        &["fmt", "--check", "--strict"],
    ] {
        let said = heard(dir.path(), arguments, 2, "null.js");
        assert!(!said.contains("  data.bin: "), "{said}");
    }
    let skipped = "1 contains a NUL byte";
    for arguments in [&["check"][..], &["spell"]] {
        expect(dir.path(), arguments, 0, skipped);
    }
    std::fs::remove_file(dir.path().join("null.js")).unwrap();
    expect(dir.path(), &["check"], 0, "");
    expect(dir.path(), &["spell"], 0, "");
}

#[test]
fn source_that_git_crypt_locked_passes() {
    let dir = project(&[("a.js", b"\0GITCRYPT\0\x01\x02\x03")]);
    expect(dir.path(), &["check"], 0, "");
    expect(dir.path(), &["spell"], 0, "");
}

#[test]
fn an_unread_file_stays_unread_when_the_result_is_cached() {
    let dir = project(&[("null.js", b"\0let a = 1;\n")]);
    let cache = tempfile::tempdir().unwrap();
    for _ in 0..3 {
        let output = command(dir.path(), &["check", "--strict"])
            .env_remove("RASP_NO_CACHE")
            .env("RASP_CACHE_DIR", cache.path())
            .output()
            .unwrap();
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("null.js"), "{said}");
    }
}

#[test]
fn a_file_over_its_budget_is_still_checked() {
    let large = format!("{}{CONFLICT}", "let a = 1;\n".repeat(110_000));
    let dir = project(&[("big.js", large.as_bytes())]);
    let said = heard(dir.path(), &["check"], 1, "conflict-markers");
    assert!(said.contains("budget is"), "{said}");
    let huge = format!("{}{CONFLICT}", "let a = 1;\n".repeat(1_000_000));
    std::fs::write(dir.path().join("big.js"), huge).unwrap();
    for arguments in [&["check"][..], &["check", "--fix"]] {
        expect(dir.path(), arguments, 0, "too large for the other rules");
    }
}

#[test]
fn a_quiet_lint_names_the_python_it_could_not_check() {
    for (bytes, code, named) in [
        (&b"x = \"\xe9\"\n"[..], 2, "bad.py"),
        (b"def (:\n", 1, "3 errors"),
    ] {
        let dir = project(&[("bad.py", bytes)]);
        expect(dir.path(), &["lint", "-q"], code, named);
        expect(dir.path(), &["lint", "--fix", "-q"], code, named);
        expect(dir.path(), &["lint", "--add-noqa", "-q"], 2, "bad.py");
    }
}

#[test]
fn reports_for_machines_name_unchecked_files() {
    let config = br#"{"overrides": [{"files": "a.hbs.js", "options": {"parser": "lwc"}}]}"#;
    let dir = project(&[(".prettierrc", config), ("a.hbs.js", b"let a = 1;\n")]);
    for format in ["json", "sarif"] {
        let output = command(dir.path(), &["fmt", "--check", "--output-format", format])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{format}");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains("a.hbs.js"), "{format}: {report}");
    }
}

#[test]
fn an_agent_is_told_which_files_were_not_checked() {
    let large = "let a = 1;\n".repeat(1_100_000);
    let font = format!("const a=\"{}\";", "a".repeat(10));
    let packed = format!(
        "{}\n",
        format!("{font}function b(c){{return c+1}};b(2);").repeat(60)
    );
    let dir = project(&[
        ("big.js", large.as_bytes()),
        ("null.js", b"\0let a = 1;\n"),
        ("packed.js", packed.as_bytes()),
        ("rasp.toml", b"[rules]\nmax-file-size = \"off\"\n"),
    ]);
    let answers = ask_mcp(
        dir.path(),
        &[
            ("check", json!({"paths": ["big.js", "null.js"]})),
            ("fix", json!({"paths": ["null.js"]})),
            ("format", json!({"paths": ["null.js", "packed.js"]})),
            ("check", json!({"paths": ["rasp.toml"]})),
        ],
    );
    let [check, fix, format, clean] = answers.as_slice() else {
        panic!("{answers:?}");
    };
    assert!(check["skipped"].to_string().contains("big.js"), "{check}");
    assert!(check["skipped"].to_string().contains("null.js"), "{check}");
    assert!(fix["skipped"].to_string().contains("null.js"), "{fix}");
    assert!(
        format["skipped"].to_string().contains("null.js"),
        "{format}"
    );
    assert!(
        format["skipped"].to_string().contains("packed.js"),
        "{format}"
    );
    assert_eq!(clean["failed"], json!([]), "{clean}");
}

#[test]
fn an_agent_does_not_change_a_listed_file_outside_a_repository() {
    let list = format!("{HEX}  ../src/a.txt\n");
    let dir = folder(&[
        ("rasp.toml", b""),
        ("src/a.txt", b"a  \n"),
        ("meta/SHA256SUMS", list.as_bytes()),
    ]);
    let answers = ask_mcp(dir.path(), &[("fix", json!({}))]);
    assert_eq!(
        std::fs::read(dir.path().join("src/a.txt")).unwrap(),
        b"a  \n"
    );
    let [answer] = answers.as_slice() else {
        panic!("{answers:?}");
    };
    assert!(
        answer["left_alone"].to_string().contains("src/a.txt"),
        "{answer}"
    );
}

#[test]
fn a_search_for_dead_code_fails_when_a_config_does_not_parse() {
    let source: &[(&str, &[u8])] = &[
        ("package.json", b"{\"name\":\"a\",\"main\":\"src/main.js\"}"),
        (
            "src/main.js",
            b"import { a } from '@/lib.js';\nconsole.log(a);\n",
        ),
        ("src/lib.js", b"export const a = 1;\nexport const b = 2;\n"),
    ];
    let config = b"{\"compilerOptions\":{,,\"paths\":{\"@/*\":[\"./src/*\"]}}}";
    let dir = project(&[source, &[("tsconfig.json", config)]].concat());
    for arguments in [
        &["deadcode"][..],
        &["deadcode", "--fix", "--allow-remove-files"],
        &["deadcode", "--reporter", "json"],
    ] {
        expect(dir.path(), arguments, 2, "tsconfig.json");
        let text = std::fs::read(dir.path().join("src/lib.js")).unwrap();
        assert_eq!(text, source[2].1, "{arguments:?}");
    }

    let dir = project(&[
        (
            "package.json",
            b"{\"name\":\"r\",\"workspaces\":[\"packages/*\"]}",
        ),
        (
            "packages/x/package.json",
            b"{\"name\":\"x\",\"dependencies\":{,}}",
        ),
        ("packages/x/index.js", b"export const a = 1;\n"),
    ]);
    let arguments = ["deadcode", "--fix", "--allow-remove-files"];
    expect(dir.path(), &arguments, 2, "packages/x/package.json");
    assert!(dir.path().join("packages/x/index.js").is_file());
}

#[test]
fn a_page_with_a_broken_module_stops_the_removal_of_code() {
    let dir = project(&[
        (
            "package.json",
            b"{\"name\":\"a\",\"dependencies\":{\"b\":\"1\"},\"scripts\":{\"dev\":\"vite\"},\"devDependencies\":{\"vite\":\"5\"}}",
        ),
        (
            "index.html",
            b"<script type=\"module\">\nimport { a } from './a.js';\nconst = ;\n</script>\n",
        ),
        ("a.js", b"export const a = 1;\n"),
    ]);
    let arguments = ["deadcode", "--fix", "--allow-remove-files"];
    expect(dir.path(), &arguments, 2, "index.html");
    assert!(dir.path().join("a.js").is_file());

    std::fs::write(
        dir.path().join("index.html"),
        "<script type=\"module\">\nimport b from 'b';\nb();\n</script>\n",
    )
    .unwrap();
    let said = said(&command(dir.path(), &["deadcode"]).output().unwrap());
    assert!(!said.contains("package.json"), "{said}");
}

#[cfg(unix)]
fn with_tool(dir: &Path, name: &str, script: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let tool = dir.join(name);
    std::fs::write(&tool, script).unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    tool
}

#[cfg(unix)]
#[test]
fn source_that_its_linter_silently_skips_is_named() {
    let tools = tempfile::tempdir().unwrap();
    let swiftlint = with_tool(tools.path(), "swiftlint", "#!/bin/sh\necho '[]'\n");
    let go = with_tool(
        tools.path(),
        "go",
        "#!/bin/sh\necho 'a.go:1:7: illegal UTF-8 encoding' >&2\nexit 1\n",
    );
    for (name, more, code) in [
        ("a.swift", None, 2),
        ("a.go", Some(("go.mod", &b"module a\n\ngo 1.21\n"[..])), 1),
    ] {
        let mut files = vec![(name, &b"// Ren\xe9\n"[..])];
        files.extend(more);
        let dir = project(&files);
        let output = command(dir.path(), &["lint", "--strict"])
            .env("RASP_SWIFTLINT", &swiftlint)
            .env("RASP_GO", &go)
            .output()
            .unwrap();
        let said = said(&output);
        assert_eq!(output.status.code(), Some(code), "{name}: {said}");
        assert!(said.contains(name), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn a_finding_without_a_fix_in_a_generated_file_is_only_a_finding() {
    let tools = tempfile::tempdir().unwrap();
    let report = |fix: &str| {
        format!(
            "#!/bin/sh\necho '{{\"comments\":[{{\"file\":\"a.sh\",\"line\":3,\"endLine\":3,\"column\":1,\"endColumn\":2,\"level\":\"style\",\"code\":2006,\"message\":\"m\",\"fix\":{fix}}}]}}'\nexit 1\n"
        )
    };
    let replacement = "{\"replacements\":[{\"line\":3,\"endLine\":3,\"column\":1,\"endColumn\":2,\"replacement\":\"f\",\"precedence\":1,\"insertionPoint\":\"beforeStart\"}]}";
    let text = b"#!/bin/sh\n# Code generated by x. DO NOT EDIT.\n`a`\n";
    for (fix, code) in [("null", 0), (replacement, 1)] {
        let shellcheck = with_tool(tools.path(), "shellcheck", &report(fix));
        let dir = project(&[("a.sh", text)]);
        let output = command(dir.path(), &["lint", "--fix"])
            .env("RASP_SHELLCHECK", &shellcheck)
            .output()
            .unwrap();
        let said = said(&output);
        assert_eq!(output.status.code(), Some(code), "{fix}: {said}");
        assert!(said.contains("SC2006"), "{said}");
        assert_eq!(std::fs::read(dir.path().join("a.sh")).unwrap(), text);
    }
}

#[test]
fn a_block_that_holds_its_own_hash_is_not_formatted() {
    let text = "# [[[cog\n# import cog\n# ]]]\nx=1\ny  = 2\n# [[[end]]] (checksum: 831bde2545f1c461728d1cce1a74ed79)\n";
    let dir = project(&[("a.py", text.as_bytes())]);
    expect(dir.path(), &["fmt", "--check"], 1, "a.py");
    expect(dir.path(), &["fmt"], 1, "a.py");
    let after = std::fs::read(dir.path().join("a.py")).unwrap();
    assert_eq!(after, text.as_bytes());
}

#[test]
fn line_endings_of_a_mixed_manifest_stay() {
    let manifest = "[package]\r\nname = \"a\"\nversion = \"0.1.0\"\r\nedition = \"2021\"\n\n[dependencies]\r\nserde = \"1\"\nunused = \"1\"\r\n";
    let dir = project(&[
        ("Cargo.toml", manifest.as_bytes()),
        ("src/main.rs", b"use serde as _;\nfn main() {}\n"),
        (
            "vendor/unused/Cargo.toml",
            b"[package]\nname = \"unused\"\nversion = \"1.0.0\"\n",
        ),
    ]);
    drop(
        command(dir.path(), &["deadcode", "--fix"])
            .output()
            .unwrap(),
    );
    let after = std::fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
    assert_eq!(after, manifest.replace("unused = \"1\"\r\n", ""));
}

#[test]
fn a_config_that_cannot_be_loaded_stops_the_removal_of_files() {
    let main = b"import { a } from './lib.js'; console.log(a);\n";
    let lib = b"export const a = 1;\n";
    let manifest = br#"{"name":"a","main":"src/main.js"}"#;
    for config in [
        &br#"{"include":"src"}"#[..],
        br#"{"files":"a.ts"}"#,
        br#"{"compilerOptions":{"paths":{"@/*":"./src/*"}}}"#,
        b"// Ren\xe9\n{}",
    ] {
        let dir = project(&[
            ("package.json", manifest),
            ("src/main.js", main),
            ("src/lib.js", lib),
            ("tsconfig.json", config),
        ]);
        expect(
            dir.path(),
            &["deadcode", "--fix", "--allow-remove-files"],
            2,
            "tsconfig.json",
        );
        assert!(dir.path().join("src/lib.js").exists());
    }
}

#[test]
fn a_config_that_is_not_utf8_stops_the_removal_of_files() {
    type Files<'a> = &'a [(&'a str, &'a [u8])];
    let cases: [(&str, &str, Files<'_>); 3] = [
        (
            "packages/x/package.json",
            "packages/x/m.js",
            &[
                (
                    "package.json",
                    br#"{"name":"a","workspaces":["packages/*"]}"#,
                ),
                (
                    "packages/x/package.json",
                    b"{\"name\":\"x\",\"author\":\"Ren\xe9\",\"main\":\"m.js\"}",
                ),
                ("packages/x/m.js", b"console.log(1);\n"),
            ],
        ),
        (
            "pnpm-workspace.yaml",
            "packages/x/m.js",
            &[
                ("package.json", br#"{"name":"a"}"#),
                (
                    "pnpm-workspace.yaml",
                    b"# Ren\xe9\npackages:\n  - packages/*\n",
                ),
                ("packages/x/package.json", br#"{"name":"x","main":"m.js"}"#),
                ("packages/x/m.js", b"console.log(1);\n"),
            ],
        ),
        (
            "index.html",
            "a.js",
            &[
                (
                    "package.json",
                    br#"{"name":"a","devDependencies":{"vite":"1"},"scripts":{"dev":"vite"}}"#,
                ),
                ("vite.config.js", b"export default {};\n"),
                (
                    "index.html",
                    b"<p>Ren\xe9</p>\n<script type=\"module\">import \"./a.js\"</script>\n",
                ),
                ("a.js", b"console.log(1);\n"),
            ],
        ),
    ];
    for (config, live, files) in cases {
        let dir = project(files);
        expect(
            dir.path(),
            &["deadcode", "--fix", "--allow-remove-files"],
            2,
            config,
        );
        assert!(dir.path().join(live).exists(), "{live}");
    }
}

#[test]
fn a_manifest_that_is_not_utf8_fails_the_search_for_dead_code() {
    for (manifest, source) in [("Cargo.toml", "src/main.rs"), ("pyproject.toml", "a.py")] {
        let dir = project(&[
            (manifest, b"# Ren\xe9\n[project]\nname = \"a\"\n"),
            (source, b"\n"),
        ]);
        expect(dir.path(), &["deadcode"], 2, manifest);
    }
}

#[test]
fn a_very_large_file_in_another_encoding_is_named() {
    let line = b"let a = 1;\n";
    let body = line.repeat(1_100_000);
    let latin = [&b"// Ren\xe9\n"[..], &body].concat();
    let nul = [&b"\0\n"[..], &body].concat();
    let dir = project(&[
        ("latin.js", &latin),
        ("null.js", &nul),
        ("rasp.toml", b"[rules]\nmax-file-size = \"off\"\n"),
    ]);
    expect(dir.path(), &["check"], 0, "2 over the size limit");
    let said = heard(dir.path(), &["check", "--strict"], 2, "latin.js");
    assert!(said.contains("null.js"), "{said}");
}

#[test]
fn python_that_cannot_be_read_is_in_the_report_without_its_rule() {
    let dir = project(&[
        ("b.py", b"x = \"\xe9\"\n"),
        ("ruff.toml", b"[lint]\nselect = [\"F\"]\n"),
    ]);
    let output = command(dir.path(), &["lint", "--output-format", "json"])
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert!(report["failed"].to_string().contains("b.py"), "{report}");
    let answers = ask_mcp(dir.path(), &[("lint", json!({}))]);
    assert!(answers[0].to_string().contains("b.py"), "{answers:?}");
}

#[test]
fn text_that_starts_like_a_pdf_is_checked() {
    let conflict = format!("%PDF-related options for hyperref\n{CONFLICT}");
    let dir = project(&[
        ("a.tex", conflict.as_bytes()),
        (
            "b.txt",
            &[
                &b"\xcf\xf0\xe8\xe2\xe5\xf2 \xec\xe8\xf0\n"[..],
                CONFLICT.as_bytes(),
            ]
            .concat(),
        ),
        ("d.txt", b"%PDF-1.4\n1 0 obj  \n%%EOF"),
        ("c.ai", b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n1 0 obj  \n"),
    ]);
    let said = heard(dir.path(), &["check"], 1, "a.tex");
    assert!(said.contains("b.txt"), "{said}");
    assert!(!said.contains("c.ai"), "{said}");
    assert!(!said.contains("d.txt"), "{said}");
}

#[test]
fn a_file_in_another_encoding_is_named_as_not_fixed() {
    let dir = project(&[("a.js", b"// Ren\xe9\nlet a = 1;  \n")]);
    let reason = "not fixed: a file in another encoding than UTF-8";
    expect(dir.path(), &["check"], 0, "trailing whitespace");
    expect(dir.path(), &["check", "--fix"], 1, reason);
    expect(dir.path(), &["check", "--fix", "-q"], 1, "a.js");
    let answers = ask_mcp(dir.path(), &[("fix", json!({}))]);
    assert!(
        answers[0]["left_alone"].to_string().contains("a.js"),
        "{answers:?}"
    );
}

#[test]
fn spell_names_utf16_that_it_cannot_decode() {
    let odd = [&b"\xff\xfe"[..], b"/\0/\0 \0a\0", b"x"].concat();
    let dir = project(&[("odd.js", &odd)]);
    expect(dir.path(), &["spell"], 0, "Skipped 1 file");
    expect(dir.path(), &["spell", "--strict"], 2, "odd.js");
    expect(dir.path(), &["spell", "--strict", "odd.js"], 2, "odd.js");
}

#[test]
fn json_with_a_byte_order_mark_is_valid() {
    let dir = project(&[("a.json", b"\xef\xbb\xbf{\"a\": 1}\n")]);
    expect(dir.path(), &["check"], 0, "no problems");
    std::fs::write(dir.path().join("a.json"), b"\xef\xbb\xbf{\n\"a\" 1}\n").unwrap();
    expect(dir.path(), &["check"], 1, "2:5");
}

#[test]
fn a_blank_after_an_escape_character_stays() {
    let power = "Get-ChildItem `\n  -Path x ` \nWrite-Host \"b\"\n";
    let dir = project(&[("a.ps1", power.as_bytes()), ("a.js", b"let a = `b`  \n")]);
    let said = heard(
        dir.path(),
        &["check", "--fix"],
        0,
        "the next line would join this one",
    );
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("a.ps1"), power, "{said}");
    assert_eq!(read("a.js"), "let a = `b`\n", "{said}");
}

#[test]
fn a_cog_block_with_a_checksum_is_left_alone_in_prose() {
    let output = "* one \n* two\n";
    let block = format!(
        "<!-- [[[cog\nimport cog\ncog.outl(\"* one \")\ncog.outl(\"* two\")\n]]] -->\n{output}<!-- [[[end]]] (sum: ySCsEabxNw) -->\n"
    );
    let dir = project(&[
        ("README.md", block.as_bytes()),
        ("a.rst", block.as_bytes()),
        ("a.txt", block.as_bytes()),
    ]);
    expect(dir.path(), &["fmt"], 1, "README.md");
    expect(dir.path(), &["check", "--fix"], 1, "a.rst");
    for name in ["README.md", "a.rst", "a.txt"] {
        let now = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(now, block, "{name}");
    }
}

#[test]
fn text_with_a_nul_byte_on_the_input_of_fmt_stays() {
    let dir = project(&[]);
    for (name, more, code) in [
        ("a.sh", None, 0),
        ("a.md", None, 0),
        ("a.sh", Some("--check"), 2),
        ("a.md", Some("--check"), 2),
    ] {
        let mut child = command(dir.path(), &["fmt", "--stdin-filepath", name])
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let text = b"x=1\n#\0b\n";
        child.stdin.take().unwrap().write_all(text).unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(code), "{name}");
        assert_eq!(output.stdout.is_empty(), more.is_some(), "{name}");
        assert!(more.is_some() || output.stdout == text, "{name}");
        assert!(said(&output).contains("NUL byte"), "{name}");
    }
}

#[test]
fn code_that_a_licence_name_covers_is_fixed() {
    let text = b"// Copyright (c) 2024 Acme Inc.\na  \n";
    let dir = project(&[("copyright.dart", text), ("app_notice.lua", text)]);
    expect(dir.path(), &["check", "--fix"], 0, "fixed 2 problems");
}

#[test]
fn a_dependency_of_rust_that_is_used_or_named_by_a_feature_stays() {
    let manifest = |features: &str| {
        format!(
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n{features}\n[dependencies]\nlog = {{ version = \"0.4\", optional = true }}\n"
        )
    };
    let unused = "fn main() {}\n";
    let cases = [
        ("", "fn f() { ::log::info!(\"a\"); }\n"),
        ("", "fn f(x: Vec<::log::T>) {}\n"),
        ("", "impl A for ::log::T {}\n"),
        ("", "fn f() -> ::log::T {}\n"),
        ("", "#[serde(with = \"log\")]\nstruct A;\n"),
        ("", "use {log, std::fmt};\n"),
        ("", "use {std::{fmt, io}, log};\n"),
        ("", "use {std::fmt, r#log};\n"),
        ("", "use /* a */ log /* b */ as _;\n"),
        ("[features]\ndefault = [\"log/std\"]", unused),
        ("[features]\nx = [\"dep:log\"]", unused),
        ("[features]\nx = [\"log?/std\"]", unused),
        ("[features]\nx = [\"log\"]", unused),
    ];
    for (features, code) in cases {
        let manifest = manifest(features);
        let dir = project(&[
            ("Cargo.toml", manifest.as_bytes()),
            ("src/main.rs", code.as_bytes()),
        ]);
        expect(dir.path(), &["deadcode", "--fix"], 0, "");
        let now = std::fs::read_to_string(dir.path().join("Cargo.toml")).unwrap();
        assert_eq!(now, manifest, "{features} {code}");
    }
    for code in [
        unused,
        "use {std::log, a::{log}};\n",
        "fn f() { a::log::b(); }\n",
    ] {
        let manifest = manifest("[features]\nlog = []\nx = [\"log\"]");
        let dir = project(&[
            ("Cargo.toml", manifest.as_bytes()),
            ("src/main.rs", code.as_bytes()),
        ]);
        expect(dir.path(), &["deadcode"], 1, "log");
    }
}

#[test]
fn a_config_with_only_comments_is_a_config() {
    let dir = project(&[
        ("package.json", br#"{"name":"a","main":"a.js"}"#),
        ("a.js", b"import './b.js';\n"),
        ("b.js", b"console.log(1);\n"),
        ("tsconfig.json", b"// nothing\n/* here */\n"),
    ]);
    expect(dir.path(), &["deadcode"], 0, "");
}

#[test]
fn an_agent_is_told_that_a_file_is_too_large_to_fix() {
    let large = "let a = 1;  \n".repeat(900_000);
    let dir = project(&[("big.js", large.as_bytes())]);
    let answers = ask_mcp(dir.path(), &[("fix", json!({"dry_run": true}))]);
    assert!(
        answers[0]["skipped"].to_string().contains("big.js"),
        "{answers:?}"
    );
}

#[test]
fn a_bracket_that_closes_at_its_key_is_yaml() {
    for (before, after) in [
        ("t: [\n  \"x\",\n]\n", "t: [\"x\"]\n"),
        (
            "a:\n  - b: {\n      \"x\": 1,\n    }\n",
            "a:\n  - b: { \"x\": 1 }\n",
        ),
    ] {
        let dir = project(&[("a.yml", before.as_bytes())]);
        expect(dir.path(), &["fmt"], 0, "");
        let now = std::fs::read_to_string(dir.path().join("a.yml")).unwrap();
        assert_eq!(now, after);
    }
}

#[test]
fn files_beside_the_code_do_not_fail_a_search_for_dead_code() {
    let dir = project(&[
        (
            "package.json",
            br#"{"name":"a","main":"src/a.js","scripts":{"c":"jest -c data.png"}}"#,
        ),
        ("src/a.js", b"console.log(1);\n"),
        ("data.png", b"\x89PNG\0\xff"),
        (".gitignore", b".DS_Store\n"),
        (".husky/.DS_Store", b"\0\0\0\x01Bud1\0\xff\xfe"),
        (".husky/pre-commit", b"# Ren\xe9\n"),
        ("public/a.css", b"/* \xe9 */\n"),
    ]);
    let said = said(&command(dir.path(), &["deadcode"]).output().unwrap());
    assert!(!said.contains("skipped"), "{said}");
}

#[test]
fn a_report_names_a_file_once() {
    let dir = project(&[
        ("package.json", br#"{"name":"a","main":"a.js"}"#),
        ("a.js", b"import './b.js';\n"),
        ("b.js", b"console.log(1);\n"),
        ("tsconfig.json", b"{\"compilerOptions\": }"),
    ]);
    let output = command(dir.path(), &["deadcode", "--reporter", "json"])
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(report.matches("tsconfig.json").count(), 1, "{report}");
}

#[test]
fn an_entry_of_another_kind_lists_nothing() {
    let entry = format!("{{\"name\":\"a.js\",\"sha256\":\"{HEX}\"}}\n");
    let dir = project(&[
        ("entry.json", entry.as_bytes()),
        ("a.js", b"let a = 1;  \n"),
    ]);
    expect(dir.path(), &["check", "--fix"], 0, "fixed 1 problem");
}

#[cfg(unix)]
#[test]
fn a_folder_without_permission_stops_the_search_for_dead_code() {
    use std::os::unix::fs::PermissionsExt as _;

    let cargo = b"[package]\nname = \"a\"\nversion = \"0.1.0\"\n[dependencies]\nlog = \"1\"\n";
    let python = b"[project]\nname = \"a\"\ndependencies = [\"requests\"]\n";
    for (manifest, text, root, file, code) in [
        (
            "Cargo.toml",
            &cargo[..],
            "src/lib.rs",
            "src/m/mod.rs",
            &b"use log::a;\n"[..],
        ),
        (
            "pyproject.toml",
            python,
            "a.py",
            "src/m/b.py",
            b"import requests\n",
        ),
    ] {
        let dir = project(&[(manifest, text), (root, b"\n"), (file, code)]);
        let folder = dir.path().join("src/m");
        let set = |mode| {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set(0o000);
        if std::fs::read_dir(&folder).is_err() {
            expect(dir.path(), &["deadcode", "--fix"], 2, "src/m");
            let now = std::fs::read(dir.path().join(manifest)).unwrap();
            assert_eq!(now, text);
        }
        set(0o755);
    }
}

#[test]
fn a_folder_named_like_a_file_is_no_unread_file() {
    let dir = project(&[
        (
            "Cargo.toml",
            b"[package]\nname = \"a\"\nversion = \"0.1.0\"\n\n[dependencies]\nlost-crate = \"1\"\n",
        ),
        ("src/main.rs", b"fn main() {}\n"),
        ("src/base.rs/note.txt", b"a\n"),
        (
            "package.json",
            b"{ \"main\": \"index.js\", \"dependencies\": { \"lost-package\": \"1\" } }\n",
        ),
        ("index.js", b"console.log(1);\n"),
        ("page.php", b"<?php\n"),
        ("site.html/note.txt", b"a\n"),
        ("block.json/note.txt", b"a\n"),
    ]);
    let said = heard(dir.path(), &["deadcode"], 1, "lost-crate");
    assert!(said.contains("lost-package"), "{said}");
    assert!(!said.contains("cannot"), "{said}");
}

#[cfg(feature = "js")]
#[test]
fn a_biome_config_that_cannot_be_used_says_why() {
    let deep = format!("{{\"a\":{}{}}}\n", "[".repeat(3000), "]".repeat(3000));
    for (config, why) in [
        (r#"{"extends":["./biome.json"]}"#, "extends itself"),
        (&deep, "nested"),
    ] {
        let dir = project(&[("biome.json", config.as_bytes()), ("a.js", b"a();\n")]);
        let told = heard(
            dir.path(),
            &["fmt", "--check", "a.js"],
            2,
            "failed biome.json",
        );
        assert!(told.contains(why), "{told}");
    }
}
