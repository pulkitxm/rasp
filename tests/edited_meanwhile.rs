use std::fmt::Write as _;
use std::fs;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

fn edit_during(name: &str, edit: &str, line: impl Fn(usize) -> String, args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    let rules = r#"{ "rules": { "no-var": "error" } }"#;
    fs::write(dir.path().join(".oxlintrc.json"), rules).unwrap();
    fs::write(dir.path().join("ruff.toml"), "lint.select = [\"F401\"]\n").unwrap();
    let path = dir.path().join(name);
    let mut text = String::new();
    for index in 0..20_000 {
        writeln!(text, "{}", line(index)).unwrap();
    }
    for wait in [150, 400, 800, 1600] {
        fs::write(&path, &text).unwrap();
        let run = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(dir.path())
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        sleep(Duration::from_millis(wait));
        let other = dir.path().join("other");
        fs::write(&other, edit).unwrap();
        fs::rename(&other, &path).unwrap();
        let output = run.wait_with_output().unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            edit,
            "{args:?} after {wait} ms: {said}"
        );
        assert!(
            output.status.success() || said.contains("changed while rasp was running"),
            "{args:?} after {wait} ms: {said}"
        );
    }
}

#[test]
fn an_edit_of_a_python_file_survives_a_format_run() {
    let line = |index| format!("x{index} = {{ 'a':{index} }}");
    edit_during("big.py", "mine = 1\n", line, &["fmt", "."]);
}

#[test]
fn an_edit_of_a_python_file_survives_the_fixes_of_the_linter() {
    let line = |index| format!("import mod{index}");
    edit_during("big.py", "mine = 1\n", line, &["lint", "--fix", "."]);
}

#[test]
fn an_edit_of_a_script_survives_the_fixes_of_the_linter() {
    let line = |index| match index {
        19_999 => "var last = 1; export { last };".to_owned(),
        _ => format!("export const x{index} = {{ a: [{index}], b: () => x0 }};"),
    };
    edit_during(
        "big.js",
        "export const mine = 1;\n",
        line,
        &["lint", "--fix", "."],
    );
}
