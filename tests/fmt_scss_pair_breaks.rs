#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MAPS: &str = r#"$tokens: (
  one: fn("a long argument here", "another long argument here", $and-one-more-of-them),
  two: one-long-word another-long-word a-third-long-word a-fourth-long-word a-fifth-long-word,
  three: math.div($first-long-name-of-a-variable, 2) + math.div($second-long-name-of-it, 2),
  four: "a string that is so long that it does not fit on the line at all, not even on its own line",
  a-key-that-is-already-quite-long-on-its-own-line: $a-variable-with-a-name-that-is-long,
  five: #{fn("a long argument here", "another long argument here", $and-one-more-of-them)},
  // a note
  six: 6,
  seven: (one: fn("a long argument here", "another long argument here", $and-one-more), two: 2),
);
"#;

const ARGUMENTS: &str = r#".a {
  @include make($first: fn("a long argument here", "another long argument here", $more-of-them));
  width: make($first: one-long-word another-long-word a-third-long-word a-fourth-long-word, $b: 1);
}

@function make($first: fn("a long argument here", "another long argument here", $more-of-them), $b: 1) {
  @return $first;
}

@mixin other(
  // a note
  $first-parameter-with-a-long-name-of-its-own: $a-default-with-a-name-that-is-also-long,
  $second: 2,
  $third
) {
  width: $first;
}
"#;

const CONFIG: &str = r#"@use "a" with (
  $b: fn("a long argument here", "another long argument here", $and-one-more-of-them),
  $a-variable-with-a-name-that-is-already-long: $another-variable-with-a-name-that-is-long,
  $d: one-long-word another-long-word a-third-long-word a-fourth-long-word a-fifth-long-word,
  $a: (b: 1),
  $e: 1
);
"#;

fn prettier() -> PathBuf {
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

fn format_stdin(program: &Path, prefix: &[&str], name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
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

fn assert_matches_prettier(name: &str, text: &str) {
    let prettier = prettier();
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier, &[], name, text);
    assert_eq!(
        expected.status.code(),
        Some(0),
        "prettier refused {name}: {}",
        String::from_utf8_lossy(&expected.stderr)
    );
    let actual = format_stdin(&rasp, &["fmt"], name, text);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "rasp refused {name}: {}",
        String::from_utf8_lossy(&actual.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&actual.stdout),
        String::from_utf8_lossy(&expected.stdout)
    );
}

#[test]
fn a_map_value_breaks_after_the_colon_only_when_its_start_does_not_fit() {
    assert_matches_prettier("maps.scss", MAPS);
}

#[test]
fn named_arguments_and_defaults_break_like_map_values() {
    assert_matches_prettier("arguments.scss", ARGUMENTS);
}

#[test]
fn module_settings_break_like_map_values() {
    assert_matches_prettier("config.scss", CONFIG);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [
        ("maps.scss", MAPS),
        ("arguments.scss", ARGUMENTS),
        ("config.scss", CONFIG),
    ] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
