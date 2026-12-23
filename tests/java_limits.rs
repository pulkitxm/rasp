use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SMALL: &str = "class Small{void f(){int x=1;}}\n";

fn project(config: &str, files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), config).unwrap();
    for (name, text) in files {
        std::fs::write(root.join(name), text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn told(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn failed(output: &Output) -> String {
    let said = told(output);
    assert!(
        matches!(output.status.code(), Some(1 | 2)),
        "{}: {said}",
        output.status
    );
    said
}

fn large(members: usize) -> String {
    let mut text = "class Big {\n".to_owned();
    for at in 0..members {
        _ = write!(text, "  private int a{at};\n\n  void m{at}() {{}}\n\n");
    }
    text.push_str("}\n");
    text
}

fn a_stopped_file_is_named_and_fails_every_command(config: &str, members: usize, reason: &str) {
    let big = large(members);
    let (_dir, root) = project(config, &[("Big.java", &big), ("Small.java", SMALL)]);
    let named = |said: &str| {
        let lines = said.lines();
        lines
            .into_iter()
            .any(|line| line.contains("Big.java") && line.contains(reason))
    };

    let checked = failed(&rasp(&root, &["fmt", "--check"]));
    assert!(named(&checked), "{checked}");
    assert!(checked.contains("would reformat Small.java"), "{checked}");

    let linted = failed(&rasp(&root, &["lint"]));
    assert!(named(&linted), "{linted}");
    assert!(linted.contains("Small.java"), "{linted}");

    let written = failed(&rasp(&root, &["fmt"]));
    assert!(named(&written), "{written}");
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert!(read("Big.java") == big, "the big file was changed");
    assert!(read("Small.java").starts_with("class Small {\n"));
}

#[test]
fn a_java_file_over_the_time_limit_is_named_and_fails() {
    a_stopped_file_is_named_and_fails_every_command(
        "[limits]\ntimeout = 1\n",
        50_000,
        "timed out after 1s",
    );
}

#[test]
fn a_java_file_over_the_memory_limit_is_named_and_fails() {
    a_stopped_file_is_named_and_fails_every_command(
        "[limits]\nmemory = 120\n",
        100_000,
        "used more than 120 MiB of memory",
    );
}

fn method(body: &str) -> String {
    format!("class A {{\n  void f() {{\n    {body}\n  }}\n}}\n")
}

#[test]
fn huge_java_shapes_end_cleanly() {
    let chain = |part: &str, joined: &str| vec![part; 3_000].join(joined);
    let fine = [
        ("Sum.java", method(&format!("int x = {};", chain("a", " + ")))),
        ("Calls.java", method(&format!("x{};", ".a()".repeat(3_000)))),
        (
            "Elses.java",
            method(&format!("if (a) {{}}{}", " else if (b) {}".repeat(3_000))),
        ),
        (
            "Array.java",
            method(&format!("int[] x = {{{}}};", chain("1", ", "))),
        ),
        (
            "Strings.java",
            method(&format!("String s = {};", chain("\"ab cd\"", " + "))),
        ),
        (
            "Comment.java",
            format!("/**\n{} */\nclass A {{}}\n", " * word\n".repeat(3_000)),
        ),
    ];
    let refused = [
        (
            "Blocks.java",
            method(&format!("{}{}", "{".repeat(10_000), "}".repeat(10_000))),
        ),
        (
            "Parens.java",
            method(&format!(
                "int x = {}1{};",
                "(".repeat(10_000),
                ")".repeat(10_000)
            )),
        ),
        (
            "Generics.java",
            method(&format!(
                "{}A{} x;",
                "List<".repeat(10_000),
                ">".repeat(10_000)
            )),
        ),
        (
            "Annotations.java",
            format!(
                "class A {{\n  {}{}\n  void f() {{}}\n}}\n",
                "@B(".repeat(10_000),
                ")".repeat(10_000)
            ),
        ),
        (
            "Ternary.java",
            method(&format!("int x = {}0;", "a ? 1 : ".repeat(50_000))),
        ),
    ];
    let files: Vec<(&str, &str)> = fine
        .iter()
        .chain(&refused)
        .map(|(name, text)| (*name, text.as_str()))
        .collect();

    let (_dir, root) = project("", &files);
    let checked = failed(&rasp(&root, &["fmt", "--check"]));
    assert!(!checked.contains("crashed"), "{checked}");
    assert!(!checked.contains("timed out"), "{checked}");
    for (name, _) in &fine {
        assert!(!checked.contains(&format!("failed {name}")), "{checked}");
    }
    for (name, _) in &refused {
        assert!(checked.contains(&format!("failed {name}")), "{checked}");
    }

    for config in [
        "",
        "[lint.java]\nengine = \"pmd\"\n",
        "[lint.java]\nconfig = \"/sun_checks.xml\"\n",
    ] {
        std::fs::write(root.join("rasp.toml"), config).unwrap();
        let linted = failed(&rasp(&root, &["lint", "--output-format", "concise"]));
        assert!(!linted.contains("crashed"), "{linted}");
        assert!(!linted.contains("timed out"), "{linted}");
        for (name, _) in &fine {
            let unchecked = format!("could not lint {name}");
            assert!(!linted.contains(&unchecked), "{linted}");
        }
        for name in ["Blocks.java", "Parens.java", "Generics.java"] {
            let unchecked = format!("could not lint {name}");
            assert!(linted.contains(&unchecked), "{linted}");
        }
    }
}

#[test]
fn a_very_long_line_is_not_copied_into_every_finding() {
    let line = "int a=1;".repeat(3_000);
    let text = format!("class A {{ void f() {{ {line} }} }}\n");
    let (_dir, root) = project("", &[("A.java", &text)]);
    let output = rasp(&root, &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let findings = report["diagnostics"].as_array().unwrap();
    assert!(findings.len() > 3_000, "{}", findings.len());
    for finding in findings {
        assert!(finding["source"].as_str().unwrap().len() <= 4096);
    }
}
