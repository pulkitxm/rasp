#![cfg(feature = "js")]

use std::process::Command;

fn formatted(text: &str) -> String {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.html");
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", "a.html"])
        .current_dir(folder.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn a_size_that_a_number_cannot_hold_keeps_its_digits() {
    for size in [
        "12345678901234567w",
        "99999999999999999999999w",
        "1e-400x",
        "1e999x",
        "3e-324x",
        "1.23456789012345678901x",
    ] {
        let text = format!("<img srcset=\"a.png   {size}\" />\n");
        assert_eq!(formatted(&text), text);
    }
}

#[test]
fn a_size_that_a_number_holds_is_printed_short() {
    for (size, short) in [
        ("0100w", "100w"),
        ("12345678901234560w", "12345678901234560w"),
        (".50x", "0.5x"),
        ("1.3333333333333333x", "1.3333333333333333x"),
        ("20e-1x", "2x"),
        ("0e999x", "0x"),
    ] {
        let text = format!("<img srcset=\"a.png   {size}\" />\n");
        let expected = format!("<img srcset=\"a.png {short}\" />\n");
        assert_eq!(formatted(&text), expected);
    }
}
