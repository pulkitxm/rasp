use std::path::Path;
use std::process::Command;

fn official(name: &str) -> bool {
    let found = std::env::var_os(name).is_some();
    assert!(
        found || std::env::var_os("CI").is_none(),
        "{name} must point at the official tool in CI"
    );
    found
}

fn fmt(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn formatted(name: &str, text: &str, config: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    std::fs::write(project.path().join("rasp.toml"), config).unwrap();
    std::fs::write(project.path().join(name), text).unwrap();
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(0), "{printed}");
    std::fs::read_to_string(project.path().join(name)).unwrap()
}

#[test]
fn kotlin_code_never_moves_into_a_comment() {
    if !official("RASP_PARITY_KTLINT") {
        return;
    }
    for source in [
        "fun a(): B // note\n= d(e)\n",
        "fun a(): B // note\r\n= d(e)",
    ] {
        let now = formatted("a.kt", source, "").replace("\r\n", "\n");
        assert_eq!(now, "fun a(): B =\n    // note\n    d(e)\n");
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let path = project.path().join("a.kt");
    let source = "class V : P<Set// note\n<String>> {\n    val a = 1\n}\n";
    std::fs::write(&path, source).unwrap();
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("a.kt"), "{printed}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    let kept = formatted("a.kt", "fun a(): B {\n  b() //note\n}\n", "");
    assert!(kept.contains("b() // note\n"), "{kept}");
}

#[test]
fn an_address_in_a_page_is_no_comment() {
    if !official("RASP_PARITY_MAGO") {
        return;
    }
    let page = "<p>Visit https://example.com/docs <?php if($a){echo $b;} ?></p>\n";
    let after = formatted("page.php", page, "");
    assert!(after.contains("https://example.com/docs"), "{after}");
    assert!(after.contains("echo $b;"), "{after}");
    assert_ne!(after, page);
}

#[test]
fn a_comment_mark_in_a_heredoc_is_no_comment() {
    if !official("RASP_PARITY_MAGO") {
        return;
    }
    let script = "<?php\n\n$a = <<<EOT\nimage/*\nEOT;\n$f = NULL;\n";
    let after = formatted("a.php", script, "");
    assert!(after.contains("image/*"), "{after}");
    assert!(after.contains("$f = null;"), "{after}");
}

#[test]
fn a_minified_script_may_lose_its_comments() {
    if !official("RASP_PARITY_SHFMT") {
        return;
    }
    let config = "[fmt.shell]\nminify = true\n";
    let after = formatted(
        "a.sh",
        "#!/bin/sh\n# hello\nif  a ; then\n  b\nfi\n",
        config,
    );
    assert_eq!(after, "#!/bin/sh\nif a;then\nb\nfi\n");
}

#[test]
fn a_word_changed_in_the_code_is_not_lost_from_a_comment() {
    let rust = "use a::{b as b}; // b\nuse a::b;\n";
    let after = formatted("a.rs", rust, "");
    assert!(after.contains("// b"), "{after}");
    if !official("RASP_PARITY_MAGO") {
        return;
    }
    for (script, comment) in [
        ("<?php\n$a = NULL; // NULL\n", "// NULL"),
        ("<?php\n$a = TRUE;\n/* TRUE */\n", "/* TRUE */"),
        (
            "<?php\nreturn ['debug' => TRUE, // TRUE\n  'b' => 1];\n",
            "// TRUE",
        ),
        ("<?php\n// Array\n$a = Array(1,2);\n", "// Array"),
    ] {
        let after = formatted("a.php", script, "");
        assert!(after.contains(comment), "{after}");
        assert_ne!(after, script);
    }
}

#[test]
fn a_here_document_keeps_its_end_mark() {
    if !official("RASP_PARITY_SHFMT") {
        return;
    }
    let dashed = formatted("a.sh", "cat << -E\nfoo\n-E\necho  done\n", "");
    assert_eq!(dashed, "cat << -E\nfoo\n-E\necho done\n");
    let quoted = formatted("a.sh", "cat << '-E'\nfoo\n-E\necho  done\n", "");
    assert_eq!(quoted, "cat <<'-E'\nfoo\n-E\necho done\n");
    let stripped = "cat <<-E\n\tfoo\nE\necho  done # <<-\n";
    assert_eq!(
        formatted("a.sh", stripped, ""),
        "cat <<-E\n\tfoo\nE\necho done # <<-\n"
    );
}

#[test]
fn a_ruby_comment_among_the_block_arguments_is_never_deleted() {
    if !official("RASP_PARITY_RUBOCOP") {
        return;
    }
    for (source, expected) in [
        (
            "a.map { | # why\nline| line[0] }\n",
            "a.map { | # why\nline| line[0]\n}\n",
        ),
        ("foo { |a,# why\n  b| b }\n", "foo { |a, # why\n  b| b\n}\n"),
    ] {
        assert_eq!(formatted("a.rb", source, ""), expected);
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let path = project.path().join("a.rb");
    let source = "foo { |a# why\n  ,b| b }\n";
    std::fs::write(&path, source).unwrap();
    let (code, printed) = fmt(project.path());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("a.rb"), "{printed}");
    let kept = formatted("a.rb", "a.map {  |line| line[0] } # why\n", "");
    assert_eq!(kept, "a.map { |line| line[0] } # why\n");
}

#[test]
fn rust_comments_that_an_option_rewrites_are_not_lost() {
    for (option, source, expected) in [
        (
            "imports_granularity = \"Crate\"\nformat_code_in_doc_comments = true\n",
            "/// ```\n/// use one::two;\n/// use one::three;\n/// ```\nfn a() {}\n",
            "/// ```\n/// use one::{three, two};\n/// ```\nfn a() {}\n",
        ),
        (
            "normalize_comments = true\n",
            "fn a() {\n    /* } */\n    match b {\n        c => { d() }\n    }\n}\n",
            "fn a() {\n    // }\n    match b {\n        c => d(),\n    }\n}\n",
        ),
        (
            "normalize_doc_attributes = true\n",
            "#[doc = \"One.\"]\nfn a() {}\n",
            "///One.\nfn a() {}\n",
        ),
    ] {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".git")).unwrap();
        let toolchain = "[toolchain]\nchannel = \"nightly-2026-01-02\"\n";
        std::fs::write(project.path().join("rust-toolchain.toml"), toolchain).unwrap();
        std::fs::write(project.path().join("rustfmt.toml"), option).unwrap();
        let path = project.path().join("a.rs");
        std::fs::write(&path, source).unwrap();
        let (code, printed) = fmt(project.path());
        assert_eq!(code, Some(0), "{printed}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
    }
}

#[test]
fn a_swift_comment_is_never_printed_twice() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let path = project.path().join("a.swift");
    let source = "f /* a\nb */ ()\n";
    std::fs::write(&path, source).unwrap();
    let (code, printed) = fmt(project.path());
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("twice"), "{printed}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    for (source, expected) in [
        (
            "@Published /* c */ var a: [Int], b: Int = 1\n",
            "@Published /* c */ var a: [Int]\n@Published var b: Int = 1\n",
        ),
        (
            "/* c */ var a: [Int], b: Int = 1\n",
            "/* c */ var a: [Int]\nvar b: Int = 1\n",
        ),
        (
            "///\nvar a = 1\n/** a\n\n b\n\n c */\nvar b = 1\n",
            "///\nvar a = 1\n/// a\n///\n/// b\n///\n/// c\nvar b = 1\n",
        ),
    ] {
        assert_eq!(formatted("a.swift", source, ""), expected);
    }
}
