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
        "rasp-go",
        "rasp-infra",
        "rasp-infra: NOTICE",
        "rasp-infra: files derived from other projects",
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
        "Copyright 2020-2026 Buf Technologies, Inc.",
        "Copyright 2018-2026 Google LLC",
        "Copyright (c) 2012-2023 The ANTLR Project.",
        "Copyright 2009 The Go Authors.",
        "Derived from protocompile and buf, changed and rewritten in Rust.",
        "Derived from cel-go, changed and rewritten in Rust.",
        "src/buf/pattern.rs",
        "src/buf/wkt",
        "2015-2016 Brian Smith",
        "(c) 2015 The Rust Project Developers",
        "typos-dict (",
    ] {
        assert!(OTHERS.contains(holder), "{holder}");
    }
}
