#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MAPS: &str = "a {
  @include p(height, $replace: (height: $height));
  @include t.p($a, $replace: (height: $height, width: $width), $b: 2);
  @include p($a: 1, $replace: (height: $height));
  @include p($a, $x: (b: (c, d), e: (f: g)));
  @include p($a, $x: (b: c)) {
    c: d;
  }
  b: p(height, $replace: (height: $height));
  b: p($replace: (height: $height));
  $x: p(height, $replace: (height: $height));
}
@include foo.bar($a, $config: (aaaaaaaaaaaaaaaaaa: bbbbbbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccccc: ddddddddddddddddddddd, ee: ff));
@include foo.bar($a, $config: (
  // one
  a: b,

  // two
  ccc: map.get($a, b),
  ee: ff, // three
));
";

const SOURCE: &str = r#"$a: rgba($color: #000000, $alpha: 0);
$b: rgba($color: #000000, $alpha: 0) !default;
$c: map.get($map: $m, $key: "a");
$d: f($x: 1, $l..., $m...);
$e: f($x: (a: b));
$f: f($x: 1,

  $y: 2);
$h: g(1, f($x: 1));
$i: 1px solid rgba($color: red, $alpha: 0);
$j: f($x: 1 /* y */);
$k: f($x: 1 // y
);
$l: if($condition: $x, $if-true: 1, $if-false: 2);
$m: f($y, $x: 1);
$n: f($x: 1) + 2;

a {
  $o: f($x: 1) !global;
  b: rgba($color: red, $alpha: 0);
  d: f($x: 1,

    $y: 2);
  --c: #{f($x: 1)};
}

@include f($x: 1);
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
fn a_variable_set_by_a_call_with_keyword_arguments_prints_one_per_line() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn a_map_after_an_unnamed_argument_stays_on_one_line_when_it_fits() {
    assert_matches_prettier("input.scss", MAPS);
}
