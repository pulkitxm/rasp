use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(command: &mut Command, text: &str, code: i32) -> String {
    let mut child = command
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{text}\n{said}");
    assert_eq!(
        said.contains("holds code that does not parse"),
        code == 2,
        "{text}\n{said}"
    );
    String::from_utf8(output.stdout).unwrap()
}

fn format(program: &Path, args: &[&str], config: &str, text: &str, code: i32) -> String {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join(".prettierrc"), config).unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    run(
        Command::new(program)
            .args(args)
            .args(["--stdin-filepath", "a.svelte"])
            .current_dir(project.path()),
        text,
        code,
    )
}

pub(crate) fn rasp_ends(code: i32, config: &str, text: &str) -> String {
    let program = Path::new(env!("CARGO_BIN_EXE_rasp"));
    format(program, &["fmt"], config, text, code)
}

pub(crate) fn rasp(config: &str, text: &str) -> String {
    rasp_ends(0, config, text)
}

pub(crate) fn check(config: &str, source: &str, expected: &str) {
    assert_eq!(rasp(config, source), expected);
    assert_eq!(rasp(config, expected), expected, "second run");
}

pub(crate) fn check_with_prettier(config: &str, source: &str, expected: &str) {
    check(config, source, expected);
    let tools = ["RASP_PARITY_PRETTIER", "RASP_PARITY_PRETTIER_SVELTE"].map(std::env::var_os);
    let [Some(prettier), Some(plugin)] = tools else {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_PRETTIER and RASP_PARITY_PRETTIER_SVELTE must be set in CI"
        );
        return;
    };
    let plugin = plugin.into_string().unwrap();
    let official = format(prettier.as_ref(), &["--plugin", &plugin], config, source, 0);
    assert_eq!(official, expected, "prettier");
}
