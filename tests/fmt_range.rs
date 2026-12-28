use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MESSY: &str = "let a  =  1\nlet b  =  2\nlet c  =  3\n";

fn rasp(dir: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn messy_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("a.js"), MESSY).unwrap();
    dir
}

fn formatted(args: &[&str]) -> String {
    let dir = messy_repo();
    let mut all = vec!["fmt"];
    all.extend_from_slice(args);
    all.push("a.js");
    let output = rasp(dir.path(), &all, None);
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    std::fs::read_to_string(dir.path().join("a.js")).unwrap()
}

#[test]
fn ranges_format_only_the_selected_lines_or_bytes() {
    assert_eq!(
        formatted(&["--range", "3-3"]),
        "let a  =  1\nlet b  =  2\nlet c = 3;\n"
    );
    assert_eq!(
        formatted(&["--range", "2:1-2:5"]),
        "let a  =  1\nlet b = 2;\nlet c  =  3\n"
    );
    assert_eq!(
        formatted(&["--range-start", "12", "--range-end", "22"]),
        "let a  =  1\nlet b = 2;\nlet c  =  3\n"
    );
    assert_eq!(formatted(&["--range", "9-9"]), MESSY);
}

#[test]
fn a_range_applies_to_stdin() {
    let dir = messy_repo();
    let output = rasp(
        dir.path(),
        &["fmt", "--stdin-filename", "x.js", "--range", "2-2"],
        Some(MESSY),
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "let a  =  1\nlet b = 2;\nlet c  =  3\n"
    );
}

#[test]
fn malformed_ranges_fail_with_exit_two_and_leave_the_file() {
    for (args, message) in [
        (&["--range", "3:3"][..], "--range takes START-END lines"),
        (&["--range", "3"][..], "--range takes START-END lines"),
        (
            &["--range", "3-1"][..],
            "--range end line comes before its start line",
        ),
        (&["--range", "0-2"][..], "invalid line in --range `0-2`"),
        (
            &["--range-start", "x"][..],
            "--range-start takes a byte offset, not `x`",
        ),
    ] {
        let dir = messy_repo();
        let mut all = vec!["fmt"];
        all.extend_from_slice(args);
        all.push("a.js");
        let output = rasp(dir.path(), &all, None);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{args:?}: {output:?}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.js")).unwrap(),
            MESSY,
            "{args:?}"
        );
    }
}

#[test]
fn a_range_never_changes_what_the_file_means() {
    for (name, source, range, expected) in [
        (
            "a.js",
            "let a = 1\n;[1].map(f)\nlet y  =  1\nlet z = 0;\nlet x  =  1\n",
            "2-2",
            "let a = 1;\n[1].map(f);\nlet y = 1;\nlet z = 0;\nlet x  =  1\n",
        ),
        (
            "a.cpp",
            "#include <b>\n#include <a>\n\nint  a;\n",
            "1-1",
            "#include <a>\n#include <b>\n\nint  a;\n",
        ),
        (
            "a.go",
            "package a\n\nimport (\n\t\"fmt\"\n\t\"errors\"\n)\n\nvar  a = 1\n",
            "4-4",
            "package a\n\nimport (\n\t\"errors\"\n\t\"fmt\"\n)\n\nvar  a = 1\n",
        ),
        (
            "a.swift",
            "import B\nimport A\n\nlet  a = 1\n",
            "2-2",
            "import A\nimport B\n\nlet  a = 1\n",
        ),
        (
            "a.astro",
            "---\nconst a  =  1;\nconst b  =  2;\nconst c  =  3;\n---\n\n<p>{a + b + c}</p>\n",
            "2-2",
            "---\nconst a = 1;\nconst b  =  2;\nconst c  =  3;\n---\n\n<p>{a + b + c}</p>\n",
        ),
        (
            "b.md",
            "---\na:   1\nb:   2\n---\n\n* c\n",
            "2-2",
            "---\na: 1\nb: 2\n---\n\n* c\n",
        ),
        (
            "b.js",
            "if (a) {\n    b('c')\n}\n\nif (d) {\n    e('f')\n}\n\nif (g) {\n    h('i')\n}\n",
            "6-6",
            "if (a) {\n    b('c')\n}\n\nif (d) {\n  e(\"f\");\n}\n\nif (g) {\n    h('i')\n}\n",
        ),
        (
            "a.md",
            "* a\n* b\n\ntext  *x*\n",
            "1-1",
            "- a\n- b\n\ntext  *x*\n",
        ),
        (
            "a.yaml",
            "a:\n    b: 1\n    c: 2\nx: 1\nd:   3\n",
            "2-2",
            "a:\n  b: 1\n  c: 2\nx: 1\nd:   3\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, source).unwrap();
        let output = rasp(dir.path(), &["fmt", "--range", range, name], None);
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected, "{name}");
    }
}

const NESTED: &str =
    "[\n    {\n        \"a\": 1,\n        \"b\": {\n            \"c\": 2\n        }\n    }\n]\n";
const CALLS: &str = "function f() {\n    return run(source, () => {\n        if (a) {\n            b()\n        }\n        last();\n    });\n}\n";

fn code(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != ';')
        .collect()
}

#[test]
fn no_choice_of_lines_loses_code() {
    let dir = messy_repo();
    for (name, text) in [("b.json", NESTED), ("b.js", CALLS)] {
        let lines = text.lines().count();
        for first in 1..=lines {
            for last in first..=lines {
                let range = format!("{first}-{last}");
                let args = ["fmt", "--stdin-filepath", name, "--range", &range];
                let output = rasp(dir.path(), &args, Some(text));
                let updated = String::from_utf8(output.stdout).unwrap();
                assert_eq!(code(&updated), code(text), "{name} {range}:\n{updated}");
                for (at, (old, new)) in text.lines().zip(updated.lines()).enumerate() {
                    let is_chosen = (first..=last).contains(&(at + 1));
                    assert!(is_chosen || old == new, "{name} {range}:\n{updated}");
                }
            }
        }
    }
}

#[test]
fn one_line_of_a_file_that_changes_everywhere_is_formatted_alone() {
    let dir = messy_repo();
    for (name, line, expected) in [
        ("a.css", ".c{color:red}\n", ".c {\n  color: red;\n}\n"),
        (
            "a.js",
            "function f(){return 0}\n",
            "function f() {\n  return 0;\n}\n",
        ),
    ] {
        let text = line.repeat(40);
        let output = rasp(
            dir.path(),
            &["fmt", "--range", "20-20", "--stdin-filepath", name],
            Some(&text),
        );
        let wanted = line.repeat(19) + expected + &line.repeat(20);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), wanted, "{name}");
    }
}

#[test]
fn one_case_of_a_long_switch_is_formatted_alone() {
    let dir = messy_repo();
    let line = "    case 'x0': return 'y'\n";
    let wrap = |cases: String| format!("function f(a) {{\n  switch (a) {{\n{cases}  }}\n}}\n");
    let output = rasp(
        dir.path(),
        &["fmt", "--range", "10-10", "--stdin-filepath", "a.js"],
        Some(&wrap(line.repeat(60))),
    );
    let expected = "    case \"x0\":\n      return \"y\";\n";
    let wanted = wrap(line.repeat(7) + expected + &line.repeat(52));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), wanted);
}

#[test]
fn text_from_stdin_that_rasp_cannot_format_comes_back_unchanged() {
    let dir = messy_repo();
    let notebook = "{\"cells\":[],\"metadata\":{\"language_info\":{\"name\":\"R\"}},\"nbformat\":4,\"nbformat_minor\":5}\n";
    for (name, text) in [("r.ipynb", notebook), ("a.md", "*  a\0b\n")] {
        let output = rasp(dir.path(), &["fmt", "--stdin-filepath", name], Some(text));
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), text, "{name}");
    }
}

#[test]
fn text_from_stdin_that_rasp_cannot_check_is_not_reported_clean() {
    let dir = messy_repo();
    std::fs::write(dir.path().join(".prettierignore"), "gen/\n").unwrap();
    let latin = &b"let a  = '\xe9'\n"[..];
    let unread = "could not be read as UTF-8 text";
    for (name, text, reason, code) in [
        ("a.js", &b"let a  = '\0'\n"[..], "contains a NUL byte", 2),
        ("b.js", latin, unread, 2),
        ("gen/a.js", latin, unread, 0),
    ] {
        for flag in ["--check", "--diff", "-l"] {
            let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args([
                    "fmt",
                    flag,
                    "--log-level",
                    "error",
                    "--stdin-filepath",
                    name,
                ])
                .current_dir(dir.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(text).unwrap();
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(code), "{flag}: {output:?}");
            let said = String::from_utf8_lossy(&output.stderr).into_owned();
            let wanted = format!("error: {name}: the file {reason}");
            assert_eq!(said.contains(&wanted), code == 2, "{said}");
        }
    }
}

#[test]
fn a_range_does_not_mix_line_endings_when_the_config_asks_for_windows_ones() {
    let dir = messy_repo();
    let config = "root = true\n[*]\nend_of_line = crlf\n";
    std::fs::write(dir.path().join(".editorconfig"), config).unwrap();
    let args = ["fmt", "--stdin-filepath", "a.js", "--range", "2-2"];
    let output = rasp(dir.path(), &args, Some(MESSY));
    let updated = String::from_utf8(output.stdout).unwrap();
    assert_eq!(updated, "let a  =  1\nlet b = 2;\nlet c  =  3\n");
}

#[test]
fn a_range_of_python_takes_whole_lines() {
    let dir = messy_repo();
    let line = |at: usize, spaces: &str| format!("x{at}{spaces}= {at}\n");
    let text: String = (1..=3).map(|at| line(at, "  ")).collect();
    let marked = format!("\u{feff}{text}");
    for text in [text.as_str(), text.trim_end(), &marked] {
        for (first, last) in [(1, 1), (2, 2), (2, 3), (3, 3), (1, 3), (3, 9)] {
            let range = format!("{first}-{last}");
            let args = ["fmt", "--stdin-filepath", "a.py", "--range", &range];
            let output = rasp(dir.path(), &args, Some(text));
            assert_eq!(output.status.code(), Some(0), "{range}: {output:?}");
            let updated = String::from_utf8(output.stdout).unwrap();
            let is_in = |at: usize| (first..=last).contains(&at);
            let spaces = |at| if is_in(at) { " " } else { "  " };
            let wanted: String = (1..=3).map(|at| line(at, spaces(at))).collect();
            let (mark, body) = updated.split_at(updated.find('x').unwrap());
            assert_eq!(body.trim_end(), wanted.trim_end(), "{range}");
            assert_eq!(mark.is_empty(), text.starts_with('x'), "{range}");
        }
    }
}

#[test]
fn only_python_blocks_need_the_config_of_ruff() {
    let dir = messy_repo();
    std::fs::write(dir.path().join("ruff.toml"), "line-length = \"x\"\n").unwrap();
    for (language, code) in [
        ("copy", 0),
        ("happy", 0),
        ("js title=py", 0),
        ("python", 2),
        ("Python title=a", 2),
        ("{py}", 2),
        (" pycon", 2),
    ] {
        let text = format!("```{language}\nx\n```\n");
        let args = ["fmt", "--check", "--stdin-filepath", "a.md"];
        let output = rasp(dir.path(), &args, Some(&text));
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            said.contains("Python code was left"),
            code == 2,
            "{language}: {said}"
        );
        assert_eq!(output.status.code() == Some(2), code == 2, "{language}");
    }
}

#[test]
fn a_range_keeps_windows_line_endings() {
    let dir = messy_repo();
    for (name, text, range, expected) in [
        (
            "a.js",
            "let a  =  1\r\nfunction f(){return 0}\r\nlet c  =  3\r\n",
            "2-2",
            "let a  =  1\r\nfunction f() {\r\n  return 0;\r\n}\r\nlet c  =  3\r\n",
        ),
        (
            "a.css",
            ".a{font-size:0}\r\n.b{font-size:0}",
            "2-2",
            ".a{font-size:0}\r\n.b {\r\n  font-size: 0;\r\n}\r\n",
        ),
        ("a.yaml", "a: 1\r\nb:   2\r\n", "1-1", "a: 1\r\nb:   2\r\n"),
        ("b.js", "x  = 1\r\n", "1-1", "x = 1;\r\n"),
        (
            "c.js",
            "x = 1;\r\ny = 2;\r\n",
            "1-2",
            "x = 1;\r\ny = 2;\r\n",
        ),
        (
            "a.md",
            "* a\r\n\r\n  x\r\n* b\r\n\r\npara\r\n",
            "1-1",
            "- a\r\n\r\n  x\r\n\r\n- b\r\n\r\npara\r\n",
        ),
    ] {
        let args = ["fmt", "--stdin-filepath", name, "--range", range];
        let output = rasp(dir.path(), &args, Some(text));
        assert_eq!(output.status.code(), Some(0), "{name}: {output:?}");
        let updated = String::from_utf8(output.stdout).unwrap();
        assert_eq!(updated, expected, "{name}");
    }
}

#[test]
fn python_in_new_markdown_is_formatted_whatever_way_its_path_is_given() {
    let dir = messy_repo();
    let text = "# T\n\n```python\nf( 'a' )\n```\n";
    let whole = dir.path().join("whole.md");
    for path in ["new.md", "./new.md", "not/yet.md", whole.to_str().unwrap()] {
        let output = rasp(dir.path(), &["fmt", "--stdin-filepath", path], Some(text));
        assert!(output.status.success(), "{path}: {output:?}");
        let formatted = String::from_utf8(output.stdout).unwrap();
        assert_eq!(formatted, "# T\n\n```python\nf(\"a\")\n```\n", "{path}");
    }
}

#[cfg(unix)]
#[test]
fn python_in_new_markdown_is_formatted_through_a_linked_folder() {
    let dir = messy_repo();
    let place = tempfile::tempdir().unwrap();
    let link = place.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let text = "# T\n\n```python\nf( 'a' )\n```\n";
    for name in ["new.md", "not/yet.md"] {
        let path = link.join(name);
        let args = ["fmt", "--stdin-filepath", path.to_str().unwrap()];
        let output = rasp(dir.path(), &args, Some(text));
        assert!(output.status.success(), "{name}: {output:?}");
        let formatted = String::from_utf8(output.stdout).unwrap();
        assert_eq!(formatted, "# T\n\n```python\nf(\"a\")\n```\n", "{name}");
    }
}

#[test]
fn a_range_in_a_file_with_windows_line_endings_leaves_the_other_lines_alone() {
    let dir = messy_repo();
    let many = "para\n\n".repeat(40);
    let text = format!("x\n\n{many}1) x\n2) y\n\n{many}* far\n\n\n");
    for text in [text.clone(), text.replace('\n', "\r\n")] {
        for range in ["83-83", "84-84", "83-84"] {
            let args = ["fmt", "--stdin-filepath", "a.md", "--range", range];
            let output = rasp(dir.path(), &args, Some(&text));
            let updated = String::from_utf8(output.stdout).unwrap();
            let lines = |text: &str| -> Vec<String> {
                text.split_inclusive('\n').map(str::to_owned).collect()
            };
            let (old, new) = (lines(&text), lines(&updated));
            assert_eq!(old.len(), new.len(), "{range}");
            let changed = old.iter().zip(&new).enumerate();
            let changed: Vec<usize> = changed
                .filter(|(_, (old, new))| old != new)
                .map(|(at, _)| at + 1)
                .collect();
            assert!(changed.contains(&83) && changed.contains(&84), "{range}");
            assert!(
                changed.iter().all(|at| (82..=85).contains(at)),
                "{range}: {changed:?}"
            );
        }
    }
}

#[test]
fn one_line_of_yaml_with_windows_line_endings_leaves_the_other_lines_alone() {
    let dir = messy_repo();
    let clean = "- a: 1\r\n".repeat(80);
    let text = format!("{clean}- z:   1\r\n");
    let output = rasp(
        dir.path(),
        &["fmt", "--stdin-filepath", "a.yaml", "--range", "81-81"],
        Some(&text),
    );
    let updated = String::from_utf8(output.stdout).unwrap();
    assert_eq!(updated, format!("{clean}- z: 1\r\n"));
}
