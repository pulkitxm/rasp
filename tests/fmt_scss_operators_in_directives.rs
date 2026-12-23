#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SOURCE: &str = r#"@each $name, $value in $list {
  .a {
    transition: background-color $duration-of-transition $ease-of-transition, border-color $duration $ease;
    padding: calc($spacing-vertical-large + $border-width-large) calc($spacing-horizontal-large + $border-width-large) $spacing;
    margin: $a-very-long-variable-name + $another-very-long-variable-name - $a-third-very-long-variable-name;
    font: $a $b $c;
  }
}
@if $enabled {
  .b {
    grid-template-areas: "header header header" "navigation content aside" "footer footer footer aside";
    @media (min-width: 1px) {
      will-change: aaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccccccc ddd;
    }
    will-change: aaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccccccc ddd;
  }
} @else {
  $value: aaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccccccc ddd;
}
@include mixin {
  will-change: aaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb ccccccccccccccccc ddd;
}
"#;

const OPERATIONS: &str = "@if $orientation == 'landscape' and (index($portraitOnlyDevices, $device) or ($extension == svg and not index($nativeLandscape, $device))) {
  a {
    b: c;
  }
}

@if ($orientation == 'landscape' and $portraitOnlyDevices == 1 or index($portraitOnlyDevices, $device)) {
  a {
    b: c;
  }
}

@if index($portraitOnlyDevices, $device + $offset * 2, $anotherArgument == 1 and $orientation == 2) {
  a {
    b: c;
  }
}

@if ($a)==($b) or (($a)==($b)) {
  a {
    b: c;
  }
}

@while ($orientationOfTheDevice + $portraitOnlyDevices * 2 - $anotherArgument) > $aVeryLongMaximum {
  a {
    b: c;
  }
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
fn long_values_inside_control_directives_go_one_per_line() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn operations_break_after_the_words_between_them() {
    assert_matches_prettier("input.scss", OPERATIONS);
}

const OPERANDS: [&str; 12] = [
    "$a", "2", "3px", "f($a)", "\"s\"", "($a)", "#{$a}", "m.$a", "red", "#fff", "-$a", "-2",
];

fn operations() -> String {
    let mut lines = Vec::new();
    for operator in ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">="] {
        for left in ["$x", "2", "f($x)", "\"t\"", "($x)", "#{$x}"] {
            for right in OPERANDS {
                for (before, after) in [("", ""), (" ", ""), ("", " "), (" ", " ")] {
                    let is_glued = before.is_empty() && after.is_empty();
                    let is_refused =
                        operator == "-" && right.starts_with('m') || operator == "%" && left == "2";
                    let splits_the_call = left == "2"
                        && right.starts_with('f')
                        && matches!(operator, "==" | "<" | "<=");
                    let has_one_space = before.is_empty() != after.is_empty();
                    let differs_from_prettier = match operator {
                        "+" => {
                            (after.is_empty() && right.starts_with("#{"))
                                || (before.is_empty() && left.starts_with("#{"))
                        }
                        "/" => has_one_space,
                        _ => false,
                    };
                    if !differs_from_prettier && !(is_glued && (is_refused || splits_the_call)) {
                        lines.push(format!("    a: {left}{before}{operator}{after}{right};\n"));
                    }
                }
            }
        }
    }
    lines.concat()
}

#[test]
fn an_operator_is_spaced_the_same_inside_and_outside_of_a_directive() {
    let values = operations();
    for (open, close) in [
        (".m {\n  .n {\n", "  }\n}\n"),
        ("@each $k, $v in $m {\n  .n {\n", "  }\n}\n"),
        ("@if $enabled {\n  .n {\n", "  }\n}\n"),
    ] {
        assert_matches_prettier("input.scss", &format!("{open}{values}{close}"));
    }
}

#[test]
fn glued_operators_in_a_directive_block_get_their_spaces() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let source = "@each $k, $v in $m { .m { margin: $v*2 $k+1; } }\n@while $i>0 { .m { width: 10px*$i; } $i: $i*2-1; }\n";
    let expected = "@each $k, $v in $m {\n  .m {\n    margin: $v * 2 $k + 1;\n  }\n}\n@while $i>0 {\n  .m {\n    width: 10px * $i;\n  }\n  $i: $i * 2-1;\n}\n";
    for text in [source, expected] {
        let output = format_stdin(&rasp, &["fmt"], "input.scss", text);
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }
}
