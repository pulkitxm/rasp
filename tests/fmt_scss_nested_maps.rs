#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ARGS: &str = r#".a {
  width: fn((one: 1));
  width: fn($one: (two: 2));
  width: fn(1, $one: (two: 2));
  width: fn(("n" + $k: 1));
  width: fn((#{$k}: 1));
  width: fn((-$k: 1));
  width: fn(($k/2: 1));
  width: fn((one: (1, 2) + 3));
  width: fn(("n" + $k: (1, 2), one: (two: 2)));
  @include a(1, $one: (two: 2));
  @include a($one: (two: 2));
  @include a((-1: (1, 2)));
}
"#;

const OTHER: &str = r##"@mixin a($one: (two: 2), $three: (1, 2)) {
  width: 1;
}

@mixin b($one, $three: (1, 2), $four: (one: 1)) {
  width: 1;
}

@function c($key, $value) {
  $map: map.merge($map, ("n" + $key: (-$value)));
  $map: map.merge($map, (#{$key}: $value));
  $map: map.merge($map, ($key: $value));
  $map: map.merge($map, ("#{$key}-n": $value));
  @return map.merge($map, ("n" + $key: $value));
}

@function d() {
  @return (one: (1, 2), two: (three: 3), four: 4);
}

@function e() {
  @return (one: 1, two: 2);
}
"##;

const DECLARATIONS: &str = r#"$a: ("n" + $k: (1, 2));
$a: (one: (1, 2), two: (three: 3));
$a: ("n" + $k: 1, one: (two: 2));
$a: (one two: 1);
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
fn a_map_argument_breaks_only_when_its_first_key_is_one_part() {
    assert_matches_prettier("args.scss", ARGS);
}

#[test]
fn nested_maps_break_in_parameters_and_at_rules() {
    assert_matches_prettier("other.scss", OTHER);
}

#[test]
fn a_variable_with_a_computed_first_key_stays_on_one_line() {
    assert_matches_prettier("declarations.scss", DECLARATIONS);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [
        ("args.scss", ARGS),
        ("other.scss", OTHER),
        ("declarations.scss", DECLARATIONS),
    ] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
