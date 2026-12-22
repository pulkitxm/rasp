use std::path::Path;
use std::process::{Command, Output, Stdio};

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

fn command(dir: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(arguments)
        .current_dir(dir)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_SHFMT")
        .env_remove("RASP_SHELLCHECK")
        .stdin(Stdio::null());
    command
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const FORMATTER: &str =
    "warning: RASP_SHFMT has no effect, because rasp formats and lints shell scripts itself";
const LINTER: &str =
    "warning: RASP_SHELLCHECK has no effect, because rasp formats and lints shell scripts itself";

#[test]
fn a_variable_for_a_tool_that_is_built_in_is_named_once() {
    let dir = project(&[
        ("a.sh", "#!/bin/sh\necho  a\n"),
        ("b.sh", "#!/bin/sh\necho  b\n"),
    ]);
    let run = |arguments: &[&str]| {
        let output = command(dir.path(), arguments)
            .env("RASP_SHFMT", "/missing/shfmt")
            .env("RASP_SHELLCHECK", "/missing/shellcheck")
            .output()
            .unwrap();
        errors(&output)
    };
    let formatted = run(&["fmt", "--check"]);
    assert_eq!(formatted.matches(FORMATTER).count(), 1, "{formatted}");
    assert!(!formatted.contains(LINTER), "{formatted}");
    let linted = run(&["lint"]);
    assert_eq!(linted.matches(LINTER).count(), 1, "{linted}");
    assert!(!linted.contains(FORMATTER), "{linted}");
}

#[test]
fn a_variable_for_a_tool_that_is_built_in_is_not_named_without_scripts() {
    let dir = project(&[("a.json", "{}\n")]);
    for arguments in [&["fmt", "--check"][..], &["lint"]] {
        let output = command(dir.path(), arguments)
            .env("RASP_SHFMT", "/missing/shfmt")
            .env("RASP_SHELLCHECK", "/missing/shellcheck")
            .output()
            .unwrap();
        assert!(!errors(&output).contains("has no effect"), "{output:?}");
    }
}

#[test]
fn the_variable_for_actionlint_does_not_change_other_commands() {
    let dir = project(&[("a.sh", "#!/bin/sh\necho a\n")]);
    let output = command(dir.path(), &["--version"])
        .env("RASP_AS_SHELLCHECK", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).starts_with("rasp "),
        "{output:?}"
    );
}

#[test]
fn lint_fix_leaves_what_could_change_a_script() {
    for script in [
        "#!/bin/bash\ncd ${DIR:-~/Library} || exit\n",
        "#!/bin/bash\necho ${OPT:-'a b'}\n",
        "#!/bin/bash\na='('\n[ x$a = xfoo -o y = y ]\n",
        "#!/bin/bash\n[ y ] | echo piped\n",
        "#!/bin/bash\r\ncd ${DIR:-~/Library} || exit\r\n",
    ] {
        let dir = project(&[("a b.sh", script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a b.sh")).unwrap();
        assert_eq!(after, script, "{output:?}");
    }
}

#[test]
fn lint_fix_edits_the_right_place_behind_a_byte_order_mark() {
    for returns in ["\n", "\r\n"] {
        let script = "\u{feff}#!/bin/bash\necho \"é `date`\"\n".replace('\n', returns);
        let dir = project(&[("a.sh", &script)]);
        let output = command(dir.path(), &["lint", "--fix"]).output().unwrap();
        let after = std::fs::read_to_string(dir.path().join("a.sh")).unwrap();
        assert_eq!(after, script.replace("`date`", "$(date)"), "{output:?}");
    }
}

#[test]
fn a_long_line_with_many_findings_takes_linear_time() {
    let line = format!("a=({})\n", "$b ".repeat(20_000));
    let dir = project(&[(
        "a.sh",
        &format!("#!/bin/bash\nb=$1\n{line}echo \"${{a[@]}}\"\n"),
    )]);
    let started = std::time::Instant::now();
    let output = command(dir.path(), &["lint", "--format", "json"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.matches("shellcheck/SC2206").count() >= 20_000);
    assert!(text.len() < 20_000 * 1_000, "{}", text.len());
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}
