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
    for line in [
        "Go go1.27.5 (https://github.com/golang/go)",
        "shfmt v3.15.0 (https://github.com/mvdan/sh)",
        "mvdan/editorconfig v0.3.0 (https://github.com/mvdan/editorconfig)",
        "dart_style 3.1.14 (https://github.com/dart-lang/dart_style)",
        "ripgrep 16.0.0 (https://github.com/BurntSushi/ripgrep)",
        "prettier-plugin-svelte 4.2.0 (https://github.com/sveltejs/prettier-plugin-svelte)",
        "actionlint 1.7.12 (https://github.com/rhysd/actionlint)",
        "go-yaml v4.0.0-rc.3 (https://github.com/yaml/go-yaml)",
        "clang-format llvmorg-23.1.8 (https://github.com/llvm/llvm-project)",
        "rustfmt and the lexer, parser and syntax tree of rustc 1.100.1 (https://github.com/rust-lang/rust)",
        "actionlint 1.7.12 (https://github.com/rhysd/actionlint)",
        "go-yaml v4.0.0-rc.3 (https://github.com/yaml/go-yaml)",
        "swift-format and swift-syntax swift-6.4.4-RELEASE (https://github.com/swiftlang/swift-format)",
        "SwiftLint 0.65.1 (https://github.com/realm/SwiftLint)",
        "oxc crates_v0.163.0 (https://github.com/oxc-project/oxc)",
        "aria-query v5.3.2 (https://github.com/A11yance/aria-query)",
        "Ruff and the projects it ports 0.17.7 (https://github.com/astral-sh/ruff)",
        "fd v10.5.2 (https://github.com/sharkdp/fd)",
        "tokei v15.0.0 (https://github.com/XAMPPRocky/tokei)",
        "knip knip@6.56.2 (https://github.com/webpro-nl/knip)",
        "vulture v2.16 (https://github.com/jendrikseipp/vulture)",
        "codespell and Wikipedia spelling data (https://github.com/codespell-project/codespell)",
        "VarCon (http://wordlist.aspell.net/)",
        "musl (https://musl.libc.org/)",
        "PCRE2 (https://github.com/PCRE2Project/pcre2)",
        "google-java-format 2.0.0 (https://github.com/google/google-java-format)",
        "PMD 7.30.0 (https://github.com/pmd/pmd)",
        "commonmark-java 0.29.0 (https://github.com/commonmark/commonmark-java)",
        "This product includes software developed in part by support from the Defense Advanced Research Project Agency (DARPA)",
    ] {
        assert!(OTHERS.contains(&format!("\n{line}\n")), "{line}");
    }
    for holder in [
        "University of Cambridge",
        "Zoltan Herczeg",
        "Copyright 2009 The Go Authors",
        "Copyright (c) 2016, Daniel Mart\u{ed}. All rights reserved.",
        "2014, the Dart project authors",
        "Additional IP Rights Grant (Patents)",
        "2015-2016 Brian Smith",
        "(c) 2015 The Rust Project Developers",
        "typos-dict (",
        "Copyright 1992, 1993, 1994 Henry Spencer.",
        "Ingy d\u{f6}t Net",
        "Geoff Kuenning",
        "Copyright OpenJS Foundation and other contributors",
        "Attribution-ShareAlike 3.0 Unported",
        "Copyright \u{a9} 1991-2023 Unicode, Inc.",
    ] {
        assert!(OTHERS.contains(holder), "{holder}");
    }
}
