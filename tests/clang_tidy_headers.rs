#[path = "support/clang_tidy.rs"]
mod support;

use std::path::Path;

use support::{Linted, lint, project};

const RULE: &str = "clang-tidy/bugprone-sizeof-expression";

const BUG: &[u8] = b"#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\nint z;\n";

fn listed(root: &Path, file: &str, flags: &[&str]) {
    let arguments = [&["cc"][..], flags, &["-c", file]].concat();
    let entry = serde_json::json!([{ "directory": root, "file": file, "arguments": arguments }]);
    std::fs::write(root.join("compile_commands.json"), entry.to_string()).unwrap();
}

fn clean(linted: &Linted) {
    assert_eq!(linted.errors(), Vec::<&(String, String, u64)>::new());
    assert_eq!(linted.failed, Vec::<String>::new());
}

#[test]
fn findings_in_headers_of_a_found_folder_are_reported() {
    for (open, close) in [('"', '"'), ('<', '>')] {
        let main = format!(
            "#include {open}types.h{close}\n#include {open}impl.h{close}\n#include {open}macro.h{close}\nint m(void) {{ return (int)SIZE(int); }}\n"
        );
        let (_dir, root) = project(&[
            ("inc/types.h", b"typedef unsigned int T;\n"),
            ("inc/macro.h", b"#define SIZE(x) sizeof(sizeof(x))\n"),
            (
                "inc/impl.h",
                b"static inline T im(T a) { return a + (T)sizeof(sizeof(int)); }\n",
            ),
            ("src/m.c", main.as_bytes()),
        ]);
        let linted = lint(&root, &["."], None);
        clean(&linted);
        assert_eq!(linted.lines(RULE, "inc/impl.h"), [1], "{main}");
        assert_eq!(linted.lines(RULE, "src/m.c"), [4], "{main}");
    }
}

#[test]
fn a_header_whose_findings_its_includer_hides_is_never_clean() {
    let body = "static inline T im(T a) { return a + (T)sizeof(sizeof(int)); }\n";
    for (flag, pragma) in [("-isystem", ""), ("-I", "#pragma GCC system_header\n")] {
        let header = format!("{pragma}{body}");
        let (_dir, root) = project(&[
            ("inc/types.h", b"typedef unsigned int T;\n"),
            ("inc/impl.h", header.as_bytes()),
            ("src/m.c", b"#include \"types.h\"\n#include \"impl.h\"\n"),
        ]);
        listed(&root, "src/m.c", &[flag, "inc"]);
        let linted = lint(&root, &["."], None);
        assert!(
            linted.found.iter().any(|(_, path, _)| path == "inc/impl.h"),
            "{flag}: {:?}",
            linted.found
        );
    }
}

#[test]
fn a_change_in_a_header_that_a_flag_includes_is_seen() {
    for by_flags_file in [false, true] {
        let (dir, root) = project(&[
            ("a.c", BUG),
            ("pre.h", b"#include \"inc/lib.h\"\n"),
            ("inc/lib.h", b"#define P\n"),
        ]);
        if by_flags_file {
            std::fs::write(root.join("compile_flags.txt"), "-include\npre.h\n").unwrap();
        } else {
            listed(&root, "a.c", &["-include", "pre.h"]);
        }
        let cache = dir.path().join("cache");
        let lines = || lint(&root, &["a.c"], Some(&cache)).lines(RULE, "a.c");
        assert_eq!(lines(), [0; 0]);
        std::fs::write(root.join("inc/lib.h"), "#define P 1\n#define Q\n").unwrap();
        assert_eq!(lines(), [2]);
        std::fs::write(root.join("pre.h"), "\n").unwrap();
        assert_eq!(lines(), [0; 0]);
    }
}

#[test]
fn a_changed_response_file_of_compile_flags_txt_is_seen() {
    let (dir, root) = project(&[
        ("a.c", BUG),
        ("compile_flags.txt", b"@flags.rsp\n"),
        ("flags.rsp", b"-DP\n"),
    ]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["."], Some(&cache)).lines(RULE, "a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::write(root.join("flags.rsp"), "-DQ\n").unwrap();
    assert_eq!(lines(), [2]);
}

#[test]
fn a_header_that_includes_itself_by_a_long_way_is_cached() {
    let (dir, root) = project(&[("inc/types.h", b"#include \"../inc/types.h\"\n")]);
    let cache = dir.path().join("cache");
    let first = lint(&root, &["."], Some(&cache));
    assert_eq!(first.errors().len(), 1);
    assert_eq!(lint(&root, &["."], Some(&cache)).found, first.found);
}

#[test]
fn a_warning_about_a_flag_that_is_made_an_error_leaves_nothing_unchecked() {
    let (_dir, root) = project(&[("a.c", BUG), ("fine.c", b"int fine;\n")]);
    for flags in [
        &["-Wl,-z,now"][..],
        &["-Ofast"],
        &["-ffast-math", "-ffp-contract=on"],
    ] {
        for (file, want) in [("a.c", &[2][..]), ("fine.c", &[])] {
            listed(&root, file, &[&["-Werror", "-DQ"], flags].concat());
            let linted = lint(&root, &[file], None);
            clean(&linted);
            assert_eq!(linted.lines(RULE, file), want, "{flags:?}");
            assert_eq!(linted.code, Some(0));
        }
    }
}

#[test]
fn a_c_file_the_database_leaves_out_is_not_read_as_cpp() {
    let c = b"int *k(void *p) {\n  return p;\n}\n";
    let (_dir, root) = project(&[("a.c", c), ("a.h", c), ("b.cpp", b"int b;\n")]);
    listed(&root, "b.cpp", &["-std=c++20", "-fno-rtti"]);
    clean(&lint(&root, &["."], None));
    std::fs::write(root.join("a.c"), "int k(void) { return gone; }\n").unwrap();
    let linted = lint(&root, &["a.c"], None);
    assert_eq!(linted.errors().len(), 1, "{:?}", linted.found);
}

#[test]
fn a_c_error_in_a_header_is_kept_when_the_project_has_no_cpp() {
    let header = b"struct point { int x; };\npoint origin(void);\n";
    let (dir, root) = project(&[("p.h", header), ("a.c", b"int a;\n")]);
    let cache = dir.path().join("cache");
    let errors = || {
        lint(&root, &["p.h"], Some(&cache))
            .errors()
            .iter()
            .map(|(_, _, line)| *line)
            .collect::<Vec<_>>()
    };
    assert_eq!(errors(), [2]);
    std::fs::write(root.join("b.cpp"), "int b;\n").unwrap();
    assert_eq!(errors(), [0; 0]);
}

#[test]
fn a_config_that_cannot_be_read_is_named() {
    let (_dir, root) = project(&[(".clang-tidy", b"Checks: [\n"), ("a.c", BUG)]);
    let linted = lint(&root, &["."], None);
    assert_eq!(
        linted.failed,
        [
            "clang-tidy could not lint a.c: .clang-tidy cannot be read, so its settings were not used"
        ]
    );
}

#[test]
fn a_database_that_is_cut_off_is_named() {
    let (_dir, root) = project(&[("src/a.c", BUG)]);
    let folder = serde_json::json!(root);
    let text = format!(
        "[{{\"directory\": {folder}, \"file\": \"src/a.c\", \"arguments\": [\"cc\", \"-DQ\""
    );
    std::fs::write(root.join("compile_commands.json"), text).unwrap();
    let linted = lint(&root, &["."], None);
    assert_eq!(linted.failed.len(), 1);
    assert!(
        linted.failed[0].contains("could not lint compile_commands.json: it cannot be read"),
        "{:?}",
        linted.failed
    );
}
