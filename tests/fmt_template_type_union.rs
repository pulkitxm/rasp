#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CASES: &[&str] = &[
    "type A = `${B | C}`\n",
    "type A = `x${ B | C }y`\n",
    "type A = `${number} ${Label}${'s' | ''}`\n",
    "let x: `${A | B}` = y\nfunction f(a: `${A | B}`) {}\ntype C = Foo<`${A | B}`>\n",
    "type A = `prefix-${\n  | One\n  | Two}`\n",
    "type A = `${AVeryLongTypeNameNumberOne | AVeryLongTypeNameNumberTwo | AVeryLongTypeNameNumberThree | Four}`\n",
    "type A = `${B & C}${keyof D}${E extends F ? G : H}`\n",
];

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

#[test]
fn unions_inside_template_literal_types_print_like_prettier() {
    let prettier = prettier();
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

#[test]
fn two_types_in_one_pair_of_braces_are_a_syntax_error() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, position) in [
        ("let x: `${B C}`;\n", "1:13"),
        ("type A = `a${B /* c */ C | D}b${E}`;\n", "1:24"),
        ("type A = `${B}${C\n  D}`;\n", "2:3"),
        ("type A = X | `${`${B C}`}`;\n", "1:22"),
    ] {
        let output = format_stdin(rasp, &["fmt"], "braces.ts", source);
        assert_ne!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{source}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!("error: braces.ts: Expected `}}` at {position}\n")
        );
    }
}

#[test]
fn code_with_two_types_in_one_pair_of_braces_stays_as_written_in_markdown() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = "# Types\n\n```ts\ntype A = `${B  C}`;\n```\n";
    let output = format_stdin(rasp, &["fmt"], "types.md", source);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), source);
}
