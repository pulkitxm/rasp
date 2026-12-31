#![cfg(feature = "js")]

use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.ts");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.ts"])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn a_sequence_in_a_decorator_has_one_pair_of_parens() {
    for (source, expected) in [
        ("@((a, b)) class C {}\n", "@(a, b)\nclass C {}\n"),
        (
            "class C {\n  @((a, b)) m() {}\n}\n",
            "class C {\n  @(a, b) m() {}\n}\n",
        ),
        ("@(a[(b, c)])\nclass C {}\n", "@(a[(b, c)])\nclass C {}\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
        assert_eq!(formatted(expected), expected, "second run");
    }
}

#[test]
fn a_private_member_in_a_decorator_keeps_its_parens() {
    for decorator in ["a.#b", "a.#b(0)", "a.#b.c"] {
        let source = format!(
            "class A {{\n  #b;\n  static {{\n    @({decorator})\n    class C {{}}\n  }}\n}}\n"
        );
        assert_eq!(formatted(&source), source);
        let bare = source.replace(&format!("({decorator})"), decorator);
        assert_eq!(formatted(&bare), source, "{bare:?}");
    }
}
