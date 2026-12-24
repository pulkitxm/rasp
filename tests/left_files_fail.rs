use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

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

fn listed(name: &str, text: &str) -> tempfile::TempDir {
    let sums = format!("{HEX}  {name}\n");
    project(&[(name, text.as_bytes()), ("SHA256SUMS", sums.as_bytes())])
}

fn run(dir: &Path, arguments: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(arguments)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    drop(stdin.write_all(input));
    drop(stdin);
    child.wait_with_output().unwrap()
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
    let output = run(dir, arguments, b"");
    let said = said(&output);
    assert_eq!(output.status.code(), Some(code), "{arguments:?}\n{said}");
    assert!(said.contains(names), "{arguments:?}\n{said}");
}

#[test]
fn no_way_to_fix_python_passes_a_refused_file() {
    for arguments in [
        &["lint", "--fix-only"][..],
        &["lint", "--fix-only", "b.py"],
        &["lint", "--fix-only", "-q"],
        &["lint", "--fix-only", "--exit-non-zero-on-fix"],
        &["lint", "--fix"],
        &["lint", "--diff"],
    ] {
        let dir = listed("b.py", "import os\n");
        expect(dir.path(), arguments, 1, "b.py");
        let text = std::fs::read_to_string(dir.path().join("b.py")).unwrap();
        assert_eq!(text, "import os\n", "{arguments:?}");
    }
    let dir = project(&[("b.py", b"import os\n")]);
    expect(dir.path(), &["lint", "--fix-only"], 0, "");
    assert_eq!(std::fs::read(dir.path().join("b.py")).unwrap(), b"");
}

#[test]
fn a_fix_that_leaves_only_warnings_in_a_refused_file_fails() {
    let warnings = "[rules]\ntrailing-whitespace = \"warn\"\ntypos = \"warn\"\n";
    let misspelled = ["# This is recie", "ved by the other side of it.\n"].concat();
    for (name, text, fix) in [
        ("a.txt", "a  \n", "check"),
        ("a.sh", misspelled.as_str(), "spell"),
    ] {
        let sums = format!("{HEX}  {name}\n");
        let dir = project(&[
            (name, text.as_bytes()),
            ("SHA256SUMS", sums.as_bytes()),
            ("rasp.toml", warnings.as_bytes()),
        ]);
        expect(dir.path(), &[fix], 0, name);
        for quiet in [&[][..], &["-q"], &["--format", "json"]] {
            let arguments = [&[fix, "--fix"][..], quiet].concat();
            expect(dir.path(), &arguments, 1, name);
        }
        let after = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(after, text);
    }
}

#[test]
fn a_script_fix_that_leaves_only_warnings_in_a_refused_file_fails() {
    let dir = listed("a.js", "debugger;\nexport const a = 1;\n");
    let config = br#"{"rules": {"no-debugger": "warn"}, "categories": {"correctness": "off"}}"#;
    std::fs::write(dir.path().join(".oxlintrc.json"), config).unwrap();
    expect(dir.path(), &["lint"], 0, "a.js");
    let arguments = ["lint", "--fix", "--fix-suggestions", "--fix-dangerously"];
    expect(dir.path(), &arguments, 1, "a.js");
}

#[test]
fn a_refused_file_is_forgiven_only_when_asked() {
    let dir = listed("b.py", "import os\n");
    for arguments in [
        &["lint", "--fix", "--exit-zero"][..],
        &["lint", "--fix", "-e"],
        &["lint", "--fix-only", "--exit-zero"],
    ] {
        expect(dir.path(), arguments, 0, "b.py");
    }
}

#[test]
fn a_refused_file_that_needs_no_change_passes() {
    let dir = listed("a.js", "const a = 1;\n");
    for arguments in [
        &["fmt"][..],
        &["fmt", "--check"],
        &["lint", "--fix"],
        &["check", "--fix"],
        &["spell", "--fix"],
    ] {
        expect(dir.path(), arguments, 0, "");
    }
}

#[test]
fn a_removed_export_in_a_refused_file_fails() {
    let sums = format!("{HEX}  src/used.ts\n");
    let dir = project(&[
        ("package.json", br#"{"name": "a", "main": "src/main.ts"}"#),
        ("src/main.ts", b"import { a } from \"./used\";\na();\n"),
        (
            "src/used.ts",
            b"export const a = () => b;\nexport const b = 1;\n",
        ),
        ("SHA256SUMS", sums.as_bytes()),
    ]);
    expect(dir.path(), &["deadcode", "--fix"], 1, "src/used.ts");
}

#[test]
fn a_file_no_formatter_can_read_fails_every_format_run() {
    let config = br#"{"overrides": [{"files": "a.hbs.js", "options": {"parser": "glimmer"}}]}"#;
    for (name, bytes, reason) in [
        ("a.ts", &b"const a = '\xe9'\n"[..], "as UTF-8 text"),
        ("a.ts", b"const a = '\0'\n", "contains a NUL byte"),
        ("a.hbs.js", b"a   =  1\n", "prettier's `glimmer` parser"),
    ] {
        let dir = project(&[(name, bytes), (".prettierrc", config), ("b.json", b"{}\n")]);
        for arguments in [
            &["fmt"][..],
            &["fmt", "-q"],
            &["fmt", "--check"],
            &["fmt", "--diff"],
            &["fmt", "-l"],
            &["fmt", name],
            &["fmt", "--check", "--output-format", "json"],
            &["fmt", "--check", "--output-format", "sarif"],
        ] {
            let output = run(dir.path(), arguments, b"");
            let said = said(&output);
            assert_eq!(output.status.code(), Some(2), "{arguments:?} {said}");
            assert!(said.contains(name), "{arguments:?} {said}");
            assert!(said.contains(reason), "{arguments:?} {said}");
        }
        assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), bytes);
    }
}

#[test]
fn text_from_an_editor_that_is_not_checked_fails() {
    let config = br#"{"overrides": [{"files": "a.hbs.js", "options": {"parser": "glimmer"}}]}"#;
    let ignored: &[u8] = b"ignored.ts\n";
    let dir = project(&[(".prettierrc", config), (".prettierignore", ignored)]);
    for (name, bytes, code) in [
        ("a.ts", &b"const a = '\xe9'\n"[..], 2),
        ("a.hbs.js", b"a   =  1\n", 2),
        ("a.py", b"a = '\xe9'\n", 2),
        ("ignored.ts", b"const a = '\xe9'\n", 0),
        ("a.png", b"\x89PNG\xe9", 0),
    ] {
        for how in [&[][..], &["--check"], &["-l"], &["-q"]] {
            let arguments = [&["fmt", "--stdin-filepath", name][..], how].concat();
            let output = run(dir.path(), &arguments, bytes);
            let said = said(&output);
            assert_eq!(output.status.code(), Some(code), "{arguments:?} {said}");
            if how.is_empty() && name != "a.py" {
                assert_eq!(output.stdout, bytes, "{name}");
            }
            let is_named = code == 2 && (name, how) != ("a.py", &["-q"]);
            assert_eq!(
                said.to_lowercase().contains("error: "),
                is_named,
                "{arguments:?} {said}"
            );
        }
    }
}

#[test]
fn a_video_with_the_extension_of_typescript_is_not_source() {
    let mut packets = Vec::new();
    for _ in 0..8 {
        packets.push(b'G');
        packets.extend([0xff; 187]);
    }
    let dir = project(&[("intro.ts", &packets), ("a.ts", b"const a = 1;\n")]);
    expect(dir.path(), &["fmt", "--check"], 0, "");
}

#[test]
fn a_file_over_the_size_limit_fails_and_is_named() {
    let large = "var needle = 1;\n".repeat(700_000);
    let dir = project(&[("bundle.js", large.as_bytes())]);
    for arguments in [&["fmt", "--check"][..], &["fmt"], &["lint"]] {
        expect(dir.path(), arguments, 2, "bundle.js");
    }
}

#[test]
fn a_large_script_that_the_config_ignores_passes() {
    let large = "var needle = 1;\n".repeat(700_000);
    let dir = project(&[
        ("bundle.js", large.as_bytes()),
        ("a.js", b"export const a = 1;\n"),
        (".oxlintrc.json", br#"{"ignorePatterns": ["bundle.js"]}"#),
    ]);
    let output = run(dir.path(), &["lint"], b"");
    let said = said(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("bundle.js"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_file_rasp_may_not_read_fails_and_is_named() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = project(&[
        ("a.js", b"const a = 1;\n"),
        ("locked/b.js", b"const b = 1;\n"),
    ]);
    let close = |name: &str, mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(dir.path().join(name), mode).unwrap();
    };
    for (closed, open) in [("a.js", 0o644), ("locked", 0o755)] {
        close(closed, 0);
        if std::fs::File::open(dir.path().join("a.js")).is_ok()
            && std::fs::read_dir(dir.path().join("locked")).is_ok()
        {
            close(closed, open);
            #[expect(clippy::disallowed_macros, reason = "a test that cannot run says so")]
            {
                eprintln!("skipped: this user may read every file");
            }
            return;
        }
        for command in [
            &["fmt", "--check"][..],
            &["check"],
            &["spell"],
            &["lint"],
            &["lint", "--exit-zero"],
            &["lint", "--fix"],
        ] {
            expect(dir.path(), command, 2, closed);
            expect(dir.path(), command, 2, closed);
        }
        close(closed, open);
    }
}

#[test]
fn python_that_cannot_be_checked_fails_every_way_to_lint() {
    for (text, plain) in [(&b"a = \"\xe9\"\n"[..], 2), (b"x = (\n", 1)] {
        let dir = project(&[("bad.py", text), ("good.py", b"a = 1\n")]);
        expect(dir.path(), &["lint"], plain, "bad.py");
        for arguments in [
            &["lint", "--fix-only"][..],
            &["lint", "--fix-only", "-q"],
            &["lint", "--fix-only", "--exit-non-zero-on-fix"],
            &["lint", "--diff"],
            &["lint", "--add-noqa"],
            &["lint", "--exit-zero"],
            &["lint", "-e"],
        ] {
            expect(dir.path(), arguments, 2, "bad.py");
        }
        assert_eq!(std::fs::read(dir.path().join("bad.py")).unwrap(), text);
    }
}

#[test]
fn scripts_that_are_not_utf8_fail_even_when_findings_are_forgiven() {
    let dir = project(&[("bad.js", b"const a = '\xe9';\n")]);
    for arguments in [&["lint"][..], &["lint", "--exit-zero"], &["lint", "--fix"]] {
        expect(dir.path(), arguments, 2, "bad.js");
    }
}

#[test]
fn a_reader_that_stops_early_does_not_turn_a_failure_into_a_success() {
    let large = "var needle = 1;\n".repeat(700_000);
    for (name, text, arguments) in [
        ("bundle.js", large.as_bytes(), &["fmt", "--check"][..]),
        ("bad.ts", b"const a = '\xe9'\n", &["fmt"]),
        ("bad.ts", b"const a = '\xe9'\n", &["fmt", "--check"]),
        ("bad.ts", b"const a = '\xe9'\n", &["fmt", "--diff"]),
        ("bad.ts", b"const a = '\xe9'\n", &["lint"]),
        ("bad.py", b"a = '\xe9'\n", &["fmt", "--check"]),
        ("bad.py", b"a = '\xe9'\n", &["lint"]),
        ("bad.py", b"a = '\xe9'\n", &["lint", "--fix"]),
    ] {
        let dir = project(&[(name, text), ("a.ts", b"const a   = 1\n")]);
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(arguments)
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{name} {arguments:?}");
    }
}

#[test]
fn short_flags_written_together_forgive_a_refused_file() {
    let dir = listed("b.py", "import os\n");
    expect(dir.path(), &["lint", "--fix", "-qe"], 0, "b.py");
}

#[test]
fn a_large_file_is_checked_when_its_budget_is_off() {
    let large = "a = 1;  \n".repeat(200_000);
    let dir = project(&[
        ("big.js", large.as_bytes()),
        ("rasp.toml", b"[rules]\nmax-file-size = \"off\"\n"),
    ]);
    expect(dir.path(), &["check", "--deny-warnings"], 1, "big.js");
    std::fs::remove_file(dir.path().join("rasp.toml")).unwrap();
    let arguments = ["check", "--deny-warnings", "--rule", "trailing-whitespace"];
    expect(dir.path(), &arguments, 1, "big.js");
    std::fs::write(dir.path().join("big.js"), large.repeat(6)).unwrap();
    expect(dir.path(), &arguments, 2, "big.js");
    let mut binary = vec![0; 11 * 1024 * 1024];
    binary[0] = b'a';
    std::fs::write(dir.path().join("big.js"), &binary).unwrap();
    expect(dir.path(), &arguments, 2, "big.js");
    std::fs::remove_file(dir.path().join("big.js")).unwrap();
    std::fs::write(dir.path().join("big.bin"), binary).unwrap();
    expect(dir.path(), &arguments, 0, "");
}

#[test]
fn python_that_is_not_utf8_fails_a_search_for_dead_code() {
    let dir = project(&[
        ("bad.py", b"a = \"\xe9\"\n"),
        ("good.py", b"print(1)\n"),
        ("pyproject.toml", b"[project]\nname = \"a\"\n"),
    ]);
    expect(dir.path(), &["deadcode"], 2, "bad.py");
}

#[test]
fn a_large_file_that_no_formatter_handles_passes() {
    let large = "a = 1\n".repeat(2_000_000);
    let dir = project(&[
        ("video.mp4", large.as_bytes()),
        ("data.csv", large.as_bytes()),
        ("notes", large.as_bytes()),
        ("a.ts", b"const a = 1;\n"),
    ]);
    let output = run(dir.path(), &["fmt", "--check"], b"");
    let said = said(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(!said.contains("skipped"), "{said}");
}

#[test]
fn python_of_a_newer_version_is_checked() {
    let text = b"import os\n\nmatch 1:\n    case _:\n        pass\n";
    let settings: &[u8] = b"target-version = \"py38\"\n";
    for arguments in [
        &["lint", "--fix-only"][..],
        &["lint", "--add-noqa"],
        &["lint", "--exit-zero"],
    ] {
        let dir = project(&[("m.py", text), ("ruff.toml", settings)]);
        expect(dir.path(), arguments, 0, "");
    }
}

#[test]
fn an_export_stays_when_a_script_that_may_use_it_cannot_be_read() {
    let used = b"export const a = () => 1;\nexport const b = 1;\n";
    let dir = project(&[
        ("package.json", br#"{"name": "a", "main": "src/main.ts"}"#),
        (
            "src/main.ts",
            b"import \"./bad\";\nimport { b } from \"./used\";\nconsole.log(b);\n",
        ),
        (
            "src/bad.ts",
            b"// \xe9\nimport { a } from \"./used\";\na();\n",
        ),
        ("src/used.ts", used),
    ]);
    expect(dir.path(), &["deadcode", "--fix"], 2, "bad.ts");
    let after = std::fs::read(dir.path().join("src/used.ts")).unwrap();
    assert_eq!(after, used);
}

#[cfg(unix)]
#[test]
fn a_file_its_linter_could_not_check_fails() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = project(&[
        ("a.sh", b"#!/bin/sh\necho 1\n"),
        ("rasp.toml", b"[limits]\ntimeout = 1\n"),
        ("tool", b"#!/bin/sh\nsleep 20\n"),
    ]);
    let tool = dir.path().join("tool");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .current_dir(dir.path())
        .env("RASP_SHELLCHECK", &tool)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = said(&output);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("a.sh"), "{said}");
}

#[test]
fn an_export_stays_when_a_script_that_uses_it_does_not_parse() {
    let used = b"export const a = () => 1;\nexport const b = 1;\n";
    for broken in [
        "import { a } from \"./used\";\nconst x = {{{ ;\na();\n",
        "import { a } from \"./used\";\n<<<<<<< HEAD\na();\n=======\na(1);\n>>>>>>> x\n",
    ] {
        let dir = project(&[
            ("package.json", br#"{"name": "a", "main": "src/main.ts"}"#),
            (
                "src/main.ts",
                b"import \"./bad\";\nimport { b } from \"./used\";\nconsole.log(b);\n",
            ),
            ("src/bad.ts", broken.as_bytes()),
            ("src/used.ts", used),
        ]);
        expect(dir.path(), &["deadcode"], 2, "bad.ts");
        expect(dir.path(), &["deadcode", "--fix"], 2, "bad.ts");
        let after = std::fs::read(dir.path().join("src/used.ts")).unwrap();
        assert_eq!(after, used);
    }
}

#[test]
fn a_large_minified_file_passes() {
    let large = "function a(b){return b?c(b):d(b)}".repeat(400_000);
    let dir = project(&[
        ("v.min.js", large.as_bytes()),
        ("bundle.js", large.as_bytes()),
        ("a.ts", b"const a = 1;\n"),
    ]);
    expect(dir.path(), &["fmt", "--check"], 0, "bundle.js");
}

#[test]
fn a_quiet_lint_names_a_script_that_it_could_not_read() {
    let dir = project(&[("bad.js", b"const a = '\xe9';\n")]);
    for arguments in [&["lint", "-q"][..], &["lint", "-q", "-e"], &["lint"]] {
        expect(dir.path(), arguments, 2, "bad.js");
    }
}

#[test]
fn a_python_file_that_raspignore_lists_may_have_a_syntax_error() {
    let dir = project(&[
        ("pyproject.toml", b"[project]\nname = \"a\"\n"),
        ("a.py", b"print(1)\n"),
        ("tests/old.py", b"print \"x\"\n"),
    ]);
    expect(dir.path(), &["deadcode"], 2, "old.py");
    std::fs::write(dir.path().join(".raspignore"), "tests/old.py\n").unwrap();
    expect(dir.path(), &["deadcode"], 0, "");

    let dir = project(&[
        ("api/pyproject.toml", b"[project]\nname = \"a\"\n"),
        ("api/a.py", b"def h():\n    return 1\n"),
        ("api/old/b.py", b"print \"x\"\n"),
        (
            "api/gen/c.py",
            b"from a import h\nprint(h())\ndef unused(): pass\n",
        ),
        (".raspignore", b"api/old/\napi/gen/\n"),
    ]);
    expect(dir.path(), &["deadcode"], 0, "");

    let dir = project(&[
        (
            "pyproject.toml",
            b"[project]\nname = \"a\"\ndependencies = [\"requests\"]\n",
        ),
        ("gen/bad.py", b"x = '\xe9'\n"),
        (
            "gen/c.py",
            b"import requests, missing\nprint(requests, missing)\n",
        ),
        ("build/lib/old.py", b"print \"x\"\n"),
        ("tmp/old.py", b"print \"x\"\n"),
        (".gitignore", b"tmp/\n"),
        (".raspignore", b"gen/\n"),
    ]);
    expect(dir.path(), &["deadcode"], 0, "");

    let dir = project(&[
        ("pyproject.toml", b"[project]\nname = \"a\"\n"),
        ("src/coverage/run.py", b"print \"x\"\n"),
    ]);
    expect(dir.path(), &["deadcode"], 2, "src/coverage/run.py");

    let dir = project(&[
        ("pyproject.toml", b"[project]\nname = \"a\"\n"),
        ("src/a/old.py", b"print \"x\"\n"),
        ("src/.raspignore", b"old.py\n"),
    ]);
    expect(dir.path(), &["deadcode"], 0, "");
}

#[cfg(unix)]
#[test]
fn a_raspignore_beside_the_target_of_a_link_counts() {
    let dir = project(&[
        (
            "app/pyproject.toml",
            b"[project]\nname = \"a\"\n[tool.vulture]\npaths = [\"link\"]\n",
        ),
        ("other/.raspignore", b"old.py\n"),
        ("other/pkg/old.py", b"def unused(): pass\n"),
    ]);
    let app = dir.path().join("app");
    std::os::unix::fs::symlink("../other/pkg", app.join("link")).unwrap();
    expect(&app, &["deadcode"], 0, "");
}

#[test]
fn a_checksum_list_in_an_ignored_folder_counts() {
    let text = "one \n";
    let digest = "5b6e0cb1f8f3ea1f1ea08a9c4f2ec0a4c1ab0a3de1a4f2f9d4d0ab2f2ed2b0aa";
    for folder in ["dist", "Release", "checksums"] {
        let list = format!("{digest}  ../a.txt\n");
        let ignored = format!("{folder}/\n");
        let dir = project(&[
            ("a.txt", text.as_bytes()),
            (".gitignore", ignored.as_bytes()),
            (&format!("{folder}/b2sums.txt"), list.as_bytes()),
        ]);
        let output = run(dir.path(), &["check", "--fix"], b"");
        let after = std::fs::read_to_string(dir.path().join("a.txt")).unwrap();
        assert_eq!(after, text, "{folder}: {}", said(&output));
        assert_eq!(output.status.code(), Some(1), "{folder}: {}", said(&output));
    }
}

#[test]
fn a_typo_inside_a_key_is_reported_and_kept() {
    let line = "MCAGA1\u{55}\u{45}AxMZQ0EgQ2VydCBTaWduaW5nIEF1dGhvcml0eTEhMB8GCSqGSIb3DQEJ";
    let text = format!("-----BEGIN CERTIFICATE-----\n{line}\n-----END CERTIFICATE-----\n");
    let dir = project(&[("a.txt", text.as_bytes())]);
    let output = run(dir.path(), &["spell", "--fix"], b"");
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let after = std::fs::read_to_string(dir.path().join("a.txt")).unwrap();
    assert_eq!(after, text);
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_closed_fails_only_the_runs_that_need_it() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = project(&[("a.js", b"const a = 1;\n"), ("shut/b.js", b"b();\n")]);
    std::fs::remove_dir(dir.path().join(".git")).unwrap();
    let git = |arguments: &[&str]| {
        let status = Command::new("git")
            .args(arguments)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "{arguments:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "a.js"]);
    let shut = dir.path().join("shut");
    let set = |mode| {
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o000);
    if std::fs::read_dir(&shut).is_err() {
        for command in ["lint", "fmt", "check", "spell"] {
            let mut staged = vec![command, "--staged"];
            let mut whole = vec![command];
            if command == "fmt" {
                staged.push("--check");
                whole.push("--check");
            }
            expect(dir.path(), &staged, 0, "");
            expect(dir.path(), &whole, 2, "shut");
        }
        let output = run(dir.path(), &["check", "--format", "json"], b"");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["summary"]["complete"], false, "{report}");
        assert!(report["failed"].to_string().contains("shut"), "{report}");
    }
    set(0o755);
}

#[test]
fn a_component_with_markup_that_is_no_script_is_read() {
    let page = "---\nimport { t } from \"./tpl\";\nconst name = t();\n---\n<!-- <script>{{{</script> -->\n<script type=\"application/ld+json\">{ \"@context\": \"https://schema.org\", \"@type\": \"WebSite\" }</script>\n<p>{name}</p>\n<script>import \"./side\"</script><script>console.log(1)</script>\n";
    let svelte = "<script lang=\"ts\" generics=\"T extends Array<string>\">\nimport { u } from \"./tpl\";\nu();\n</script>\n<svelte:head><script type=\"application/ld+json\">{ \"a\": \"b\", \"c\": 1 }</script></svelte:head>\n";
    let mdx = "import { v } from \"./tpl\"\n\n# Title\n\nimport duties are high here\n\n~~~js\nimport { nothing } from\n~~~\n\n````md\n```\nexport {{{\n```\n````\n\n{v()}\n";
    let tpl = "export const t = () => 1;\nexport const u = () => 1;\nexport const v = () => 1;\n";
    let dir = project(&[
        ("package.json", br#"{"name": "a", "main": "src/main.ts"}"#),
        (
            "src/main.ts",
            b"import \"./P.astro\";\nimport \"./S.svelte\";\nimport \"./D.mdx\";\n",
        ),
        ("src/P.astro", page.as_bytes()),
        ("src/S.svelte", svelte.as_bytes()),
        ("src/D.mdx", mdx.as_bytes()),
        ("src/side.ts", b"console.log(2);\n"),
        ("src/tpl.ts", tpl.as_bytes()),
    ]);
    expect(dir.path(), &["deadcode"], 0, "");
    std::fs::write(
        dir.path().join("src/S.svelte"),
        "<script>\nlet a = {{{ ;\n</script>\n",
    )
    .unwrap();
    expect(dir.path(), &["deadcode"], 2, "S.svelte");
}

#[test]
fn an_export_stays_when_a_script_of_a_later_project_does_not_parse() {
    let used = b"export const t = 1;\nexport const u = () => 1;\n";
    let dir = project(&[
        ("a/package.json", br#"{"name": "a", "main": "src/main.ts"}"#),
        (
            "a/src/main.ts",
            b"import { t } from \"./tpl\";\nconsole.log(t);\n",
        ),
        ("a/src/tpl.ts", used),
        ("b/package.json", br#"{"name": "b", "main": "src/main.ts"}"#),
        (
            "b/src/main.ts",
            b"import { u } from \"../../a/src/tpl\";\nconst x = {{{ ;\nu();\n",
        ),
    ]);
    expect(dir.path(), &["deadcode", "--fix"], 2, "b/src/main.ts");
    let after = std::fs::read(dir.path().join("a/src/tpl.ts")).unwrap();
    assert_eq!(after, used);
}
