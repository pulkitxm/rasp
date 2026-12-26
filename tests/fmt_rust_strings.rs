use std::path::Path;
use std::process::Command;

const CHANGED: &[&str] = &[
    "fn f() {\n    html! {\n        <p>\"one\ntwo\"</p>\n    }\n}\n",
    "fn f() {\n    html! {\n        <p>r\"one\ntwo\"</p>\n    }\n}\n",
    "fn f() {\n    let x = html! { <p>\"one\\\\\n   two\"</p> };\n}\n",
    "fn f() {\r\n    html! {\r\n        <p>\"one\r\ntwo\"</p>\r\n    }\r\n}\r\n",
];

const KEPT: &[(&str, &str)] = &[
    (
        "fn g() {\n    let a = ['\\'','\"'];\n}\n\nfn h() {}\n",
        "fn g() {\n    let a = ['\\'', '\"'];\n}\n\nfn h() {}\n",
    ),
    (
        "fn f() {\n    let  a = \"one\n  two\";\n}\n",
        "fn f() {\n    let a = \"one\n  two\";\n}\n",
    ),
    (
        "fn  f() {\n        g(\"one \\\n    two\");\n}\n",
        "fn f() {\n    g(\"one \\\n    two\");\n}\n",
    ),
    (
        "fn  f() {\n    html! {\n        <p>\"one\"</p>\n    }\n}\n",
        "fn f() {\n    html! {\n        <p>\"one\"</p>\n    }\n}\n",
    ),
];

fn fmt(root: &Path, text: &str) -> (Option<i32>, String, String) {
    let path = root.join("a.rs");
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "a.rs"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&path).unwrap();
    (output.status.code(), printed, text)
}

#[test]
fn a_file_rustfmt_would_change_a_string_of_is_left_as_it_was() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for source in CHANGED {
        let (code, printed, text) = fmt(project.path(), source);
        assert_eq!(text, *source, "{printed}");
        assert_eq!(code, Some(2), "{printed}");
        assert!(
            printed.contains("a.rs  rustfmt changes the text of a string"),
            "{printed}"
        );
    }
    for (source, want) in KEPT {
        let (code, printed, text) = fmt(project.path(), source);
        assert_eq!(text, *want, "{printed}");
        assert_eq!(code, Some(0), "{printed}");
    }
}

#[test]
fn a_comment_of_signs_on_two_lines_may_move() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let source =
        "fn main() {\n    add(10, 20\n        // ...\n        /* ...\n        */\n        );\n}\n";
    let (code, printed, text) = fmt(project.path(), source);
    assert_eq!(code, Some(0), "{printed}");
    assert_ne!(text, source);
    assert!(text.contains("/* ..."), "{text}");
}

#[test]
fn a_macro_keeps_its_empty_brackets() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let source = "fn n() {\n    m!(F<>)\n}\n";
    let (code, printed, text) = fmt(project.path(), source);
    assert_eq!((code, text.as_str()), (Some(2), source), "{printed}");
    let plain = "impl<> A for B<> {}\n";
    let (code, printed, text) = fmt(project.path(), plain);
    assert_eq!(
        (code, text.as_str()),
        (Some(0), "impl A for B {}\n"),
        "{printed}"
    );
}

#[test]
fn a_parameter_never_moves_into_a_comment() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for source in [
        "fn a(/**///\n_:S){}\n",
        "fn a(/* b */ // c\nx:S){}\n",
        "fn a(/* b */ // c\r\nx:S){}\r\n",
    ] {
        let (code, printed, text) = fmt(project.path(), source);
        assert_eq!((code, text.as_str()), (Some(2), source), "{printed}");
        assert!(
            printed.contains("into a comment or the other way round"),
            "{printed}"
        );
    }
    let plain = "fn a(/* b */ x:S){} // c\n";
    let (code, printed, text) = fmt(project.path(), plain);
    assert_eq!(
        (code, text.as_str()),
        (Some(0), "fn a(/* b */ x: S) {} // c\n"),
        "{printed}"
    );
}

#[test]
fn a_visible_type_and_a_single_colon_stay() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    for (source, reason) in [
        ("impl r{pub type r=impl r<(e)>;}\n", "drops a `pub`"),
        ("s!(const _//\n:u;);\n", "would add a `:`"),
        ("s!(const _:/**/u;);\n", "would add a `:`"),
        ("const D:/* e */ ::f::G = 1;\n", "would add a `:`"),
        (
            "fn a() -> u8 {\n    (#[allow(arithmetic_overflow)] (1u8 + 255u8))\n}\n",
            "drops an attribute",
        ),
        (
            "fn a() {\r\n    b((# [cfg(c)]\r\n    (|| 3)))\r\n}",
            "drops an attribute",
        ),
    ] {
        let (code, printed, text) = fmt(project.path(), source);
        assert_eq!((code, text.as_str()), (Some(2), source), "{printed}");
        assert!(printed.contains(reason), "{printed}");
    }
    let plain = "pub  type A = B;\npub use c::{};\nfn d(e:/* f */ ::g::H) {}\n";
    let (code, printed, text) = fmt(project.path(), plain);
    assert_eq!(
        (code, text.as_str()),
        (Some(0), "pub type A = B;\n\nfn d(e: /* f */ ::g::H) {}\n"),
        "{printed}"
    );
}

#[cfg(unix)]
#[test]
fn split_imports_and_documented_code_are_no_damage() {
    use std::os::unix::fs::PermissionsExt as _;

    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let rustfmt = project.path().join("rustfmt");
    for (source, wanted) in [
        ("use a::{b::c, d::e};\n", "use a::b::c;\nuse a::d::e;\n"),
        (
            "#[doc = \"Example\"]\nfn a() {}\n",
            "/// Example\nfn a() {}\n",
        ),
        (
            "/// ```\n/// foo(\n///     a,\n/// );\n/// ```\nfn a() {}\n",
            "/// ```\n/// foo(a);\n/// ```\nfn a() {}\n",
        ),
        ("/* --- */\nfn a() {}\n", "// ---\nfn a() {}\n"),
        ("/* ---\n--- */\nfn a() {}\n", "// ---\n// ---\nfn a() {}\n"),
        ("/// a\n///\nfn a() {}\n", "/// a\nfn a() {}\n"),
        (
            "/// :::warning\n/// a b\n/// :::\nfn a() {}\n",
            "/// :::warning\n/// a b :::\nfn a() {}\n",
        ),
        (
            "#[doc = \"```\nfoo(\n    a,\n);\n```\"]\nfn a() {}\n",
            "/// ```\n/// foo(a);\n/// ```\nfn a() {}\n",
        ),
    ] {
        let script = format!("#!/bin/sh\ncat >/dev/null\ncat <<'END'\n{wanted}END\n");
        std::fs::write(&rustfmt, script).unwrap();
        std::fs::set_permissions(&rustfmt, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(project.path().join("a.rs"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "a.rs"])
            .current_dir(project.path())
            .env("RASP_NO_CACHE", "1")
            .env("RASP_RUSTFMT", &rustfmt)
            .output()
            .unwrap();
        let text = std::fs::read_to_string(project.path().join("a.rs")).unwrap();
        assert_eq!(text, wanted, "{output:?}");
    }
}
