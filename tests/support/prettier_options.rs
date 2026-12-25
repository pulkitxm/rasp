use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub(crate) fn prettier() -> PathBuf {
    if let Some(path) = std::env::var_os("RASP_PARITY_PRETTIER") {
        return PathBuf::from(path);
    }
    let names: &[&str] = if cfg!(windows) {
        &["prettier.cmd", "prettier.exe"]
    } else {
        &["prettier"]
    };
    std::env::var_os("PATH")
        .map_or_default(|paths| {
            std::env::split_paths(&paths)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("prettier must be installed to run the parity tests"))
}

pub(crate) fn run(
    program: &Path,
    prefix: &[&str],
    options: &str,
    name: &str,
    text: &str,
) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join(".prettierrc"), options).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", name])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

pub(crate) fn format_stdin(
    program: &Path,
    prefix: &[&str],
    options: &str,
    name: &str,
    text: &str,
) -> String {
    let output = run(program, prefix, options, name, text);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} refused {name}: {}",
        program.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub(crate) fn assert_same(options: &str, name: &str, text: &str) {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier(), &[], options, name, text);
    let actual = format_stdin(rasp, &["fmt"], options, name, text);
    assert_eq!(actual, expected, "{name} with {options}");
    let again = format_stdin(rasp, &["fmt"], options, name, &actual);
    assert_eq!(
        again, actual,
        "{name} with {options} changes on a second run"
    );
}

pub(crate) fn assert_matches_prettier(name: &str, text: &str) {
    for options in [
        r#"{"endOfLine":"auto"}"#,
        r#"{"endOfLine":"auto","printWidth":40,"semi":false}"#,
    ] {
        assert_same(options, name, text);
        assert_same(options, name, &text.replace('\n', "\r\n"));
        assert_same(options, name, &format!("\u{feff}{}", text.trim_end()));
    }
}

pub(crate) fn assert_formats_to(name: &str, text: &str, expected: &str) {
    let options = r#"{"endOfLine":"auto"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [text, expected] {
        assert_eq!(
            format_stdin(rasp, &["fmt"], options, name, source),
            expected,
            "{name}"
        );
    }
    assert_ne!(
        format_stdin(&prettier(), &[], options, name, text),
        expected,
        "{name}: Prettier prints this now"
    );
}
