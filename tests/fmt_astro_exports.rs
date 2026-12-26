#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

fn project(astro: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        format!("{{ \"dependencies\": {{ \"astro\": \"{astro}\" }} }}\n"),
    )
    .unwrap();
    dir
}

fn formatted(dir: &Path, text: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "input.astro"])
        .current_dir(dir)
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
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

const SOURCE: &str = concat!(
    "---\n",
    "export type { FirstLongName, SecondLongName, ThirdLongName, FourthName } from \"./types\";\n",
    "export type Size = \"small\" | \"medium\" | \"large\" | \"extra-large\" | \"extra-extra-large\" | \"extra-huge\";\n",
    "export const sizes = {first:\"a rather long text\", second:\"another rather long text\"};\n",
    "const size:Size = \"small\";\n",
    "---\n",
    "\n",
    "<p>{size}</p>\n",
);

const WHOLE: &str = concat!(
    "---\n",
    "export type { FirstLongName, SecondLongName, ThirdLongName, FourthName } from \"./types\";\n",
    "export type Size = \"small\" | \"medium\" | \"large\" | \"extra-large\" | \"extra-extra-large\" | \"extra-huge\";\n",
    "export const sizes = {\n",
    "  first: \"a rather long text\",\n",
    "  second: \"another rather long text\",\n",
    "};\n",
    "const size: Size = \"small\";\n",
    "---\n",
    "\n",
    "<p>{size}</p>\n",
);

const WRAPPED: &str = concat!(
    "---\n",
    "export type {\n",
    "  FirstLongName,\n",
    "  SecondLongName,\n",
    "  ThirdLongName,\n",
    "  FourthName,\n",
    "} from \"./types\";\n",
    "export type Size =\n",
    "  | \"small\"\n",
    "  | \"medium\"\n",
    "  | \"large\"\n",
    "  | \"extra-large\"\n",
    "  | \"extra-extra-large\"\n",
    "  | \"extra-huge\";\n",
    "export const sizes = {\n",
    "  first: \"a rather long text\",\n",
    "  second: \"another rather long text\",\n",
    "};\n",
    "const size: Size = \"small\";\n",
    "---\n",
    "\n",
    "<p>{size}</p>\n",
);

#[test]
fn an_export_that_the_compiler_would_cut_keeps_its_line() {
    for astro in ["^2.0.0", "^4.0.0 || ^5.0.0", "^6.0.0"] {
        let dir = project(astro);
        assert_eq!(formatted(dir.path(), SOURCE), WHOLE, "{astro}");
        assert_eq!(formatted(dir.path(), WHOLE), WHOLE, "{astro}");
    }
}

#[test]
fn an_export_is_wrapped_for_astro_7() {
    let dir = project("^7.0.0");
    assert_eq!(formatted(dir.path(), SOURCE), WRAPPED);
}
