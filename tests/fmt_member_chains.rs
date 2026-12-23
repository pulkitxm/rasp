#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn links(separator: &str, after: &str) -> String {
    (0..20)
        .map(|link| format!("{separator}property{link}{after}"))
        .collect()
}

fn formatted(name: &str, source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{name}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn chains_longer_than_the_walk_that_is_not_remembered_keep_their_layout() {
    let asserted = links(".", "!");
    let plain = links(".", "");
    let optional = links("?.", "");
    let computed: String = (0..20)
        .map(|link| format!("[{link}]!.property{link}"))
        .collect();
    for (name, source, expected) in [
        (
            "new_callee.ts",
            format!("const made = new namespace{asserted}(argument);\n"),
            include_str!("fixtures/member_chains/new_callee.ts.txt"),
        ),
        (
            "assigned_to_a_name.ts",
            format!("value = object{asserted};\n"),
            include_str!("fixtures/member_chains/assigned_to_a_name.ts.txt"),
        ),
        (
            "assigned_to_a_member.ts",
            format!("target.field = object{asserted};\n"),
            include_str!("fixtures/member_chains/assigned_to_a_member.ts.txt"),
        ),
        (
            "argument.ts",
            format!("call(object{asserted}, other);\n"),
            include_str!("fixtures/member_chains/argument.ts.txt"),
        ),
        (
            "optional.js",
            format!("value = object{optional};\nother.field = object?.first{plain};\n"),
            include_str!("fixtures/member_chains/optional.js.txt"),
        ),
        (
            "optional.ts",
            format!("value = object?.first{asserted};\ntarget.field = object?.first{asserted};\n"),
            include_str!("fixtures/member_chains/optional.ts.txt"),
        ),
        (
            "after_calls.ts",
            format!(
                "value = object.first().second(){asserted};\ntarget.field = object!.first().second(){plain};\n"
            ),
            include_str!("fixtures/member_chains/after_calls.ts.txt"),
        ),
        (
            "computed.ts",
            format!("value = object{computed};\n"),
            include_str!("fixtures/member_chains/computed.ts.txt"),
        ),
    ] {
        let expected = expected.replace("\r\n", "\n");
        let first = formatted(name, &source);
        assert_eq!(first, expected, "{name}");
        assert_eq!(formatted(name, &first), expected, "{name}");
    }
}
