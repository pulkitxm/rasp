#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CSS: &str = "a {
  grid-row: 1/span 2;
  grid-column: span 2/span 3;
  grid-area: 1/span 2/3/span 4;
  grid-area: a/b/c/d;
  grid-row: 1/3;
  grid-row: var(--a)/span 2;
  grid-row: 1/var(--b);
  grid-template: 1fr/auto;
  grid-template: [a] 1fr/[b] 2fr;
  aspect-ratio: 16/9;
  background: 0 0/cover;
  background: center/cover;
  font: 12px/normal a;
  font: var(--b)/var(--a) a;
  color: rgb(1 2 3/var(--a));
  color: rgb(1 2 3/50%);
  x: 1/a/3;
  x: a/1/b;
  x: 1/#000;
  --x: 1/span 2;
  --x: var(--a)/var(--b);
}
";

const SCSS: &str = "$a: 1px/$b $c;
$a: $b/2;
$a: $b/$c;
$a: fn($b)/2;
$a: (a: 1/$b);
a {
  margin: -$a/$b;
  margin: 1/$a/2/$b;
  grid-row: $a/span 2;
  width: percentage(1/$b);
  width: 2/map.get($a, b);
}
";

const LESS: &str = "@a: @b/2;
@a: (@b/@c);
a {
  margin: -@a/2;
  margin: (@a*2/3);
  margin: (@a + @b)/2;
  margin: ((@a + @b)/@c);
  font: 12px/@b c;
  grid-row: 1/span @a;
  width: percentage(@a/@b);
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
fn a_glued_slash_beside_a_word_gets_spaces() {
    assert_matches_prettier("slash.css", CSS);
    assert_matches_prettier("slash.scss", CSS);
    assert_matches_prettier("slash.less", CSS);
}

#[test]
fn a_glued_slash_beside_a_variable_gets_spaces_where_it_is_an_operator() {
    assert_matches_prettier("variables.scss", SCSS);
    assert_matches_prettier("variables.less", LESS);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for (name, text) in [
        ("slash.css", CSS),
        ("slash.scss", CSS),
        ("slash.less", CSS),
        ("variables.scss", SCSS),
        ("variables.less", LESS),
    ] {
        let once = format_stdin(&rasp, &["fmt"], name, text).stdout;
        let once = String::from_utf8_lossy(&once);
        let twice = format_stdin(&rasp, &["fmt"], name, &once).stdout;
        assert_eq!(String::from_utf8_lossy(&twice), once);
    }
}
