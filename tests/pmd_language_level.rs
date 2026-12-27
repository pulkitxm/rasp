use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
#[path = "support/time_limit.rs"]
mod time_limit;

type Found = (String, u64, u64, String);

fn write(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[lint.java]\nengine = \"pmd\"\n").unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

struct Run {
    code: Option<i32>,
    report: serde_json::Value,
    stderr: String,
}

impl Run {
    fn found(&self, path: &str) -> Vec<Found> {
        self.report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["path"] == path)
            .map(|found| {
                (
                    found["rule"].as_str().unwrap().to_owned(),
                    found["line"].as_u64().unwrap(),
                    found["column"].as_u64().unwrap(),
                    found["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    fn unchecked(&self) -> Vec<&str> {
        self.report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|failed| failed["message"].as_str().unwrap())
            .collect()
    }
}

fn lint(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> Run {
    let cache = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", cache.path())
        .env_remove("GITHUB_ACTIONS");
    for (name, value) in env {
        _ = command.env(name, value);
    }
    let output = command.output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Run {
        code: output.status.code(),
        report: serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {stderr}")),
        stderr,
    }
}

#[cfg(unix)]
mod scripted {
    use std::os::unix::fs::PermissionsExt as _;

    use super::{Run, lint, time_limit, write};

    const OWN_RULE: &str = r#"<ruleset name="own"><rule name="Own" language="java" class="com.example.OwnRule" message="own"/></ruleset>"#;

    const JAVA: &str = r#"#!/bin/sh
case "$*" in *-version\ * | *-version) exit 0 ;; esac
level=newest
names=
for arg in "$@"; do
  case "$arg" in
  --use-version=*) level=${arg#*=} ;;
  *.java) names="$names $arg" ;;
  esac
done
echo "$level$names" >> "$LOG"
files= errors= crash= cut=
fail() {
  errors="$errors${errors:+,}{\"filename\":\"$1\",\"message\":\"$2\"}"
}
for name in $names; do
  at="ParseException: Parse exception in file '$name' at line 2, column 7:"
  case "$name:$level" in
  Var.java:newest) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Old.java:newest | Old.java:java-9) fail "$name" "$at Since Java 1.5, 'enum' is reserved and cannot be used as an identifier" ;;
  Old.java:java-1.4) fail "$name" "$at Since Java 1.4, 'assert' is reserved and cannot be used as an identifier" ;;
  Mixed.java:java-27-preview) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Mixed.java:* | Next.java:newest) fail "$name" "$at Primitive types in patterns is a preview feature of JDK 27, you should select your language version accordingly" ;;
  Quote.java:*) fail "$name" "LexException: Lexical error in file '$name' at line 2, column 7: 10, after : is a preview feature of JDK 21, you" ;;
  Stop.java:newest) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Stop.java:*) echo "no such level" >&2; exit 1 ;;
  Deep.java:*) crash=java.lang.StackOverflowError ;;
  Killed.java:*) kill -9 $$ ;;
  Cut.java:*) crash="java.lang.NoClassDefFoundError: java/sql/Date" cut=1 ;;
  Early.java:*) echo 'Exception in thread "main" java.lang.UnsupportedClassVersionError: net/sourceforge/pmd/cli/PmdCli' >&2; exit 1 ;;
  Gone.java:*) crash="java.lang.NoClassDefFoundError: java/sql/Date" ;;
  Slow.java:*) sleep 600 ;;
  Wait.java:newest) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Wait.java:*) sleep 600 ;;
  Late.java:newest) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Late.java:*) crash=java.lang.StackOverflowError ;;
  Rules.java:*) fail "$name" "IllegalStateException: a rule broke"; fail "$name" "IllegalStateException: a rule broke" ;;
  Loop.java:newest) fail "$name" "$at Since Java 1.5, 'enum' is reserved and cannot be used as an identifier" ;;
  Loop.java:*) fail "$name" "ParseException: Parse exception in file '$name' at line 9, column 9: Foreach loops are a feature of Java 1.5, you should select your language version accordingly" ;;
  Half.java:newest) fail "$name" "$at Since Java 10, 'var' is reserved and cannot be used as a type name" ;;
  Half.java:*) fail "$name" "ParseException: Parse exception in file '$name' at line 9, column 9: Encountered <EOF>." ;;
  Bad.java:*) fail "$name" "$at Encountered <EOF>.\\nWas expecting:\\n    }" ;;
  *) files="$files${files:+,}{\"filename\":\"$name\",\"violations\":[{\"beginline\":1,\"begincolumn\":1,\"endline\":1,\"endcolumn\":2,\"description\":\"Seen at $level\",\"rule\":\"Seen\",\"priority\":3}]}" ;;
  esac
done
if [ -n "$crash" ]; then
  files=
  echo "Exception in thread \"main\" $crash" >&2
fi
[ -n "$cut" ] && printf '{"files":[{"filename":"A.java","viol' && exit 1
printf '{"files":[%s],"processingErrors":[%s],"configurationErrors":[]}' "$files" "$errors"
"#;

    fn scripted(names: &[&str]) -> (Run, Vec<String>) {
        scripted_in(&tempfile::tempdir().unwrap(), names, &[])
    }

    fn scripted_in(
        dir: &tempfile::TempDir,
        names: &[&str],
        extra: &[(&str, &str)],
    ) -> (Run, Vec<String>) {
        let mut files: Vec<(&str, &str)> =
            names.iter().map(|name| (*name, "class A {}\n")).collect();
        files.push(("pmd.xml", OWN_RULE));
        files.extend(extra);
        write(dir.path(), &files);
        let tools = tempfile::tempdir().unwrap();
        let java = tools.path().join("java");
        std::fs::write(&java, JAVA).unwrap();
        std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = tools.path().join("runs.log");
        let run = lint(
            dir.path(),
            &["."],
            &[("RASP_JAVA", &java), ("RASP_PMD", &java), ("LOG", &log)],
        );
        let runs = std::fs::read_to_string(log).unwrap();
        (run, runs.lines().map(str::to_owned).collect())
    }

    fn seen(run: &Run, path: &str) -> Vec<String> {
        run.found(path)
            .into_iter()
            .map(|(.., message)| message)
            .collect()
    }

    #[test]
    fn only_the_files_that_need_another_level_run_again() {
        let (run, runs) = scripted(&["Good.java", "Next.java", "Old.java", "Var.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(seen(&run, "Next.java"), ["Seen at java-27-preview"]);
        assert_eq!(seen(&run, "Var.java"), ["Seen at java-9"]);
        assert_eq!(seen(&run, "Old.java"), ["Seen at java-1.3"]);
        assert!(run.unchecked().is_empty(), "{}", run.report);
        assert_eq!(run.report["summary"]["complete"], true);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert_eq!(
            runs,
            [
                "newest Good.java Next.java Old.java Var.java",
                "java-27-preview Next.java",
                "java-9 Var.java",
                "java-1.4 Old.java",
                "java-1.3 Old.java",
            ]
        );
    }

    #[test]
    fn one_run_is_enough_when_no_file_needs_another_level() {
        let (run, runs) = scripted(&["Bad.java", "Good.java"]);
        assert_eq!(runs, ["newest Bad.java Good.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(
            run.unchecked(),
            ["pmd could not lint Bad.java: 2:7: Encountered <EOF>."]
        );
    }

    #[test]
    fn words_quoted_from_the_source_start_no_other_run() {
        let (run, runs) = scripted(&["Good.java", "Quote.java"]);
        assert_eq!(runs, ["newest Good.java Quote.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(run.unchecked().len(), 1, "{}", run.report);
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }

    #[test]
    fn a_second_run_that_fails_keeps_every_finding_of_the_first() {
        let (run, runs) = scripted(&["Good.java", "Stop.java"]);
        assert_eq!(runs, ["newest Good.java Stop.java", "java-9 Stop.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(
            run.unchecked(),
            [
                "pmd could not lint Stop.java: 2:7: Since Java 10, 'var' is reserved and cannot be used as a type name; the second run ended with pmd failed: no such level"
            ]
        );
        assert_eq!(run.found("Stop.java").len(), 1, "{}", run.report);
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }

    #[test]
    fn a_crash_beside_a_broken_file_hides_no_other_file() {
        let (run, _) = scripted(&["Bad.java", "Deep.java", "Good.java", "Var.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(seen(&run, "Var.java"), ["Seen at java-9"]);
        assert_eq!(
            run.unchecked(),
            [
                "pmd could not lint Bad.java: 2:7: Encountered <EOF>.",
                "pmd could not lint Deep.java: java ran into java.lang.StackOverflowError",
            ]
        );
        assert_eq!(run.found("Deep.java").len(), 1, "{}", run.report);
    }

    #[test]
    fn a_file_that_kills_pmd_hides_no_other_file() {
        let (run, _) = scripted(&["A.java", "Killed.java", "Z.java"]);
        for name in ["A.java", "Z.java"] {
            assert!(run.found(name).iter().any(|found| found.0 == "pmd/Seen"));
        }
        assert_eq!(
            run.unchecked(),
            ["pmd could not lint Killed.java: java ran into a signal that ended it early"]
        );
        assert_eq!(run.report["summary"]["complete"], false);
    }

    #[test]
    fn any_error_that_ends_pmd_leaves_out_only_its_own_file() {
        let (run, _) = scripted(&["A.java", "Bad.java", "Cut.java", "Gone.java", "Z.java"]);
        assert_eq!(seen(&run, "A.java"), ["Seen at newest"]);
        assert_eq!(seen(&run, "Z.java"), ["Seen at newest"]);
        assert_eq!(
            run.unchecked(),
            [
                "pmd could not lint Bad.java: 2:7: Encountered <EOF>.",
                "pmd could not lint Cut.java: java ran into java.lang.NoClassDefFoundError: java/sql/Date",
                "pmd could not lint Gone.java: java ran into java.lang.NoClassDefFoundError: java/sql/Date",
            ]
        );
        assert_eq!(run.report["summary"]["complete"], false);
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }

    #[test]
    fn a_java_that_cannot_start_pmd_is_tried_once() {
        let (run, runs) = scripted(&["A.java", "Early.java", "Z.java"]);
        assert_eq!(runs, ["newest A.java Early.java Z.java"]);
        assert_eq!(run.unchecked().len(), 1, "{}", run.report);
        assert_eq!(run.report["summary"]["complete"], false);
    }

    #[test]
    fn a_crash_in_a_second_run_leaves_out_only_its_own_file() {
        let (run, _) = scripted(&["Good.java", "Late.java", "Var.java"]);
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(seen(&run, "Var.java"), ["Seen at java-9"]);
        assert_eq!(
            run.unchecked(),
            ["pmd could not lint Late.java: java ran into java.lang.StackOverflowError"]
        );
        assert_eq!(run.found("Late.java").len(), 1, "{}", run.report);
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }

    #[test]
    fn a_file_that_takes_too_long_in_either_run_is_named_with_the_limit() {
        let within = |limit| {
            let dir = tempfile::tempdir().unwrap();
            let config = format!("[limits]\ntimeout = {limit}\n[lint.java]\nengine = \"pmd\"\n");
            let names = ["Good.java", "Slow.java", "Wait.java"];
            scripted_in(&dir, &names, &[("rasp.toml", &config)]).0
        };
        let (limit, run) = time_limit::enough(4, within, |run, _| {
            seen(run, "Good.java").is_empty() || run.unchecked().len() > 2
        });
        assert_eq!(seen(&run, "Good.java"), ["Seen at newest"]);
        assert_eq!(
            run.unchecked(),
            [
                format!("pmd could not lint Slow.java: java timed out after {limit}s"),
                format!("pmd could not lint Wait.java: java timed out after {limit}s"),
            ]
        );
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }

    #[test]
    fn a_file_that_fails_twice_for_one_reason_is_named_once() {
        let (run, _) = scripted(&["Rules.java"]);
        assert_eq!(
            run.unchecked(),
            ["pmd could not lint Rules.java: IllegalStateException: a rule broke"]
        );
        assert_eq!(run.found("Rules.java").len(), 1, "{}", run.report);
    }

    #[test]
    fn the_reason_that_can_be_acted_on_is_the_one_shown() {
        let (run, _) = scripted(&["Half.java", "Loop.java"]);
        assert_eq!(
            run.unchecked(),
            [
                "pmd could not lint Half.java: 9:9: Encountered <EOF>.",
                "pmd could not lint Loop.java: 2:7: Since Java 1.5, 'enum' is reserved and cannot be used as an identifier",
            ]
        );
    }

    #[test]
    fn a_file_that_no_level_reads_is_named_once_and_ends() {
        let (run, runs) = scripted(&["Good.java", "Mixed.java"]);
        assert_eq!(
            runs,
            [
                "newest Good.java Mixed.java",
                "java-27-preview Mixed.java",
                "java-9 Mixed.java",
            ]
        );
        assert_eq!(run.unchecked().len(), 1, "{}", run.report);
        assert_eq!(run.report["summary"]["complete"], false);
        assert_eq!(run.found("Mixed.java").len(), 1);
        assert_ne!(run.code, Some(0), "{}", run.stderr);
    }
}

fn parity(var: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(var) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{var} must point at the official tool in CI"
    );
    None
}

const FIELD: &str = "class Old {\n    static class var {}\n    var held = new var();\n    void f() {\n        String spare = \"é\";\n    }\n}\n";

#[test]
fn pmd_checks_valid_java_of_every_level() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let windows = FIELD.replace('\n', "\r\n");
    let marked = format!("\u{feff}{FIELD}");
    let new = "class New {\n    int f(Object o) {\n        return switch (o) {\n            case int i when i > 3 -> i;\n            case String _ -> 1;\n            default -> 0;\n        };\n    }\n    void g() {\n        String spare = \"\"\"\n            é\n            \"\"\";\n    }\n}\n";
    let sealed = "sealed interface Shape permits Dot {}\n\nrecord Dot(int x) implements Shape {\n    void g() {\n        int spare = 1;\n    }\n}\n";
    let older = "class Older {\n    void f(java.util.Enumeration enum) {\n        String spare = \"x\";\n        while (enum.hasMoreElements()) {\n            Object next = enum.nextElement();\n        }\n    }\n}\n";
    let statement = "class Statement {\n    void f(java.util.Enumeration enum) {\n        String wide = \"😀\"; enum\n            .nextElement();\n        String spare = \"x\";\n    }\n}\n";
    let array = "class Array {\n    static class var {}\n    var[] held;\n    void f(java.util.List<var[]> all) {\n        for (var[] each : all) {}\n        String spare = \"x\";\n    }\n}\n";
    let local = "class Local {\n    void f() {\n        java.util.Enumeration enum = null;\n        while (enum.hasMoreElements()) {\n            String spare = \"x\";\n        }\n    }\n}\n";
    let record = "class Record {\n    static class record {}\n    void f() {\n        record spare = null;\n    }\n}\n";
    write(
        dir.path(),
        &[
            ("Record.java", record),
            (
                "Slip.java",
                "class Slip {\n    <T> void a() { record L<T>(T t) {} }\n    void f(Object record) {\n        use(record x);\n    }\n}\n",
            ),
            ("Statement.java", statement),
            ("Array.java", array),
            ("Local.java", local),
            (
                "Escape.java",
                "class Escape {\n    void f() {\n        \\u0069nt spare = 1;\n    }\n}\n",
            ),
            ("lf/Old.java", FIELD),
            ("cr lf/Old.java", &windows),
            ("bom/Old.java", &marked),
            ("open/Old.java", FIELD.trim_end()),
            ("New.java", new),
            ("Shape.java", sealed),
            ("Older.java", older),
            ("Empty.java", ""),
            ("Bad.java", "class Bad {\n    int x = ;\n}\n"),
            (
                "Quote.java",
                "class Quote { String s = \"is a preview feature of JDK 21; }\n",
            ),
        ],
    );
    let own = "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>Own</description><rule ref=\"rulesets/java/quickstart.xml\"/><rule name=\"Own\" language=\"java\" message=\"Own\" class=\"net.sourceforge.pmd.lang.rule.xpath.XPathRule\"><properties><property name=\"xpath\"><value>//DoStatement</value></property></properties></rule></ruleset>\n";
    for is_built_in in [true, false] {
        if !is_built_in {
            write(dir.path(), &[("pmd.xml", own)]);
        }
        let run = lint(dir.path(), &["."], &[("RASP_JAVA", &java)]);
        for (path, line) in [
            ("lf/Old.java", 5),
            ("cr lf/Old.java", 5),
            ("bom/Old.java", 5),
            ("open/Old.java", 5),
            ("New.java", 10),
            ("Shape.java", 5),
            ("Older.java", 3),
            ("Statement.java", 5),
            ("Array.java", 6),
            ("Local.java", 5),
            ("Escape.java", 3),
            ("Record.java", 4),
        ] {
            let found = run.found(path);
            assert!(
                found
                    .iter()
                    .any(|(rule, at, ..)| rule == "pmd/UnusedLocalVariable" && *at == line),
                "{path}: {found:?}\n{}",
                run.report
            );
        }
        let unchecked = run.unchecked();
        assert_eq!(unchecked.len(), 3, "{}", run.report);
        assert!(unchecked[0].starts_with("pmd could not lint Bad.java: 2:13: "));
        assert!(unchecked[1].starts_with("pmd could not lint Quote.java: "));
        assert!(
            unchecked[2].starts_with("pmd could not lint Slip.java: 4:20: "),
            "{unchecked:?}"
        );
        assert_eq!(run.report["summary"]["complete"], false);
        assert_eq!(run.code, Some(2), "{}", run.stderr);
        if is_built_in {
            continue;
        }
        assert_eq!(
            unchecked[0],
            "pmd could not lint Bad.java: 2:13: Encountered \";\"."
        );
        let bad = run.found("Bad.java");
        assert_eq!(
            bad,
            [(
                "pmd/processing-error".to_owned(),
                2,
                13,
                "PMD could not finish this file: Encountered \";\".".to_owned()
            )]
        );
    }
}

#[test]
fn a_named_java_file_that_pmd_cannot_read_exits_2() {
    let Some(java) = parity("RASP_PARITY_JAVA") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("Bad.java", "class Bad {\n")]);
    let run = lint(dir.path(), &["Bad.java"], &[("RASP_JAVA", &java)]);
    assert_eq!(run.code, Some(2), "{}", run.stderr);
    assert!(
        run.stderr.contains("pmd could not lint Bad.java: "),
        "{}",
        run.stderr
    );
}
