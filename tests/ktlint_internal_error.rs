#![cfg(unix)]

use std::path::Path;
use std::process::Command;

const FAILS_INSIDE_A_RULE: &str = r#"#!/bin/sh
for option in "$@"; do
  case "$option" in --reporter=json,output=*) report=${option#--reporter=json,output=} ;; esac
done
[ -n "$report" ] || exit 0
printf '[{"file":"A.kt","errors":[{"line":3,"column":5,"message":"Internal Error in A.kt\\nRuleException: in /cache/A.kt\\n\\tat rule.Indent.visit(Indent.kt:7)","rule":""}]}]' > "$report"
exit 1
"#;

const FORGETS_WHY_A_RULE_FAILED: &str = r#"#!/bin/sh
why=
for option in "$@"; do
  case "$option" in
    --reporter=json,output=*) report=${option#--reporter=json,output=} ;;
    -XX:-OmitStackTraceInFastThrow) why=': no indent' ;;
  esac
done
[ -n "$report" ] || exit 0
printf '[{"file":"A.kt","errors":[{"line":3,"column":5,"message":"Internal Error in A.kt\\nCaused by: NullPointerException%s","rule":""}]}]' "$why" > "$report"
exit 1
"#;

fn run(root: &Path, tools: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_JAVA", tools.join("java"))
        .env("RASP_KTLINT", tools.join("ktlint"))
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_ne!(output.status.code(), Some(0), "{output:?}");
    String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
}

fn told_with(java_script: &str, look: impl Fn(&str)) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let tools = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(&dir.path().join("A.kt"), "class A\n");
    write(&tools.path().join("ktlint"), "");
    let java = tools.path().join("java");
    let script = tools.path().join("java.sh");
    write(&script, java_script);
    let installed = Command::new("install")
        .args(["-m", "755"])
        .args([&script, &java])
        .status();
    assert!(installed.is_ok_and(|status| status.success()));
    for args in [
        &["lint", "--output-format", "json", "."][..],
        &["fmt", "--check", "--output-format", "json", "."],
    ] {
        look(&run(dir.path(), tools.path(), args));
    }
}

#[test]
fn an_error_inside_a_ktlint_rule_is_told_without_its_stack_trace() {
    told_with(FAILS_INSIDE_A_RULE, |told| {
        assert!(told.contains("Internal Error in A.kt"), "{told}");
        assert!(
            !told.contains("RuleException") && !told.contains("Indent.kt"),
            "{told}"
        );
    });
}

#[test]
fn java_never_leaves_out_why_a_rule_failed() {
    told_with(FORGETS_WHY_A_RULE_FAILED, |told| {
        assert!(told.contains("NullPointerException: no indent"), "{told}");
    });
}
