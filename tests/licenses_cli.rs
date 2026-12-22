use std::process::Command;

const LICENSE: &str = include_str!("../LICENSE");
const OTHERS: &str = include_str!("../THIRD-PARTY-LICENSES.txt");

#[test]
fn licenses_prints_every_notice() {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("licenses")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(output.status.success());
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, format!("{LICENSE}\n{OTHERS}"));
}

#[test]
fn the_notices_name_the_ported_code() {
    for name in [
        "rasp-dart",
        "rasp-go",
        "rasp-oxc-formatter-yaml",
        "rasp-ruff",
        "knip",
        "musl",
        "pcre2",
        "ruff",
        "rust",
        "sljit",
    ] {
        let line = format!("\ncode in rasp from {name}\n");
        assert!(OTHERS.contains(&line), "{name}");
    }
    for holder in [
        "University of Cambridge",
        "Zoltan Herczeg",
        "2014, the Dart project authors",
        "2015-2016 Brian Smith",
        "(c) 2015 The Rust Project Developers",
        "typos-dict (",
    ] {
        assert!(OTHERS.contains(holder), "{holder}");
    }
}
