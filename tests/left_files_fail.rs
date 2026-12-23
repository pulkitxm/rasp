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
    ] {
        for how in [&[][..], &["--check"], &["-l"], &["-q"]] {
            let arguments = [&["fmt", "--stdin-filepath", name][..], how].concat();
            let output = run(dir.path(), &arguments, bytes);
            let said = said(&output);
            assert_eq!(output.status.code(), Some(code), "{arguments:?} {said}");
            let is_named = code == 2 && (name, how) != ("a.py", &["-q"]);
            assert_eq!(said.contains("rror: "), is_named, "{arguments:?} {said}");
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
    let large = "var needle = 1;\n".repeat(11 * 1024 * 1024 / 16 + 1);
    let dir = project(&[("bundle.js", large.as_bytes())]);
    for arguments in [&["fmt", "--check"][..], &["fmt"], &["lint"]] {
        expect(dir.path(), arguments, 2, "bundle.js");
    }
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
            return;
        }
        for command in [&["fmt", "--check"][..], &["check"], &["spell"], &["lint"]] {
            expect(dir.path(), command, 2, closed);
        }
        close(closed, open);
    }
}
