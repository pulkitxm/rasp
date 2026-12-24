#![cfg(feature = "js")]

use std::process::Command;

const CASES: &[(&str, &str)] = &[
    (
        "type T = (\n// prettier-ignore\n| A & B)[];\n",
        "type T = // prettier-ignore\n  (| A & B)[];\n",
    ),
    (
        "type T = (\n// prettier-ignore\n| A & B)[\"a\"];\n",
        "type T = // prettier-ignore\n  (| A & B)[\"a\"];\n",
    ),
    (
        "type T = [(\n// prettier-ignore\n| A  &  B)?];\n",
        "type T = [\n  // prettier-ignore\n  (| A  &  B)?,\n];\n",
    ),
    (
        "type T = (\n// prettier-ignore\n| A & B)[] | C;\n",
        "type T =\n  | // prettier-ignore\n    (| A & B)[]\n  | C;\n",
    ),
    (
        "type T = keyof (\n// prettier-ignore\n| A & B);\n",
        "type T = keyof // prettier-ignore\n(| A & B);\n",
    ),
    (
        "type T = keyof (\n// prettier-ignore\n& A);\n",
        "type T = keyof // prettier-ignore\n(& A);\n",
    ),
    (
        "type T = (\r\n// prettier-ignore\r\n| A & \"\u{e9}\")[];\r\n",
        "type T = // prettier-ignore\n  (| A & \"\u{e9}\")[];\n",
    ),
    (
        "// prettier-ignore\ntype T = | A  &  B;\ntype U =\n  // prettier-ignore\n  | A  &  B;\n",
        "// prettier-ignore\ntype T = | A  &  B;\ntype U =\n  // prettier-ignore\n  | A  &  B;\n",
    ),
    (
        "type T = (\n// prettier-ignore\n| (A /* c\n */))[];\n",
        "type T = // prettier-ignore\n  (| (A /* c\n */))[];\n",
    ),
    (
        "type T = (\n// prettier-ignore\n| (A /* c\n */))[\"a\"];\n",
        "type T = // prettier-ignore\n  (| (A /* c\n */))[\"a\"];\n",
    ),
    (
        "type T = (\n// prettier-ignore\n| (A /* c\n */)) extends B ? C : D;\n",
        "type T = // prettier-ignore\n  | (A /* c\n */) extends B\n  ? C\n  : D;\n",
    ),
    (
        "type T = ((\n/* prettier-ignore */\n& (A)\n/* c\n */ )// d\n)[];\n",
        "type T =\n  /* prettier-ignore */\n  (& (A))[/* c\n */\n// d\n];\n",
    ),
    (
        "type T = (\n/* prettier-ignore */\n| A &   B\n/* c\n */ )[/* d */ \"a\"];\n",
        "type T =\n  /* prettier-ignore */\n  (| A &   B)[/* c\n */ /* d */ \"a\"];\n",
    ),
    (
        "type T = A | (\n// prettier-ignore\n|  A  &  B);\n",
        "type T =\n  | A\n  // prettier-ignore\n  | (|  A  &  B);\n",
    ),
    (
        "type T = ((\n// prettier-ignore\nA  &  B) /* c1\n x */)[\"a\"];\n",
        "type T = // prettier-ignore\n  (A  &  B)[/* c1\n x */ \"a\"];\n",
    ),
    (
        "type T = ((\n// prettier-ignore\nA  &  B) /* c1\n x */)[];\n",
        "type T = // prettier-ignore\n  (A  &  B)[/* c1\n x */];\n",
    ),
    (
        "type T = ((\n// prettier-ignore\nA  |  B) /* c1\n x */)[][];\n",
        "type T = // prettier-ignore\n  (A  |  B)[/* c1\n x */][];\n",
    ),
    (
        "type T = (& ((\n// prettier-ignore\nA  &  B) // e\n /* f\n x */))[];\n",
        "type T = // prettier-ignore\n  (A  &  B)[/* f\n x */]; // e\n",
    ),
    (
        "type T = keyof (/* prettier-ignore */ A  &  B\n/* c1 */\n);\n",
        "type T = keyof /* prettier-ignore */ (A  &  B);\n/* c1 */\n",
    ),
    (
        "const f = (): (\n// prettier-ignore\n| (A)) => 1;\n",
        "const f = (): // prettier-ignore\n(| (A)) => 1;\n",
    ),
];

#[test]
fn an_ignored_type_keeps_its_parentheses_and_its_comments_once() {
    let project = tempfile::tempdir().unwrap();
    let path = |index: usize| project.path().join(format!("case{index}.ts"));
    for (index, (source, _)) in CASES.iter().enumerate() {
        std::fs::write(path(index), source).unwrap();
    }
    for run in ["first", "second"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache"])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        for (index, (source, expected)) in CASES.iter().enumerate() {
            assert_eq!(
                std::fs::read_to_string(path(index)).unwrap(),
                *expected,
                "{run} run of {source:?}"
            );
        }
    }
}
