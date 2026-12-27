use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const HEX: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn digest(text: &str) -> String {
    use sha2::Digest as _;
    use std::fmt::Write as _;

    let mut hex = String::new();
    for byte in sha2::Sha256::digest(text) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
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

fn rasp(dir: &Path, arguments: &[&str]) -> Output {
    command(dir, arguments).output().unwrap()
}

fn piped(dir: &Path, arguments: &[&str], input: &str) -> Output {
    let mut child = command(dir, arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

const SCRIPT: &str = "const a   = 1\n";
const PYTHON: &str = "a   =  1\n";
const REASON: &str = "not fixed: a file listed in a checksum file";

fn listed() -> tempfile::TempDir {
    let sums = format!("{HEX}  a.js\n{HEX}  b.py\n");
    project(&[("a.js", SCRIPT), ("b.py", PYTHON), ("SHA256SUMS", &sums)])
}

#[test]
fn a_refused_file_never_passes_a_format_check() {
    for name in ["a.js", "b.py", "."] {
        for how in [
            &["--check"][..],
            &["--check", "-q"],
            &["--check", "--log-level", "error"],
            &["--check", "--log-level", "silent"],
            &["--diff"],
            &["-l"],
        ] {
            let dir = listed();
            let arguments = [&["fmt"], how, &[name]].concat();
            let output = rasp(dir.path(), &arguments);
            let code = output.status.code();
            assert_eq!(code, Some(1), "{arguments:?}\n{}", err(&output));
            let is_silent = how.contains(&"silent");
            let note = "not changed, because they are listed in a checksum file: ";
            assert_eq!(err(&output).contains(note), !is_silent, "{arguments:?}");
        }
    }
}

#[test]
fn a_refused_file_comes_with_the_way_to_leave_it_out() {
    let advice = "to leave a file out on purpose, add it to `exclude` under [files] in rasp.toml";
    let dir = listed();
    for how in [&["fmt"][..], &["fmt", "--check"]] {
        let output = rasp(dir.path(), how);
        assert_eq!(output.status.code(), Some(1), "{how:?} {}", err(&output));
        let said = err(&output);
        assert_eq!(said.matches(advice).count(), 1, "{how:?} {said}");
    }
    let exclude = "[files]\nexclude = [\"a.js\", \"b.py\"]\n";
    std::fs::write(dir.path().join("rasp.toml"), exclude).unwrap();
    let output = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(!err(&output).contains(advice), "{}", err(&output));
}

#[test]
fn a_refused_file_is_named_in_every_output_of_a_format_check() {
    let dir = listed();
    let pretty = out(&rasp(dir.path(), &["fmt", "--check"]));
    assert!(pretty.contains("a.js"), "{pretty}");
    assert_eq!(pretty.matches(REASON).count(), 2, "{pretty}");
    assert!(pretty.contains("2 files need formatting"), "{pretty}");
    let names = out(&rasp(dir.path(), &["fmt", "-l"]));
    assert!(names.contains("a.js") && names.contains("b.py"), "{names}");
    for format in ["json", "json-lines", "sarif", "github", "gitlab", "junit"] {
        let output = rasp(dir.path(), &["fmt", "--check", "--output-format", format]);
        let said = out(&output);
        assert_eq!(output.status.code(), Some(1), "{format} {said}");
        for name in ["a.js", "b.py"] {
            assert!(said.contains(name), "{format} {said}");
        }
        let expected = if format == "github" { 4 } else { 2 };
        assert_eq!(said.matches(REASON).count(), expected, "{format} {said}");
    }
}

#[test]
fn a_format_run_that_writes_fails_and_names_the_file_even_when_quiet() {
    for (how, says) in [
        (&["fmt"][..], true),
        (&["fmt", "-q"], true),
        (&["fmt", "--log-level", "error"], true),
        (&["fmt", "--log-level", "silent"], false),
    ] {
        let dir = listed();
        let output = rasp(dir.path(), how);
        assert_eq!(output.status.code(), Some(1), "{how:?}");
        assert_eq!(err(&output).contains("a.js, b.py"), says, "{how:?}");
        assert_eq!(read(dir.path(), "a.js"), SCRIPT);
        assert_eq!(read(dir.path(), "b.py"), PYTHON);
    }
}

#[test]
fn text_from_an_editor_is_judged_like_the_file() {
    let dir = listed();
    for (name, text) in [("a.js", SCRIPT), ("b.py", PYTHON)] {
        let checked = piped(
            dir.path(),
            &["fmt", "--check", "--stdin-filepath", name],
            text,
        );
        assert_eq!(checked.status.code(), Some(1), "{}", err(&checked));
        assert!(err(&checked).contains("listed in a checksum file"));
        let written = piped(dir.path(), &["fmt", "--stdin-filepath", name], text);
        assert_eq!(written.status.code(), Some(1), "{}", err(&written));
        assert!(err(&written).contains("listed in a checksum file"));
        assert_eq!(out(&written), text);
    }
    let unused = "import os\n";
    let arguments = ["lint", "--fix", "--stdin-filename", "b.py", "-"];
    let fixed = piped(dir.path(), &arguments, unused);
    assert!(out(&fixed).starts_with(unused), "{}", out(&fixed));
}

#[test]
fn a_refused_finding_of_a_linter_is_not_called_fixable() {
    let script = "export const a = (id) => /^touch/.test(`${id}`);\nif (!!a) { a(); }\n";
    let python = "import os\n";
    let sums = format!("{HEX}  a.js\n{HEX}  b.py\n");
    for arguments in [
        &["lint", "b.py"][..],
        &["lint", "--fix"],
        &["lint", "--fix", "b.py"],
    ] {
        let dir = project(&[("a.js", script), ("b.py", python), ("SHA256SUMS", &sums)]);
        let output = rasp(dir.path(), arguments);
        let said = out(&output);
        assert_eq!(output.status.code(), Some(1), "{arguments:?} {said}");
        assert!(!said.contains("ixable"), "{arguments:?} {said}");
        assert!(said.contains(REASON), "{arguments:?} {said}");
        assert_eq!(read(dir.path(), "a.js"), script);
        assert_eq!(read(dir.path(), "b.py"), python);
    }
    let dir = project(&[("b.py", python), ("SHA256SUMS", &sums)]);
    let arguments = ["lint", "--output-format", "json", "b.py"];
    let found: serde_json::Value =
        serde_json::from_slice(&rasp(dir.path(), &arguments).stdout).unwrap();
    let found = &found["diagnostics"][0];
    let message = found["message"].as_str().unwrap();
    assert!(message.ends_with(&format!("({REASON})")), "{message}");
    assert_eq!(found["fixable"], false);
}

#[test]
fn a_quiet_check_names_what_it_refused() {
    let sums = format!("{HEX}  a.txt\n");
    let dir = project(&[("a.txt", "a  \n"), ("SHA256SUMS", &sums)]);
    let output = rasp(dir.path(), &["check", "--fix", "-q"]);
    assert!(
        err(&output).contains("listed in a checksum file: a.txt"),
        "{}",
        err(&output)
    );
    assert!(!out(&output).contains("fixable"), "{}", out(&output));
}

#[test]
fn a_list_in_any_folder_protects_what_it_names() {
    for (list, entry) in [
        ("checksums/SHA256SUMS", "src/index.js"),
        ("release/SHA256SUMS", "../src/index.js"),
        ("release/SHA256SUMS", "./../src/./index.js"),
        ("tools/deep/down/checksums.txt", "../../../src/index.js"),
        ("tools/deep/down/checksums.txt", "src/index.js"),
        ("dist/SHA256SUMS", "../src/index.js"),
        ("sp ace/SHA256SUMS", "..\\src\\index.js"),
        ("sp ace/release.sha256", "../src/index.js"),
    ] {
        let sums = format!("{} *{entry}\r\n", digest(SCRIPT));
        for arguments in [
            &["fmt"][..],
            &["fmt", "src/index.js"],
            &["fmt", "src"],
            &["lint", "--fix", "src/index.js"],
        ] {
            let dir = project(&[
                (list, &sums),
                ("src/index.js", SCRIPT),
                ("src/free.js", SCRIPT),
                (".gitignore", "release\n"),
            ]);
            let output = rasp(dir.path(), arguments);
            assert_eq!(
                read(dir.path(), "src/index.js"),
                SCRIPT,
                "{list} {entry} {arguments:?} {}",
                err(&output)
            );
            if arguments == ["fmt"] {
                assert_ne!(read(dir.path(), "src/free.js"), SCRIPT, "{list}");
            }
        }
    }
}

#[test]
fn a_list_means_the_file_next_to_it_first() {
    let sums = format!("{HEX}  index.js\n");
    let dir = project(&[
        ("vendored/lib/SHA256SUMS", &sums),
        ("vendored/lib/index.js", SCRIPT),
        ("index.js", SCRIPT),
        ("vendored/index.js", SCRIPT),
    ]);
    drop(rasp(dir.path(), &["fmt"]));
    assert_eq!(read(dir.path(), "vendored/lib/index.js"), SCRIPT);
    assert_ne!(read(dir.path(), "index.js"), SCRIPT);
    assert_ne!(read(dir.path(), "vendored/index.js"), SCRIPT);
}

#[test]
fn source_code_in_a_folder_of_recorded_output_is_fixed() {
    let java = "package org.elasticsearch.snapshots;\nclass A {}  \n";
    let spelled = format!("spawn ssh {}\n", ["recie", "ve"].concat());
    let sources = [
        ("src/__snapshots__/helpers.ts", "let a   = 1  \n"),
        ("src/cassettes/player.ts", "let a   = 1  \n"),
        ("tests/expected/helpers.py", "a   =  1  \n"),
        ("tests/golden/style.css", "a{b: c}  \n"),
        (
            "server/src/test/java/org/elasticsearch/snapshots/A.java",
            java,
        ),
        ("scripts/update-checksums", "#!/bin/sh\necho a  \n"),
        ("src/notice.html", "<p>a</p>  \n"),
        ("src/.env.ts", "let a   = 1  \n"),
        ("cmd/go", "#!/bin/sh\na  \n"),
        (
            "README.md",
            &format!("# a  b\n\n* SHA-256: {HEX}\n*  b\n\n\n\n"),
        ),
        (
            "tests/test_md5.py",
            &format!("# Expected MD5: {}\na = 1  \n", HEX.split_at(32).0),
        ),
    ];
    let mut files = sources.to_vec();
    files.push(("scripts/login.expect", &spelled));
    files.push((
        "cmd/go.sum",
        "a v1.0.0 h1:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=\n",
    ));
    let dir = project(&files);
    for arguments in [&["check", "--fix"][..], &["fmt"], &["spell", "--fix"]] {
        let output = rasp(dir.path(), arguments);
        assert!(!err(&output).contains("not changed"), "{}", err(&output));
    }
    for (name, before) in sources {
        assert_ne!(read(dir.path(), name), before, "{name}");
    }
}

#[test]
fn recorded_output_stays_as_it_was_recorded() {
    let files = [
        ("src/__snapshots__/a.json", "{\"a\":   1}"),
        ("tests/cassettes/a.yaml", "a:   1"),
        ("tests/expected/a.html", "<p>a</p>  "),
        ("tests/snapshots/a.txt", "a  "),
        ("tests/golden/generated.json", "{\"_\": \"\"  }"),
        (
            "tests/golden/generated.yaml",
            "# This file is generated. Do not edit.\na:   1",
        ),
        ("out/page.approved.html", "<p>a</p>  "),
    ];
    let dir = project(&files);
    for arguments in [&["check", "--fix"][..], &["fmt"], &["spell", "--fix"]] {
        drop(rasp(dir.path(), arguments));
        for (name, before) in files {
            assert_eq!(read(dir.path(), name), before, "{arguments:?} {name}");
        }
    }
}

#[test]
fn a_run_that_leaves_files_alone_tells_what_to_write_to_pass() {
    let sql = "select   1 ;\n";
    let sums = format!("{HEX}  a.js\n");
    let dir = project(&[
        ("a.js", SCRIPT),
        ("SHA256SUMS", &sums),
        ("migrations/001_a.sql", sql),
    ]);
    let config = dir.path().join("rasp.toml");
    let exclude = "to leave these files out, list them in `exclude` under [files] in rasp.toml";
    let include = "write `include = [\"migrations\"]` under [fix]";
    for how in [&["fmt"][..], &["fmt", "--check"]] {
        let output = rasp(dir.path(), how);
        assert_eq!(output.status.code(), Some(1), "{how:?}");
        let said = err(&output);
        assert_eq!(said.matches(exclude).count(), 1, "{how:?} {said}");
        assert_eq!(said.matches(include).count(), 1, "{how:?} {said}");
    }
    std::fs::write(&config, "[files]\nexclude = [\"migrations\"]\n").unwrap();
    let said = err(&rasp(dir.path(), &["fmt"]));
    assert!(said.contains(exclude) && !said.contains("[fix]"), "{said}");
    std::fs::write(&config, "[files]\nexclude = [\"a.js\", \"migrations\"]\n").unwrap();
    let output = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert!(!err(&output).contains("exclude"), "{}", err(&output));
    std::fs::write(
        &config,
        "[files]\nexclude = [\"a.js\"]\n\n[fix]\ninclude = [\"migrations\"]\n",
    )
    .unwrap();
    let output = rasp(dir.path(), &["fmt"]);
    assert_eq!(output.status.code(), Some(0), "{}", err(&output));
    assert_ne!(read(dir.path(), "migrations/001_a.sql"), sql);
}
