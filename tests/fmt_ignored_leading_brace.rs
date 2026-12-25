#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const KEEPS_PARENTHESES: &[(&str, &str)] = &[
    (
        "a = () => (// prettier-ignore\n{}  /  x);\n",
        "a = () =>\n  // prettier-ignore\n  ({}  /  x);\n",
    ),
    (
        "a = () => (\n  // prettier-ignore\n  {}  .b(c));\n",
        "a = () =>\n  // prettier-ignore\n  ({}  .b(c));\n",
    ),
    (
        "a = () => (\n  // prettier-ignore\n  {}  as  B);\n",
        "a = () =>\n  // prettier-ignore\n  ({}  as  B);\n",
    ),
    (
        "a = () => (\n  // prettier-ignore\n  {}  ? 1 : 2);\n",
        "a = () =>\n  // prettier-ignore\n  ({}  ? 1 : 2);\n",
    ),
    (
        "(\n  // prettier-ignore\n  {}  /  c  /  d);\n",
        "// prettier-ignore\n({}  /  c  /  d);\n",
    ),
    (
        "(\n  // prettier-ignore\n  function () {}  .b());\n",
        "// prettier-ignore\n(function () {}  .b());\n",
    ),
    (
        "(\n  // prettier-ignore\n  async  function () {}  .b());\n",
        "// prettier-ignore\n(async  function () {}  .b());\n",
    ),
    (
        "(/* prettier-ignore */ class {}  .b);\n",
        "/* prettier-ignore */ (class {}  .b);\n",
    ),
    (
        "(/* prettier-ignore */ {}  .a)?.b;\n",
        "/* prettier-ignore */ ({}  .a)?.b;\n",
    ),
];

const NEEDS_NONE: &[&str] = &[
    "// prettier-ignore\nasync  (x);\n",
    "// prettier-ignore\nasync  .b;\n",
    "// prettier-ignore\nclassName  .b;\n",
    "a = () => /* prettier-ignore */ function(){}  .b;\n",
    "a = /* prettier-ignore */ {}  .b;\n",
    "f(\n  // prettier-ignore\n  {}  .a,\n);\n",
    "export default (// prettier-ignore\nfunction () {}  .b());\n",
];

fn formatted(sources: &[&str]) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let path = |index: usize| directory.path().join(format!("case{index}.ts"));
    std::fs::create_dir(directory.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (index, source) in sources.iter().enumerate() {
        std::fs::write(path(index), source).unwrap_or_else(|error| panic!("{error}"));
    }
    fmt(directory.path());
    (0..sources.len())
        .map(|index| std::fs::read_to_string(path(index)).unwrap_or_else(|error| panic!("{error}")))
        .collect()
}

fn fmt(directory: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(directory)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_ignored_expression_that_starts_with_a_brace_or_a_function_keeps_its_parentheses() {
    let sources: Vec<&str> = KEEPS_PARENTHESES
        .iter()
        .flat_map(|(source, expected)| [*source, *expected])
        .collect();
    let expected: Vec<&str> = KEEPS_PARENTHESES
        .iter()
        .flat_map(|(_, expected)| [*expected, *expected])
        .collect();
    assert_eq!(formatted(&sources), expected);
}

#[test]
fn an_ignored_expression_that_reads_the_same_without_parentheses_gets_none() {
    assert_eq!(formatted(NEEDS_NONE), NEEDS_NONE);
}
