use std::path::Path;
use std::process::{Command, Output};

fn project() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("pyproject.toml", "[\n"),
        ("a.py", "x=1\n"),
        ("app.py", "import os\n"),
        ("config.yaml", "a:   1\n"),
        ("index.js", "debugger;\n"),
    ] {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

#[test]
fn fmt_formats_the_other_languages_when_ruff_cannot_read_a_config() {
    let project = project();
    let output = rasp(project.path(), &["fmt", "--check"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("config.yaml"), "{stdout}");

    let output = rasp(project.path(), &["fmt"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert_eq!(stderr.matches("pyproject.toml").count(), 1, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(project.path().join("config.yaml")).unwrap(),
        "a: 1\n"
    );
}

#[test]
fn lint_keeps_the_other_findings_when_ruff_cannot_read_a_config() {
    let project = project();
    let output = rasp(project.path(), &["lint"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{stdout}");
    assert!(stdout.contains("no-debugger"), "{stdout}");
    assert!(stdout.contains("ruff could not run"), "{stdout}");

    let output = rasp(project.path(), &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(2), "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert_eq!(report["failed"][0]["tool"], "ruff", "{report}");
    assert_eq!(
        report["diagnostics"][0]["rule"], "oxlint/eslint/no-debugger",
        "{report}"
    );
}

#[test]
fn a_named_markdown_file_with_python_blocks_is_not_clean_when_ruff_cannot_read_a_config() {
    let project = project();
    let blocks = "# T\n\n```python\nx=1\n```\n";
    for (name, text, code) in [
        ("blocks.md", blocks.to_owned(), 2),
        ("windows.md", blocks.replace('\n', "\r\n"), 2),
        ("tildes.md", "- a\n\n  ~~~ py\n  x=1\n  ~~~".to_owned(), 2),
        ("plain.md", "# T\n\n```sh\npython a.py\n```\n".to_owned(), 0),
        ("upper.md", "```Python\nx=1\n```\n".to_owned(), 2),
        ("tab.md", "```\tpython\nx=1\n```\n".to_owned(), 2),
        ("quotes.md", "```py\nx = \"a\"\n```\n".to_owned(), 2),
        ("simple.md", "```py\nx = 1\n```\n".to_owned(), 2),
        ("broken.md", "```py\nx = = 1\n```\n".to_owned(), 2),
        (
            "mark.md",
            "\u{feff}# A\n\n```py\nx = 1\n```\n".to_owned(),
            2,
        ),
        ("other.markdown", BLOCK.to_owned(), 0),
        ("other.MD", BLOCK.to_owned(), 0),
        ("braces.md", "```{python}\nx = 1\n```\n".to_owned(), 2),
        (
            "title.md",
            "```py title=\"a.py\"\nx = 1\n```\n".to_owned(),
            2,
        ),
        ("open.md", "```py\nx = 1\n".to_owned(), 2),
        (
            "below.md",
            "```python``` text\n\n```py\nx = 1\n```\n".to_owned(),
            2,
        ),
        (
            "wide.md",
            "```py\nx = \"\u{e9}\u{4e16}\"\n```\n".to_owned(),
            2,
        ),
        ("console.md", "```pycon\n>>> x = 1\n```\n".to_owned(), 2),
        ("output.md", "```pycon\n1\n```\n".to_owned(), 0),
        ("empty.md", String::new(), 0),
        ("hollow.md", "```py\n\n```\n".to_owned(), 0),
        (
            "off.md",
            "<!-- fmt: off -->\n\n```py\nx = 1\n```\n".to_owned(),
            0,
        ),
        (
            "on.md",
            "<!-- fmt: off -->\n<!-- fmt: on -->\n\n```py\nx = 1\n```\n".to_owned(),
            2,
        ),
        (
            "with space.md",
            "- a\n\n  ```py\n  x = 1\n  ```\n".to_owned(),
            2,
        ),
        ("returns.md", "```python\rx=1\r```\r".to_owned(), 2),
        (
            "tilde.md",
            "~~~text\n```python\nx=1\n```\n~~~\n".to_owned(),
            0,
        ),
        ("quote.md", "> ```python\n> x=1\n> ```\n".to_owned(), 0),
        ("inline.md", "```python``` text\n".to_owned(), 0),
        ("trace.md", "```pytb\nTraceback\n```\n".to_owned(), 0),
        (
            "nested.md",
            "````md\n```python\nx=1\n```\n````\n".to_owned(),
            0,
        ),
    ] {
        std::fs::write(project.path().join(name), text).unwrap();
        let output = rasp(project.path(), &["fmt", name]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(code), "{name}: {stdout}");
        assert_eq!(
            stdout.contains("pyproject.toml") && stdout.contains(&format!("failed {name}  ")),
            code == 2,
            "{name}: {stdout}"
        );
    }
}

#[test]
fn the_python_blocks_of_markdown_are_the_ones_that_ruff_formats() {
    let broken = project();
    let healthy = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("backticks.md", "```python\nx=1\n```\n"),
        ("tildes.md", "~~~~ py\nx=1\n~~~~\n"),
        ("list.md", "- a\n\n  ```py3\n  x=1\n  ```\n"),
        ("title.md", "```python3 title=\"a\"\nx=1\n```\n"),
        ("dash.md", "```python-repl\nx=1\n```\n"),
        ("braces.md", "```{pyi}\nx=1\n```\n"),
        ("class.md", "```{.python}\nx=1\n```\n"),
        ("console.md", "```pycon\n>>> x=1\n```\n"),
        ("open.md", "```python\nx=1\n"),
        ("quote.md", "> ```python\n> x=1\n> ```\n"),
        ("off.md", "<!-- fmt: off -->\n\n```python\nx=1\n```\n"),
        (
            "docs.md",
            "<!-- Blacken-Docs:off-->\n\n```python\nx=1\n```\n",
        ),
        ("loud.md", "<!-- fmt: OFF -->\n\n```python\nx=1\n```\n"),
        ("gradual.md", "```pythonista\nx=1\n```\n"),
        ("text.md", "~~~text\n```python\nx=1\n```\n~~~\n"),
        (
            "short.md",
            "````python\nx=1\ny = \"\"\"\n```\n\"\"\"\n````\n",
        ),
        ("mark.md", "\u{feff}```python\nx=1\n```\n"),
        (
            "markoff.md",
            "\u{feff}<!-- fmt: off -->\n\n```python\nx=1\n```\n",
        ),
        ("other.markdown", "```python\nx=1\n```\n"),
        ("mixed.md", "```python\nx=1\ny = \"\"\"\n~~~\n\"\"\"\n```\n"),
        ("inline.md", "```python``` text\n"),
        ("shell.md", "```sh\nx=1\n```\n"),
    ] {
        for project in [broken.path(), healthy.path()] {
            std::fs::write(project.join(name), text).unwrap();
        }
        let output = rasp(healthy.path(), &["fmt", name]);
        assert_eq!(output.status.code(), Some(0), "{name}");
        let formatted = std::fs::read_to_string(healthy.path().join(name)).unwrap();
        let output = rasp(broken.path(), &["fmt", name]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let changed = formatted.contains("x = 1");
        let reported = output.status.code() == Some(2);
        assert_eq!(reported, changed, "{name}: {formatted}{stdout}");
    }
}

const BLOCK: &str = "```py\nx = 1\n```\n";

fn nested(root_config: &str, nested_config: &str) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join("bad dir")).unwrap();
    for (name, text) in [
        ("pyproject.toml", root_config),
        ("good.py", "x = 1\n"),
        ("doc.md", BLOCK),
        ("plain.md", "# A\n"),
        ("bad dir/pyproject.toml", nested_config),
        ("bad dir/doc.md", BLOCK),
        ("bad dir/plain.md", "# A\n"),
        ("bad dir/other.markdown", BLOCK),
    ] {
        std::fs::write(root.join(name), text).unwrap();
    }
    for args in [&["init", "-q"][..], &["add", "doc.md", "plain.md"]] {
        let done = Command::new("git").args(args).current_dir(root).status();
        assert!(done.unwrap().success());
    }
    project
}

#[test]
fn every_markdown_file_that_ruff_did_not_look_at_is_told() {
    let broken = "[tool.ruff]\nline-length = \"x\"\n";
    let inner = nested("", broken);
    let outer = nested(broken, "");
    for (project, args, told) in [
        (&inner, &["."][..], &["bad dir/doc.md"][..]),
        (&inner, &["bad dir"], &["bad dir/doc.md"]),
        (&inner, &["bad dir/doc.md"], &["bad dir/doc.md"]),
        (&inner, &["good.py", "bad dir/doc.md"], &["bad dir/doc.md"]),
        (&inner, &["--staged"], &[]),
        (&inner, &["bad dir/plain.md", "good.py"], &[]),
        (&outer, &["--staged"], &["doc.md"]),
        (
            &outer,
            &["doc.md", "bad dir/doc.md"],
            &["doc.md", "bad dir/doc.md"],
        ),
        (&outer, &["plain.md"], &[]),
    ] {
        for mode in [&["fmt"][..], &["fmt", "--check"], &["fmt", "--diff"]] {
            let output = rasp(project.path(), &[mode, args].concat());
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let shown = format!("{mode:?} {args:?}: {stdout}{stderr}");
            let code = if told.is_empty() { 0 } else { 2 };
            assert_eq!(output.status.code(), Some(code), "{shown}");
            for name in told {
                let line =
                    format!("failed {name}  its Python blocks were not formatted, because ruff ");
                assert_eq!(stdout.matches(&line).count(), 1, "{shown}");
            }
            assert_eq!(
                stdout.matches("Python blocks").count(),
                told.len(),
                "{shown}"
            );
        }
    }
    std::fs::write(
        outer.path().join("rasp.toml"),
        "[files]\nexclude = [\"doc.md\"]\n",
    )
    .unwrap();
    let output = rasp(outer.path(), &["fmt", "--check", "doc.md"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn a_repaired_config_formats_the_blocks_of_a_file_that_was_told() {
    let project = nested("[tool.ruff]\nline-length = \"x\"\n", "");
    let doc = project.path().join("doc.md");
    std::fs::write(&doc, "```py\nx=1\n```\n").unwrap();
    let output = rasp(project.path(), &["fmt", "doc.md"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), "```py\nx=1\n```\n");
    std::fs::write(project.path().join("pyproject.toml"), "").unwrap();
    let output = rasp(project.path(), &["fmt", "doc.md"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), BLOCK);
    std::fs::write(
        project.path().join("pyproject.toml"),
        "[tool.ruff]\nline-length = \"x\"\n",
    )
    .unwrap();
    let output = rasp(project.path(), &["fmt", "--check", "doc.md"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_named_markdown_file_beside_a_broken_config_is_formatted_whole() {
    let project = nested("", "[tool.ruff]\nline-length = \"x\"\n");
    let doc = project.path().join("doc.md");
    std::fs::write(&doc, "```py\nx=1\n```\n").unwrap();
    let output = rasp(project.path(), &["fmt", "doc.md", "bad dir/doc.md"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(2), "{stdout}");
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), BLOCK, "{stdout}");
    assert_eq!(stdout.matches("failed ").count(), 1, "{stdout}");
    assert!(stdout.contains("failed bad dir/doc.md  "), "{stdout}");
}

#[test]
fn a_folder_beside_a_broken_config_is_formatted() {
    let project = nested("", "[tool.ruff]\nline-length = \"x\"\n");
    let docs = project.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    for named in [&["docs"][..], &["docs", "docs/doc.md"]] {
        std::fs::write(docs.join("doc.md"), "```py\nx=1\n```\n").unwrap();
        let mut args = vec!["fmt", "bad dir/doc.md"];
        args.extend(named);
        let output = rasp(project.path(), &args);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(2), "{stdout}");
        let now = std::fs::read_to_string(docs.join("doc.md")).unwrap();
        assert_eq!(now, BLOCK, "{stdout}");
        assert_eq!(stdout.matches("failed ").count(), 1, "{stdout}");
        assert!(stdout.contains("failed bad dir/doc.md  "), "{stdout}");
    }
}

#[test]
fn a_broken_config_in_a_folder_that_ruff_excludes_is_no_failure() {
    for exclude in [
        "extend-exclude = [\"bad dir\"]",
        "exclude = [\"bad dir\"]",
        "force-exclude = true\nextend-exclude = [\"bad*\"]",
    ] {
        let project = nested(
            &format!("[tool.ruff]\n{exclude}\n"),
            "[tool.ruff]\nline-length = \"x\"\n",
        );
        std::fs::write(project.path().join("bad dir/a.py"), "x = 1\n").unwrap();
        for args in [
            &["fmt", "--check"][..],
            &["fmt", "--check", "."],
            &["lint"],
            &["lint", "."],
        ] {
            let output = rasp(project.path(), args);
            let shown = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(output.status.code(), Some(0), "{exclude} {args:?}: {shown}");
        }
        let output = rasp(project.path(), &["fmt", "--check", "bad dir/doc.md"]);
        assert_eq!(output.status.code(), Some(2), "{exclude}");
        if !exclude.contains("force") {
            let output = rasp(project.path(), &["lint", "bad dir/a.py"]);
            assert_eq!(output.status.code(), Some(2), "{exclude}");
        }
    }
}

#[test]
fn a_broken_config_in_a_folder_that_rasp_excludes_is_no_failure() {
    for (exclude, failed) in [
        ("bad dir/**", false),
        ("**/bad dir/**", false),
        ("bad dir/pyproject.toml", true),
    ] {
        let project = nested("", "[tool.ruff]\nline-length = \"x\"\n");
        std::fs::write(
            project.path().join("rasp.toml"),
            format!("[files]\nexclude = [\"{exclude}\"]\n"),
        )
        .unwrap();
        std::fs::write(project.path().join("bad dir/a.py"), "x = 1\n").unwrap();
        for args in [&["fmt", "--check"][..], &["lint"]] {
            let output = rasp(project.path(), args);
            let shown = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                output.status.code() == Some(2),
                failed,
                "{exclude}: {shown}"
            );
            assert_eq!(shown.contains("cannot read"), failed, "{exclude}: {shown}");
        }
    }
}
