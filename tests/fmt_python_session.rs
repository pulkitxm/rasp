#![cfg(feature = "python")]

use std::path::Path;
use std::process::{Command, Output};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, body) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    dir
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    let text = |bytes: &[u8]| -> String {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|line| !line.contains("debug build") && !line.starts_with("Scanned"))
            .flat_map(|line| [line, "\n"])
            .collect()
    };
    format!(
        "{:?}\n{}{}",
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr)
    )
}

fn deep() -> String {
    format!("x = {}{}\n", "[".repeat(1100), "]".repeat(1100))
}

const TREE: &[(&str, &str)] = &[
    ("bom.py", "\u{feff}x  = 1\n"),
    ("crlf.py", "x  = 1\r\ny = 2\r\n"),
    ("empty.py", ""),
    ("no newline.py", "x = 1"),
    ("clean.py", "x = 1\n"),
    ("folder with space/stub.pyi", "def f( ) -> None: ...\n"),
    ("emoji.py", "x = '\u{1f600}'\n"),
    ("broken.py", "def f(:\n"),
    ("nested/ruff.toml", "line-length = 20\n"),
    ("nested/long.py", "value = call(first, second)\n"),
    ("page.md", "```python\nx  = 1\n```\n"),
    ("notes.md/inside.py", "x  = 1\n"),
    ("other.ts", "export const a = {b:1}\n"),
];

#[test]
fn a_second_check_says_what_the_first_said() {
    let dir = project(TREE);
    let uncached = said(&rasp(dir.path(), &["fmt", "--check", "--no-cache"]));
    assert!(uncached.starts_with("Some(2)"), "{uncached}");
    for name in [
        "bom.py",
        "crlf.py",
        "no newline.py",
        "stub.pyi",
        "emoji.py",
        "long.py",
    ] {
        assert!(uncached.contains(name), "{name}: {uncached}");
    }
    for _ in 0..3 {
        assert_eq!(said(&rasp(dir.path(), &["fmt", "--check"])), uncached);
    }
}

#[test]
fn a_second_fmt_leaves_what_ruff_alone_would_move_again() {
    let dir = project(&[
        (
            "moves.py",
            "[\n    a\n    for a in\n    # foo0\n    (\n        # foo1\n        (b)\n        # foo2\n    )\n    # foo3\n]\n",
        ),
        ("pause.py", "x  = 1\n"),
    ]);
    let read = || std::fs::read_to_string(dir.path().join("moves.py")).unwrap();
    assert!(rasp(dir.path(), &["fmt"]).status.success());
    let first = read();
    let fresh = rasp(dir.path(), &["fmt", "--check", "--no-cache"]);
    assert_eq!(fresh.status.code(), Some(0), "{fresh:?}");
    for pause in [0, 0, 2300, 0] {
        std::thread::sleep(std::time::Duration::from_millis(pause));
        assert!(rasp(dir.path(), &["fmt"]).status.success());
        assert_eq!(read(), first);
    }
    std::fs::write(dir.path().join("pause.py"), "y  = 1\n").unwrap();
    assert!(rasp(dir.path(), &["fmt"]).status.success());
    let pause = std::fs::read_to_string(dir.path().join("pause.py")).unwrap();
    assert_eq!((pause.as_str(), read()), ("y = 1\n", first));
}

#[test]
fn a_script_marker_made_valid_by_fmt_brings_its_own_settings() {
    let dir = project(&[
        ("ruff.toml", "preview = true\n"),
        (
            "tool.py",
            "#/// script\n# [tool.ruff]\n# line-length = 20\n# ///\nvalue = [first, second, third]\n",
        ),
    ]);
    assert!(rasp(dir.path(), &["fmt"]).status.success());
    let known = rasp(dir.path(), &["fmt", "--check"]);
    let fresh = rasp(dir.path(), &["fmt", "--check", "--no-cache"]);
    assert_eq!(fresh.status.code(), Some(1), "{fresh:?}");
    assert_eq!(known.status.code(), Some(1), "{known:?}");
}

#[test]
fn a_second_fmt_changes_nothing() {
    let dir = project(TREE);
    let first = rasp(dir.path(), &["fmt"]);
    assert_eq!(first.status.code(), Some(2), "{first:?}");
    let read = || -> Vec<Vec<u8>> {
        TREE.iter()
            .map(|(name, _)| std::fs::read(dir.path().join(name)).unwrap())
            .collect()
    };
    let once = read();
    assert_eq!(once[1], b"x = 1\r\ny = 2\r\n");
    assert_eq!(once[7], b"def f(:\n");
    assert_eq!(once[9], b"value = call(\n    first, second\n)\n");
    assert_eq!(once[11], b"x = 1\n");
    let second = said(&rasp(dir.path(), &["fmt"]));
    assert_eq!(read(), once);
    assert!(second.contains("broken.py"), "{second}");
}

#[test]
fn a_file_too_deep_to_format_is_named_on_every_run() {
    let dir = project(&[
        ("deep.py", &deep()),
        ("ok.py", "y = 1\n"),
        ("page.md", "```python\nx = 1\n```\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "--check"]] {
        let run = rasp(dir.path(), args);
        assert_eq!(run.status.code(), Some(2), "{run:?}");
        assert!(said(&run).contains("deep.py"), "{run:?}");
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("deep.py")).unwrap(),
        deep()
    );
}

#[test]
fn a_file_too_deep_to_format_is_named_after_ruff_called_it_clean() {
    let dir = project(&[("deep.py", &deep()), ("ok.py", "y = 1\n")]);
    let lint = rasp(dir.path(), &["lint"]);
    assert_eq!(lint.status.code(), Some(0), "{lint:?}");
    let run = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(run.status.code(), Some(2), "{run:?}");
    assert!(said(&run).contains("deep.py"), "{run:?}");
}

#[test]
fn a_changed_nested_config_reformats_an_unchanged_file() {
    let dir = project(&[
        ("pkg/__init__.py", ""),
        ("pkg/sub/__init__.py", ""),
        ("pkg/sub/ruff.toml", "line-length = 80\n"),
        ("pkg/sub/a.py", "value = call(first, second)\n"),
    ]);
    let check = || rasp(dir.path(), &["fmt", "--check"]).status.code();
    assert_eq!(check(), Some(0));
    std::fs::write(dir.path().join("pkg/sub/ruff.toml"), "line-length = 20\n").unwrap();
    assert_eq!(check(), Some(1));
}

#[test]
fn a_broken_config_in_a_folder_nobody_checks_is_not_an_error() {
    let dir = project(&[
        ("a.py", "x = 1\n"),
        ("node_modules/tool/ruff.toml", "nonsense = 1\n"),
        ("vendor/tool/ruff.toml", "nonsense = 1\n"),
        (".venv/lib/pyproject.toml", "[tool.ruff]\nnonsense = 1\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["lint"]] {
        let run = rasp(dir.path(), args);
        assert_eq!(run.status.code(), Some(0), "{run:?}");
        assert!(!said(&run).contains("nonsense"), "{run:?}");
    }
}

#[test]
fn a_notebook_with_another_extension_keeps_its_numbers() {
    let notebook = r#"{"cells":[{"cell_type":"code","execution_count":null,"id":"a","metadata":{"z":1,"wide":123456789012345678901234567890,"a":2},"outputs":[],"source":["import os\n","x  = 1\n"]}],"metadata":{},"nbformat":4,"nbformat_minor":5}"#;
    for args in [
        &["fmt", "--extension", "foo:ipynb", "n.foo"][..],
        &["lint", "--fix", "--extension", "foo:ipynb", "n.foo"],
    ] {
        let dir = project(&[("n.foo", notebook)]);
        let run = rasp(dir.path(), args);
        let after = std::fs::read_to_string(dir.path().join("n.foo")).unwrap();
        assert_ne!(after, notebook, "{run:?}");
        assert!(after.contains("123456789012345678901234567890"), "{after}");
        assert!(after.find("\"a\": 2") < after.find("\"z\": 1"), "{after}");
    }
}

#[test]
fn the_summary_comes_after_the_diff() {
    let dir = project(&[("a.py", "x  = 1\n"), ("b.py", "y  = 1\n")]);
    let log = std::fs::File::create(dir.path().join("log.txt")).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--diff"])
        .current_dir(dir.path())
        .env("RASP_CACHE_DIR", dir.path().join(".cache"))
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
    let log = std::fs::read_to_string(dir.path().join("log.txt")).unwrap();
    assert!(log.contains("+y = 1"), "{log}");
    assert!(
        log.find("+y = 1") < log.find("2 files would be reformatted"),
        "{log}"
    );
}

#[test]
fn a_file_that_the_layout_would_break_stays_as_written() {
    let text = format!(
        "def f(*args):\n    return*\"{} *\"\n\nx  = 1\n",
        "long ".repeat(20)
    );
    let place = project(&[("star.py", &text), ("ugly.py", "x  = 1\n")]);
    for _ in 0..2 {
        let output = rasp(place.path(), &["fmt"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(
            said.contains("star.py:2:11: Starred expression cannot be used here"),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("star.py")).unwrap(),
            text
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("ugly.py")).unwrap(),
            "x = 1\n"
        );
    }
}

#[test]
fn a_block_of_markdown_that_the_formatter_would_break_stays_as_written() {
    let code = "try:\n    pass\nexcept (A := B, C):\n    pass\n";
    let lines: Vec<_> = code.lines().collect();
    let session = format!(">>> {}\n", lines.join("\n... "));
    let text = |tidy: &str| {
        format!(
            "# Blocks\n\n```python\n{code}```\n\n```pycon\n{session}```\n\n- item\n\n  ```py\n  {}\n  ```\n\n```pycon\n>>> print 1\n>>> {tidy}\n```\n\n```python\n{tidy}\n```\n",
            lines.join("\n  ")
        )
    };
    let place = project(&[
        ("a.md", &text("x=1")),
        ("ruff.toml", "target-version = \"py314\"\n"),
    ]);
    let output = rasp(place.path(), &["fmt"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let now = std::fs::read_to_string(place.path().join("a.md")).unwrap();
    assert_eq!(now, text("x = 1"));
}

#[test]
fn a_file_that_the_formatter_would_break_stays_as_written() {
    let reason = "The formatted text would not parse, so the source stays as written: ";
    for text in [
        "do_a() if (  # why\n    cond\n) else do_b()\n",
        "for (  # why\n    (k, v)) in d.items():\n  pass\n",
        "try:\n  while a:\n        b\n    # fmt: off\nfinally:  # fmt: skip\n  c\nz=1\n",
        "do_a() if (  # why\n    cond\n) else do_b()\ny = 2 * 3\n",
        "try:\n    pass\nexcept (A := B, C):\n    pass\n",
    ] {
        let place = project(&[
            ("a.py", text),
            ("ruff.toml", "target-version = \"py314\"\n"),
        ]);
        let checked = rasp(place.path(), &["fmt", "--check"]);
        assert_eq!(checked.status.code(), Some(2), "{}", said(&checked));
        assert!(said(&checked).contains(reason), "{}", said(&checked));
        let output = rasp(place.path(), &["fmt"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(
            said.contains(&format!("Failed to parse a.py:1:1: {reason}")),
            "{said}"
        );
        assert_eq!(
            std::fs::read_to_string(place.path().join("a.py")).unwrap(),
            text
        );
    }
}

#[test]
fn a_notebook_that_the_formatter_would_break_stays_as_written() {
    let cell = |source: &str| {
        format!(
            r#"{{"cell_type":"code","execution_count":null,"id":"a{}","metadata":{{}},"outputs":[],"source":{source:?}}}"#,
            source.len()
        )
    };
    let text = format!(
        r#"{{"cells":[{},{}],"metadata":{{"language_info":{{"name":"python"}}}},"nbformat":4,"nbformat_minor":5}}"#,
        cell("x  = 1\n"),
        cell("do_a() if (  # why\n    cond\n) else do_b()"),
    );
    let place = project(&[("a.ipynb", &text)]);
    let output = rasp(place.path(), &["fmt"]);
    let said = said(&output);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("Failed to parse a.ipynb"), "{said}");
    assert_eq!(
        std::fs::read_to_string(place.path().join("a.ipynb")).unwrap(),
        text
    );
}

#[test]
fn a_text_that_a_stopped_run_left_is_named_on_every_check() {
    let left = "nested/.rasp-abcdef-0123456789abcdef-0123456789abcdef.old";
    let dir = project(&[
        ("clean.py", "x = 1\n"),
        ("nested/other.py", "y = 2\n"),
        (left, "typed\n"),
    ]);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    for run in 0..3 {
        let output = said(&rasp(dir.path(), &["fmt", "--check"]));
        assert!(output.contains("it may be yours"), "{run}: {output}");
    }
    assert!(dir.path().join(left).exists());
}
