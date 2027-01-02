#![cfg(all(feature = "markup", feature = "js", feature = "sql"))]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const TEMPLATE: &str = "holds template code that a new layout could break";
const UNPARSED: &str = "holds code that does not parse";
const LWC: &str = "is set to prettier's `lwc` parser, which rasp does not support";
const ERB: &str = "is completed by ERB";
const LATIN: &str = "could not be read as UTF-8 text";

const LEFT: [(&str, &[u8], &str); 5] = [
    (
        "page.html",
        b"<p   >x</p>\n<% if a %>\n<b>\n<% end %>\n",
        TEMPLATE,
    ),
    ("lwc/card.html", b"<p   >x</p>\n", LWC),
    (
        "database.yml",
        b"a:\n<% if x %>\n  b:   1\n<% end %>\n",
        ERB,
    ),
    ("latin.ts", b"const a   = '\xe9';\n", LATIN),
    ("crlf.html", b"<p   >x</p>\r\n<% if a %>\r\n<b>", TEMPLATE),
];

fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    write(
        dir.path(),
        ".prettierrc",
        b"{\n  \"overrides\": [{ \"files\": \"lwc/**\", \"options\": { \"parser\": \"lwc\" } }]\n}\n",
    );
    for (name, bytes) in files {
        write(dir.path(), name, bytes);
    }
    dir
}

fn write(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env("RASP_RUBOCOP", "rubocop")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_STRICT");
    command
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .replace('\r', "")
}

fn skipped(root: &Path) -> Vec<(String, String)> {
    let output = command(root, &["--check", "--output-format", "json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", text(&output));
    let whole: Value = serde_json::from_slice(&output.stdout).unwrap();
    whole["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            assert!(file["byDesign"].is_null(), "{file}");
            (
                file["path"].as_str().unwrap().to_owned(),
                file["reason"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn piped(root: &Path, args: &[&str], name: &str, input: &[u8]) -> Output {
    let mut child = command(root, args)
        .args(["--stdin-filepath", name])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn every_file_left_as_written_is_counted_with_its_reason_and_fails_a_strict_run() {
    for (name, bytes, reason) in LEFT {
        let dir = project(&[(name, bytes)]);
        let root = dir.path();
        for run in ["first", "second"] {
            let lenient = command(root, &[]).output().unwrap();
            let said = text(&lenient);
            assert_eq!(lenient.status.code(), Some(0), "{name} {run} {said}");
            assert!(
                said.contains(&format!(
                    "warning: {name} {reason}, so it was left unformatted"
                )),
                "{name} {run} {said}"
            );
            let named = format!("{name} {reason}");
            assert_eq!(said.matches(&named).count(), 1, "{name} {run} {said}");
            let counted = reason.trim_start_matches("is ");
            assert!(
                said.contains(&format!(", 1 file skipped (1 {counted})")),
                "{name} {run} {said}"
            );
            assert!(!said.contains('\u{2713}'), "{name} {run} {said}");
        }
        for args in [&["--strict"][..], &["--strict", "--check"]] {
            let strict = command(root, args).output().unwrap();
            let said = text(&strict);
            assert_eq!(strict.status.code(), Some(2), "{name} {args:?} {said}");
            assert!(said.contains(name), "{name} {args:?} {said}");
        }
        assert_eq!(std::fs::read(root.join(name)).unwrap(), bytes, "{name}");
        if reason == LWC {
            let check = command(root, &["--check"]).output().unwrap();
            let said = text(&check);
            assert_eq!(check.status.code(), Some(2), "{said}");
            let failure = format!("failed {name}  the file {reason}, so it was not checked");
            assert!(said.contains(&failure), "{said}");
        } else if reason != ERB {
            assert_eq!(skipped(root), [(name.to_owned(), reason.to_owned())]);
        }
    }
}

#[test]
fn a_svelte_file_with_code_that_stays_as_written_is_formatted_and_counted() {
    let source = b"<p   >{a +}</p>\n<b   >x</b>\n";
    let dir = project(&[("Page.svelte", source), ("Fine.svelte", b"<p>x</p>\n")]);
    let root = dir.path();
    let note = format!("warning: Page.svelte {UNPARSED}, so that code stays as written");
    let check = command(root, &["--check"]).output().unwrap();
    let said = text(&check);
    assert_eq!(check.status.code(), Some(2), "{said}");
    assert!(said.contains(&note), "{said}");
    for (args, code) in [
        (&["--strict"][..], 2),
        (&[], 2),
        (&["--check"], 2),
        (&["--check", "--strict"], 2),
    ] {
        let output = command(root, args).output().unwrap();
        let said = text(&output);
        assert_eq!(output.status.code(), Some(code), "{args:?} {said}");
        assert_eq!(said.matches(&note).count(), 1, "{args:?} {said}");
        assert!(said.contains(", 1 file skipped"), "{args:?} {said}");
        assert!(said.contains("Scanned 3 files"), "{args:?} {said}");
        let page = std::fs::read_to_string(root.join("Page.svelte")).unwrap();
        assert_eq!(page, "<p>{a +}</p>\n<b>x</b>\n", "{args:?}");
    }
    let quiet = command(root, &["--strict", "--log-level", "error"])
        .output()
        .unwrap();
    let said = text(&quiet);
    assert_eq!(quiet.status.code(), Some(2), "{said}");
    assert!(
        said.contains(&format!("1 file was not checked: 1 {UNPARSED}")),
        "{said}"
    );
    assert_eq!(
        skipped(root),
        [("Page.svelte".to_owned(), UNPARSED.to_owned())]
    );
}

#[test]
fn standard_input_left_as_written_fails_a_strict_run() {
    let dir = project(&[]);
    let more: [(&str, &[u8], &str); 3] = [
        ("Page.svelte", b"<p>{a +}</p>\n", UNPARSED),
        ("zero.yml", b"a: 1\0", "contains a NUL byte"),
        (
            "euc.rb",
            b"# encoding: euc-jp\nputs  '\xc3\xa9'\n",
            "names another encoding than UTF-8",
        ),
    ];
    for (name, bytes, reason) in LEFT.into_iter().chain(more) {
        let lenient = piped(dir.path(), &[], name, bytes);
        let said = text(&lenient);
        let code = if reason == UNPARSED { 2 } else { 0 };
        assert_eq!(lenient.status.code(), Some(code), "{name} {said}");
        assert_eq!(lenient.stdout, bytes, "{name}");
        assert!(said.contains(reason), "{name} {said}");
        let strict = piped(dir.path(), &["--strict"], name, bytes);
        let said = text(&strict);
        assert_eq!(strict.status.code(), Some(2), "{name} {said}");
        assert_eq!(strict.stdout, bytes, "{name}");
        assert!(
            said.contains("strict mode: 1 file was not checked"),
            "{name} {said}"
        );
        if [LWC, LATIN].contains(&reason) {
            let check = piped(dir.path(), &["--check"], name, bytes);
            let said = text(&check);
            assert_eq!(check.status.code(), Some(2), "{name} {said}");
            let failure = format!("error: {name}: the file {reason}, so it was not checked");
            assert!(said.contains(&failure), "{name} {said}");
        }
    }
}

#[test]
fn standard_input_that_is_no_text_and_left_out_on_purpose_passes_a_strict_run() {
    let dir = project(&[
        (".prettierignore", b"zero.yml\n"),
        (".sqruffignore", b"zero.sql\n"),
    ]);
    let zero: &[u8] = b"a: 1\0";
    let latin: &[u8] = b"a: \xe9";
    for (name, bytes) in [
        ("zero.yml", zero),
        ("zero.yml", latin),
        ("zero.sql", zero),
        ("zero.sql", latin),
        ("package-lock.json", latin),
    ] {
        let output = piped(dir.path(), &["--strict"], name, bytes);
        assert_eq!(output.status.code(), Some(0), "{name} {}", text(&output));
        assert_eq!(output.stdout, bytes, "{name}");
    }
}

#[test]
fn standard_input_named_by_a_full_path_or_through_a_link_follows_the_ignore_files() {
    let dir = project(&[
        (".prettierignore", b"/left/\n"),
        (".sqruffignore", b"/left/\n"),
        ("left/kept.txt", b""),
    ]);
    let root = dir.path();
    let folders = vec![root.join("left"), root.join("left/../left")];
    #[cfg(unix)]
    let folders = {
        let link = root.join("link");
        std::os::unix::fs::symlink(root, &link).unwrap();
        let linked = [link.join("left"), Path::new("link/left").to_path_buf()];
        [folders, linked.into()].concat()
    };
    let zero: &[u8] = b"a: 1\0";
    let loose: &[u8] = b"a:   1\n";
    for folder in folders {
        for (name, bytes) in [("a.yml", zero), ("a.yml", loose), ("a.sql", zero)] {
            let name = folder.join(name);
            let name = name.to_str().unwrap();
            let output = piped(root, &["--strict"], name, bytes);
            assert_eq!(output.status.code(), Some(0), "{name} {}", text(&output));
            assert_eq!(output.stdout, bytes, "{name}");
        }
    }
    let gone = root.join("left/gone/a.yml");
    let output = piped(root, &["--strict"], gone.to_str().unwrap(), loose);
    assert_eq!(output.stdout, loose, "{}", text(&output));
    let fresh = piped(root, &[], "not/there/yet.yml", loose);
    assert_eq!(fresh.status.code(), Some(0), "{}", text(&fresh));
    assert_eq!(fresh.stdout, b"a: 1\n");
}

#[test]
fn settings_named_by_a_full_path_or_through_a_link_reach_standard_input_and_files() {
    let source: &[u8] = b"const a = 'x'\n";
    let single: &[u8] = b"const a = 'x';\n";
    let settings: &[u8] =
        br#"{ "overrides": [{ "files": "src/**", "options": { "singleQuote": true } }] }"#;
    let dir = project(&[
        ("src/a.js", source),
        ("shared.json", settings),
        ("skip", b"/src/\n"),
    ]);
    let root = dir.path();
    let folders = vec![root.to_path_buf()];
    #[cfg(unix)]
    let folders = {
        let link = root.join("link");
        std::os::unix::fs::symlink(root, &link).unwrap();
        [folders, vec![link]].concat()
    };
    for folder in folders {
        let settings = folder.join("shared.json");
        let skip = folder.join("skip");
        let ignored = ["--ignore-path", skip.to_str().unwrap()];
        let configured = ["--config", settings.to_str().unwrap()];
        let output = piped(root, &configured, "src/a.js", source);
        assert_eq!(output.stdout, single, "{}", text(&output));
        let output = piped(root, &ignored, "src/a.js", source);
        assert_eq!(output.stdout, source, "{}", text(&output));
        write(root, "src/a.js", source);
        for (args, wanted) in [(ignored, source), (configured, single)] {
            let output = command(root, &args).arg("src").output().unwrap();
            let written = std::fs::read(root.join("src/a.js")).unwrap();
            assert_eq!(written, wanted, "{args:?} {}", text(&output));
        }
    }
}

#[cfg(unix)]
#[test]
fn standard_input_ignored_by_the_name_of_a_link_is_left_as_written() {
    let dir = project(&[
        (".prettierignore", b"/link/\n"),
        ("real/a.yml", b""),
        ("chart/Chart.yaml", b"name: c\n"),
    ]);
    let root = dir.path();
    for link in ["link", "chart/templates"] {
        std::os::unix::fs::symlink(root.join("real"), root.join(link)).unwrap();
        let loose = b"{{- if .Values.x }}\na:   1\n{{- end }}\n";
        let output = piped(root, &["--strict"], &format!("{link}/a.yml"), loose);
        assert_eq!(output.status.code(), Some(0), "{link} {}", text(&output));
        assert_eq!(output.stdout, loose, "{link}");
    }
    let away = tempfile::tempdir().unwrap();
    let whole = away.path().join("project");
    std::os::unix::fs::symlink(root, &whole).unwrap();
    write(root, "skip", b"/link/\n");
    write(root, ".prettierignore", b"");
    write(root, ".sqruffignore", b"/link/\n");
    let skip = whole.join("skip");
    let ignore = ["--strict", "--ignore-path", skip.to_str().unwrap()];
    for folder in [root.join("link"), whole.join("link"), "link".into()] {
        for (args, name, loose) in [
            (&ignore[..], "a.yml", &b"a:   1\n"[..]),
            (&["--strict"], "a.sql", b"select   a from b\n"),
        ] {
            let name = folder.join(name);
            let output = piped(root, args, name.to_str().unwrap(), loose);
            let said = text(&output);
            assert_eq!(output.status.code(), Some(0), "{} {said}", name.display());
            assert_eq!(output.stdout, loose, "{} {said}", name.display());
        }
    }
}
