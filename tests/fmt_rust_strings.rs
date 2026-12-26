use std::path::Path;
use std::process::Command;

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
    for source in [
        "impl r{pub type r=impl r<(e)>;}\n",
        "s!(const _//\n:u;);\n",
        "s!(const _:/**/u;);\n",
        "const D:/* e */ ::f::G = 1;\n",
        "fn a() -> u8 {\n    (#[allow(arithmetic_overflow)] (1u8 + 255u8))\n}\n",
        "fn a() {\r\n    b((# [cfg(c)]\r\n    (|| 3)))\r\n}",
    ] {
        let (_, printed, text) = fmt(project.path(), source);
        assert_eq!(text, source, "{printed}");
    }
    let plain = "pub  type A = B;\npub use c::{};\nfn d(e:/* f */ ::g::H) {}\n";
    let (code, printed, text) = fmt(project.path(), plain);
    assert_eq!(
        (code, text.as_str()),
        (Some(0), "pub type A = B;\n\nfn d(e: /* f */ ::g::H) {}\n"),
        "{printed}"
    );
}
