use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const GOOD: &str = "package demo;\n\nclass Good {\n  int Bad;\n}\n";
const BROKEN: &str = "package demo;\n\nclass Broken {\n";
const PMD: &str = "[lint.java]\nengine = \"pmd\"\n";

const HEADER: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n";

const OWN_PMD: &str = "<?xml version=\"1.0\"?>\n<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\">\n  <description>own</description>\n  <rule ref=\"category/java/codestyle.xml/UnnecessarySemicolon\"/>\n</ruleset>\n";

const UNKNOWN_PMD: &str = "<?xml version=\"1.0\"?>\n<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\">\n  <description>own</description>\n  <rule name=\"OwnRule\" language=\"java\" class=\"com.example.OwnRule\" message=\"m\"/>\n</ruleset>\n";

fn checkstyle(rules: &str) -> String {
    format!("{HEADER}<module name=\"Checker\">\n{rules}</module>\n")
}

fn member_names() -> String {
    checkstyle("<module name=\"TreeWalker\">\n<module name=\"MemberName\"/>\n</module>\n")
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn without_java(root: &Path, args: &[&str]) -> Output {
    let empty = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("PATH", empty.path())
        .env_remove("JAVA_HOME")
        .env_remove("RASP_JAVA")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace('\\', "/")
}

fn assert_fails(output: &Output, named: &[&str]) {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout).replace('\\', "/"),
        stderr(output)
    );
    assert_eq!(output.status.code(), Some(2), "{text}");
    for name in named {
        assert!(text.contains(name), "{name} is not in {text}");
    }
}

fn json(output: &Output) -> serde_json::Value {
    let mut documents = serde_json::Deserializer::from_slice(&output.stdout).into_iter();
    documents.next().unwrap().unwrap()
}

fn places(output: &Output) -> Vec<(String, u64, u64, u64, String)> {
    let value = json(output);
    let mut found: Vec<_> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["end_column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn rules_that_need_the_official_tool_fail_without_java() {
    let own = checkstyle(
        "<module name=\"TreeWalker\">\n<module name=\"MemberName\"><property name=\"format\" value=\"(\"/></module>\n</module>\n",
    );
    for (engine, file, rules, lacking) in [
        ("", "checkstyle.xml", own.as_str(), "MemberName.format"),
        (PMD, "pmd.xml", UNKNOWN_PMD, "OwnRule"),
    ] {
        let (_dir, root) = project(&[
            ("rasp.toml", engine),
            (file, rules),
            ("src/Good.java", GOOD),
            ("src/Other.java", GOOD),
        ]);
        let named = [
            lacking,
            file,
            "src/Good.java",
            "src/Other.java",
            "needs Java",
        ];
        for args in [&["lint", "."][..], &["lint"]] {
            assert_fails(&without_java(&root, args), &named);
        }
        let output = without_java(&root, &["lint", "--output-format", "json", "."]);
        assert_eq!(output.status.code(), Some(2));
        let value = json(&output);
        assert_eq!(value["summary"]["complete"], false);
        let failed = value["failed"].to_string();
        for name in named {
            assert!(failed.contains(name), "{name} is not in {failed}");
        }
        let output = without_java(&root, &["lint", "--output-format", "sarif", "."]);
        assert_eq!(output.status.code(), Some(2));
        let invocation = &json(&output)["runs"][0]["invocations"][0];
        assert_eq!(invocation["executionSuccessful"], false);
        assert!(invocation.to_string().contains(lacking), "{invocation}");
    }
}

#[test]
fn a_file_that_rasp_cannot_decide_fails_without_java() {
    let rules = checkstyle(
        "<module name=\"TreeWalker\">\n<module name=\"Indentation\"><property name=\"basicOffset\" value=\"6\"/></module>\n<module name=\"SuppressionXpathSingleFilter\"><property name=\"checks\" value=\"Indentation\"/><property name=\"query\" value=\"//METHOD_DEF\"/></module>\n</module>\n",
    );
    let source = "package demo;\n\nclass C {\n  void f() {}\n}\n";
    let (_dir, root) = project(&[("checkstyle.xml", &rules), ("src/C.java", source)]);
    let output = without_java(&root, &["lint", "."]);
    assert_fails(&output, &["src/C.java", "needs Java"]);
}

#[test]
fn a_java_file_that_cannot_be_parsed_fails_every_command_that_reads_it() {
    let own = member_names();
    for (engine, rules) in [
        ("", None),
        (PMD, None),
        ("", Some(("checkstyle.xml", own.as_str()))),
        (PMD, Some(("pmd.xml", OWN_PMD))),
    ] {
        let mut files = vec![("rasp.toml", engine), ("src/Broken.java", BROKEN)];
        files.extend(rules);
        let (_dir, root) = project(&files);
        for args in [&["lint", "."][..], &["lint"], &["lint", "src"]] {
            assert_fails(&without_java(&root, args), &["src/Broken.java"]);
        }
        for args in [&["fmt", "--check", "."][..], &["fmt", "."]] {
            assert_fails(&without_java(&root, args), &["src/Broken.java"]);
        }
        let text = std::fs::read_to_string(root.join("src/Broken.java")).unwrap();
        assert_eq!(text, BROKEN);
    }
}

#[test]
fn a_java_file_that_is_not_utf_8_text_is_not_passed_over() {
    for bytes in [
        &b"class A { String s = \"\xe9\"; }\n"[..],
        b"class A { int x;\0 }\n",
    ] {
        let (_dir, root) = project(&[("A.java", "")]);
        std::fs::write(root.join("A.java"), bytes).unwrap();
        for args in [
            &["fmt", "--check", "."][..],
            &["fmt", "."],
            &["fmt", "A.java"],
        ] {
            assert_fails(&without_java(&root, args), &["A.java", "left unformatted"]);
        }
        assert_eq!(std::fs::read(root.join("A.java")).unwrap(), bytes);
    }
}

#[test]
fn a_checkstyle_file_that_checkstyle_refuses_fails_and_still_reports() {
    for (rules, named) in [
        (
            "<module name=\"TreeWalker\">\n<module name=\"com.example.OwnCheck\"/>\n<module name=\"MemberName\"/>\n</module>\n",
            "com.example.OwnCheck",
        ),
        (
            "<module name=\"TreeWalker\">\n<module name=\"MemberName\"/>\n<module name=\"LineLength\"/>\n</module>\n",
            "LineLength",
        ),
        (
            "<property name=\"cacheFile\" value=\"${my.cache}\"/>\n<module name=\"TreeWalker\">\n<module name=\"MemberName\"/>\n</module>\n",
            "my.cache",
        ),
    ] {
        let rules = checkstyle(rules);
        let (_dir, root) = project(&[("checkstyle.xml", &rules), ("src/Good.java", GOOD)]);
        for args in [&["lint", "."][..], &["lint"]] {
            let output = without_java(&root, args);
            assert_fails(&output, &[named, "Checkstyle 14.5.0 refuses", "MemberName"]);
        }
        let output = without_java(&root, &["lint", "--output-format", "json", "."]);
        assert_eq!(output.status.code(), Some(2));
        let found = places(&output);
        assert!(
            found.iter().any(|d| d.4 == "checkstyle/MemberName"),
            "{found:?}"
        );
        assert!(json(&output)["failed"].to_string().contains(named));
    }
}

#[test]
fn what_a_build_sets_does_not_make_a_checkstyle_file_fail() {
    let rules = checkstyle(
        "<property name=\"basedir\" value=\"${basedir}\"/>\n<property name=\"cacheFile\" value=\"${checkstyle.cache.file}\"/>\n<module name=\"TreeWalker\">\n<module name=\"MemberName\"/>\n</module>\n",
    );
    let (_dir, root) = project(&[("checkstyle.xml", &rules), ("src/Good.java", GOOD)]);
    let output = without_java(&root, &["lint", "."]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
}

#[test]
fn pmd_reads_escapes_and_checkstyle_refuses_them() {
    let source = "package p;\n\nclass Cols {\n  void f() {\n    int \\u0061 = 1; int b\\u0062 = (2); ;\n    int c = 3;\\u000A int d = 4;\n  }\n}\n";
    let (_dir, root) = project(&[("rasp.toml", PMD), ("Cols.java", source)]);
    let output = without_java(&root, &["lint", "--output-format", "json", "."]);
    let found: Vec<_> = places(&output)
        .into_iter()
        .map(|(_, line, column, end, rule)| (line, column, end, rule))
        .collect();
    let unused = |line, column, end| (line, column, end, "pmd/UnusedLocalVariable".to_owned());
    assert_eq!(
        found,
        [
            unused(5, 9, 10),
            unused(5, 25, 27),
            (5, 35, 38, "pmd/UselessParentheses".to_owned()),
            (5, 40, 41, "pmd/UnnecessarySemicolon".to_owned()),
            unused(6, 9, 10),
            unused(6, 26, 27),
        ]
    );
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    let output = without_java(&root, &["lint", "."]);
    assert_fails(&output, &["Cols.java:5:9", "unicode escapes"]);
}

const UNSTABLE: &str =
    "/**\n * {@code\n * a\n *\n * b\n * <pre>c</pre>\n * }\n */\nclass A {   int x;}\n";

#[test]
fn what_formatting_leaves_off_is_said_on_every_run() {
    let (_dir, root) = project(&[("A.java", UNSTABLE)]);
    let note = "A.java: Javadoc formatting was left off";
    let says = |args: &[&str], code: i32| {
        let output = without_java(&root, args);
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {text}");
        assert!(text.contains(note), "{args:?}: {text}");
        output
    };
    drop(says(&["fmt", "--check", "."], 1));
    let output = says(&["fmt", "--check", "--output-format", "json", "."], 1);
    let message = json(&output)[0]["message"].as_str().unwrap().to_owned();
    assert!(message.contains("Javadoc formatting left off"), "{message}");
    for args in [
        &["fmt", "."][..],
        &["fmt", "."],
        &["fmt", "--check", "."],
        &["fmt", "--check", "."],
        &["fmt", "--check", "A.java"],
    ] {
        drop(says(args, 0));
    }
}
