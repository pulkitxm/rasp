#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const VALUES: &str = "@mixin make($first) {
  @if $first {
    box-shadow: 0 0 0 $first-value-with-a-long-name rgba($second-value-with-a-long-name, 0.5);
    width: calc($first-value-with-a-long-name * 2 + $second-value-with-a-long-name - $third * 3);
    $sum: $first-value-with-a-long-name + $second-value-with-a-long-name + $third-value * 2;
    margin: 0 $first;

    @media print {
      box-shadow: 0 0 0 $first-value-with-a-long-name rgba($second-value-with-a-long-name, 0.5);
    }
  } @else {
    .a {
      margin: $first-value-with-a-long-name $second-value-with-a-long-name $third-value 0 0;
    }
  }

  @each $name in $names {
    margin: $first-value-with-a-long-name $second-value-with-a-long-name $third-value 0 0 0;
  }

  margin: $first-value-with-a-long-name $second-value-with-a-long-name $third-value 0 0 0 0;
}
";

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
fn a_long_value_in_a_control_directive_breaks_at_every_space() {
    assert_matches_prettier("values.scss", VALUES);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [("values.scss", VALUES)] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
