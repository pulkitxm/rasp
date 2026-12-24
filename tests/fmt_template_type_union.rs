#![cfg(feature = "js")]

#[path = "support/reference.rs"]
mod reference;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use reference::official;

const CASES: &[&str] = &[
    "type A = `${B | C}`\n",
    "type A = `x${ B | C }y`\n",
    "type A = `${number} ${Label}${'s' | ''}`\n",
    "let x: `${A | B}` = y\nfunction f(a: `${A | B}`) {}\ntype C = Foo<`${A | B}`>\n",
    "type A = `prefix-${\n  | One\n  | Two}`\n",
    "type A = `${AVeryLongTypeNameNumberOne | AVeryLongTypeNameNumberTwo | AVeryLongTypeNameNumberThree | Four}`\n",
    "type A = `${B & C}${keyof D}${E extends F ? G : H}`\n",
];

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

#[test]
fn unions_inside_template_literal_types_print_like_prettier() {
    let Some(prettier) = official("RASP_PARITY_PRETTIER", "prettier") else {
        return;
    };
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    for text in CASES {
        let expected = format_stdin(&prettier, &[], "case.ts", text);
        assert_eq!(
            expected.status.code(),
            Some(0),
            "prettier refused {text}: {}",
            String::from_utf8_lossy(&expected.stderr)
        );
        let actual = format_stdin(&rasp, &["fmt"], "case.ts", text);
        assert_eq!(
            actual.status.code(),
            Some(0),
            "rasp refused {text}: {}",
            String::from_utf8_lossy(&actual.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&actual.stdout),
            String::from_utf8_lossy(&expected.stdout),
            "{text}"
        );
    }
}
