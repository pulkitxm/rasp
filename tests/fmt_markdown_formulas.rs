#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Stdio};

fn formatted(source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "input.md"])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_star_in_a_formula_stays_a_star() {
    let source = "\
The best values $w_1^*, w_2^*, b^*$, found for $(__x__)$ here.

**Use $\\sqrt{\\Delta\\boldsymbol{x}_{t-1}}$ with $\\mathcal{F}_3$ and $a__b__c$ now**

- item with $$a^*, b^*$$ inside

| cell            |
| --------------- |
| $x^*, y^* + 1$z |
";
    assert_eq!(formatted(source), source);
}

#[test]
fn a_star_beside_a_formula_or_a_price_is_changed() {
    let source = "\
*one $x$ two* `$HOME` *three* `$PATH`

From $5 *to* $6 and $y *z* $n$ *end*
";
    let expected = "\
_one $x$ two_ `$HOME` _three_ `$PATH`

From $5 _to_ $6 and $y _z_ $n$ _end_
";
    assert_eq!(formatted(source), expected);
    assert_eq!(formatted(expected), expected);
}
