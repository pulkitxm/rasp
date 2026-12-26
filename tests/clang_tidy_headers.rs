#[path = "support/clang_tidy.rs"]
mod support;

use std::path::Path;

use support::{Linted, lint, project};

const RULE: &str = "clang-tidy/bugprone-sizeof-expression";

const BUG: &[u8] = b"#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\nint z;\n";

fn listed(root: &Path, file: &str, flags: &[&str]) {
    listed_for(root, "cc", file, flags);
}

fn listed_for(root: &Path, compiler: &str, file: &str, flags: &[&str]) {
    let arguments = [&[compiler][..], flags, &["-c", file]].concat();
    let entry = serde_json::json!([{
        "directory": dunce::simplified(root),
        "file": file,
        "arguments": arguments,
    }]);
    std::fs::write(root.join("compile_commands.json"), entry.to_string()).unwrap();
}

fn places<'a>(linted: &'a Linted, rule: &str) -> Vec<(&'a str, u64)> {
    linted
        .found
        .iter()
        .filter(|(found, _, _)| found == rule)
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect()
}

fn clean(linted: &Linted) {
    assert_eq!(linted.errors(), Vec::<&(String, String, u64)>::new());
    assert_eq!(linted.unread(), Vec::<&str>::new());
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
    let (_dir, root) = project(&[("a.c", c), ("a.h", c), ("data.cpp", b"int b;\n")]);
    listed(
        &root,
        "data.cpp",
        &["-std=c++20", "-fno-rtti", "-DOF=data.c"],
    );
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
    std::fs::create_dir_all(root.join("other")).unwrap();
    std::fs::write(root.join("other/b.cpp"), "int b;\n").unwrap();
    assert_eq!(errors(), [0; 0]);
}

#[test]
fn a_config_that_cannot_be_read_is_named() {
    let (_dir, root) = project(&[(".clang-tidy", b"Checks: [\n"), ("a.c", BUG)]);
    let linted = lint(&root, &["."], None);
    assert_eq!(
        linted.failed,
        ["clang-tidy could not lint a.c: .clang-tidy could not be read: Could not find closing ]!"]
    );
    assert!(linted.found.is_empty(), "{:?}", linted.found);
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
        linted.failed[0].contains("could not use compile_commands.json: it cannot be read"),
        "{:?}",
        linted.failed
    );
}

#[test]
fn a_database_of_clang_cl_gives_the_included_headers_too() {
    let (dir, root) = project(&[
        ("a.c", b"#include \"dep.h\"\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n"),
        ("inc/dep.h", b"#define P\n"),
    ]);
    listed_for(&root, "clang-cl", "a.c", &["/Iinc", "/WX", "/W4"]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["a.c"], Some(&cache)).lines(RULE, "a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::write(root.join("inc/dep.h"), "#define P\n#define Q\n").unwrap();
    assert_eq!(lines(), [3]);
    std::fs::write(
        root.join("a.c"),
        "typedef int T;\n#include \"impl.h\"\nint a;\n",
    )
    .unwrap();
    std::fs::write(
        root.join("inc/impl.h"),
        "static T im(T a) { return a + (T)sizeof(sizeof(int)); }\n",
    )
    .unwrap();
    let linted = lint(&root, &["."], Some(&cache));
    clean(&linted);
    assert_eq!(linted.lines(RULE, "inc/impl.h"), [1]);
}

#[test]
fn a_change_in_a_header_that_the_config_includes_is_seen() {
    let (dir, root) = project(&[
        (
            ".clang-tidy",
            b"Checks: '-*,bugprone-sizeof-expression'\nExtraArgs: ['-include', 'pre.h']\n",
        ),
        ("a.c", BUG),
        ("pre.h", b"#define P\n"),
    ]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["a.c"], Some(&cache)).lines(RULE, "a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::write(root.join("pre.h"), "#define P\n#define Q\n").unwrap();
    assert_eq!(lines(), [2]);
}

#[test]
fn a_header_in_a_nested_folder_that_comes_before_is_seen() {
    let main = b"#include \"part/dep.h\"\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let (dir, root) = project(&[
        ("a.c", main),
        ("first/part/other.h", b"\n"),
        ("second/part/dep.h", b"#define P\n"),
    ]);
    listed(&root, "a.c", &["-Ifirst", "-Isecond"]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["a.c"], Some(&cache)).lines(RULE, "a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::write(root.join("first/part/dep.h"), "#define Q\n").unwrap();
    assert_eq!(lines(), [3]);
}

#[test]
fn many_headers_in_a_found_folder_are_all_found() {
    let (_dir, root) = project(&[("src/a.c", b"")]);
    let folder = root.join("inc/a_library_with_a_rather_long_name_of_its_own");
    std::fs::create_dir_all(&folder).unwrap();
    let names: Vec<String> = (0..450)
        .map(|number| format!("header_with_a_long_name_{number}.h"))
        .collect();
    for name in &names {
        std::fs::write(folder.join(name), "typedef int T;\n").unwrap();
    }
    let mut lines: Vec<String> = names
        .iter()
        .map(|name| format!("#include <a_library_with_a_rather_long_name_of_its_own/{name}>\n"))
        .collect();
    lines.push("T a;\n".to_owned());
    std::fs::write(root.join("src/a.c"), lines.concat()).unwrap();
    clean(&lint(&root, &["src/a.c"], None));
}

#[test]
fn findings_in_system_headers_of_the_same_name_are_left_out() {
    let (_dir, root) = project(&[
        (
            ".clang-tidy",
            b"Checks: '-*,bugprone-*'\nHeaderFilterRegex: '.*'\n",
        ),
        ("a.c", b"#include <string.h>\n#include \"dep.h\"\nint a;\n"),
        ("inc/dep.h", b"#define P\n"),
        ("compat/string.h", b"int gone;\n"),
    ]);
    let linted = lint(&root, &["a.c"], None);
    clean(&linted);
    assert!(
        linted
            .found
            .iter()
            .all(|(_, path, _)| Path::new(path).is_relative()),
        "{:?}",
        linted.found
    );
}

#[test]
fn a_listed_file_keeps_the_errors_of_its_command() {
    let wrong = b"#ifdef X\n#error wrong\n#endif\nint f(void);\n";
    let (_dir, root) = project(&[
        ("\u{e9}.c", wrong),
        ("w.c", b"#include \"w.h\"\n"),
        ("w.h", wrong),
    ]);
    let folder = serde_json::json!(dunce::simplified(&root));
    for (file, name) in [("\u{e9}.c", "\\u00e9.c"), ("w.h", "w.c")] {
        for more in [&b""[..], b" -DN=\xe9"] {
            let start = format!(
                "[{{\"directory\": {folder}, \"file\": \"{name}\", \"command\": \"cc -DX -c {name}"
            );
            let text = [start.as_bytes(), more, b"\"}]"].concat();
            std::fs::write(root.join("compile_commands.json"), text).unwrap();
            let linted = lint(&root, &[file], None);
            assert!(
                linted
                    .errors()
                    .iter()
                    .any(|(_, path, line)| path == file && *line == 2),
                "{file}: {:?} {:?}",
                linted.found,
                linted.failed
            );
        }
    }
}

#[test]
fn a_c_file_is_told_from_a_listed_file_with_a_longer_name_or_another_folder() {
    let main = b"int main(void) { int class = 1; return class; }\n";
    let (_dir, root) = project(&[
        ("tools/main.c", main),
        ("main.cpp", b"int a;\n"),
        ("cpp/main.c", b"int b;\n"),
    ]);
    let entries: Vec<_> = ["main.cpp", "cpp/main.c"]
        .map(|file| {
            serde_json::json!({
                "directory": dunce::simplified(&root),
                "file": file,
                "arguments": ["c++", "-xc++", "-c", file],
            })
        })
        .to_vec();
    let text = serde_json::to_string(&entries).unwrap();
    std::fs::write(root.join("compile_commands.json"), text).unwrap();
    clean(&lint(&root, &["."], None));
}

#[test]
fn a_database_that_is_cut_off_after_an_entry_is_named() {
    let (_dir, root) = project(&[("a.c", BUG), ("b.c", b"int b;\n")]);
    listed(&root, "a.c", &["-DQ"]);
    let path = root.join("compile_commands.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.trim_end_matches(']')).unwrap();
    let linted = lint(&root, &["."], None);
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.found);
}

#[test]
fn a_header_that_comes_before_through_a_parent_folder_is_seen() {
    let main = b"#include \"../common/x.h\"\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let (dir, root) = project(&[
        ("src/a.c", main),
        ("inc/deep/other.h", b"\n"),
        ("inc/common/x.h", b"#define P\n"),
    ]);
    listed(&root, "src/a.c", &["-Iinc/deep"]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["src/a.c"], Some(&cache)).lines(RULE, "src/a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::create_dir_all(root.join("common")).unwrap();
    std::fs::write(root.join("common/x.h"), "#define Q\n").unwrap();
    assert_eq!(lines(), [3]);
}

#[cfg(unix)]
#[test]
fn a_link_whose_target_appears_is_seen() {
    let main =
        b"#include <x.h>\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let (dir, root) = project(&[
        ("a.c", main),
        ("one/other.h", b"\n"),
        ("two/x.h", b"#define P\n"),
    ]);
    std::fs::create_dir_all(root.join("build")).unwrap();
    std::os::unix::fs::symlink("../build/x.h", root.join("one/x.h")).unwrap();
    listed(&root, "a.c", &["-Ione", "-Itwo"]);
    let cache = dir.path().join("cache");
    let lines = || lint(&root, &["a.c"], Some(&cache)).lines(RULE, "a.c");
    assert_eq!(lines(), [0; 0]);
    std::fs::write(root.join("build/x.h"), "#define Q\n").unwrap();
    assert_eq!(lines(), [3]);
}

#[test]
fn a_header_named_like_one_of_the_system_makes_no_new_errors() {
    let (_dir, root) = project(&[
        ("include/string.h", b"void own_text(int code);\n"),
        ("include/own_part.h", b"#define P\n"),
        (
            "src/a.c",
            b"#include \"own_part.h\"\n#include \"string.h\"\nvoid a(void) { own_text(1); }\n",
        ),
    ]);
    let linted = lint(&root, &["src/a.c"], None);
    assert_eq!(linted.found.len(), 1, "{:?}", linted.found);
    assert_eq!(linted.found[0].2, 1);
}

#[test]
fn an_unknown_flag_after_xclang_does_not_take_the_next_one_with_it() {
    let user = [b"#include \"dep.h\"\n", BUG].concat();
    let (_dir, root) = project(&[("a.c", &user), ("inc/dep.h", b"#define P\n")]);
    for flags in [
        &["-Iinc", "-DQ", "-Xclang", "-no-opaque-pointers"][..],
        &["-DQ", "-Xclang", "-no-opaque-pointers", "-I", "inc"],
        &["-Iinc", "-Xclang", "-fnosuch", "-D", "Q"],
        &["-Iinc", "-DQ", "-Xclang", "-fdebug-compilation-dir=."],
    ] {
        listed(&root, "a.c", flags);
        let linted = lint(&root, &["a.c"], None);
        clean(&linted);
        assert_eq!(linted.lines(RULE, "a.c"), [3], "{flags:?}");
    }
}

#[test]
fn a_database_with_text_after_its_list_is_used() {
    let (_dir, root) = project(&[("a.c", BUG)]);
    listed(&root, "a.c", &["-DQ"]);
    let path = root.join("compile_commands.json");
    let text = std::fs::read_to_string(&path).unwrap();
    for after in ["]", "\n[]\n", ",{\"directory\""] {
        std::fs::write(&path, format!("{text}{after}")).unwrap();
        let linted = lint(&root, &["."], None);
        clean(&linted);
        assert_eq!(linted.lines(RULE, "a.c"), [2], "{after}");
    }
}

#[test]
fn a_standard_of_the_other_language_does_not_change_the_language() {
    let c = b"int f(void) { int class = 1; void *v = 0; int *p = v; return class + (p == v); }\n";
    let cpp = b"class A { public: int n = 0; };\n";
    let (_dir, root) = project(&[("a.c", c), ("a.h", c), ("b.cpp", cpp)]);
    for standard in ["-std=c++17", "-std=c11"] {
        std::fs::write(root.join("compile_flags.txt"), standard).unwrap();
        clean(&lint(&root, &["."], None));
    }
    std::fs::remove_file(root.join("compile_flags.txt")).unwrap();
    for (file, standard) in [("a.c", "-std=c++17"), ("b.cpp", "-std=c11")] {
        listed(&root, file, &[standard]);
        clean(&lint(&root, &[file], None));
    }
}

#[test]
fn a_dollar_in_a_folder_hides_nothing() {
    let main =
        b"#include \"d.h\"\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let (dir, root) = project(&[("src/a$b/a.c", main), ("src/inc/d.h", b"#define P\n")]);
    let folder = root.join("src/a$b");
    let entry = serde_json::json!([{
        "directory": dunce::simplified(&folder),
        "file": "a.c",
        "arguments": ["cc", "-I../inc", "-Xclang", "-fnosuch=$x", "-c", "a.c"],
    }]);
    std::fs::write(root.join("compile_commands.json"), entry.to_string()).unwrap();
    let cache = dir.path().join("cache");
    let run = || lint(&root, &["src/a$b/a.c"], Some(&cache));
    clean(&run());
    std::fs::write(root.join("src/inc/d.h"), "#define P\n#define Q\n").unwrap();
    let linted = run();
    clean(&linted);
    assert_eq!(linted.lines(RULE, "src/a$b/a.c"), [3]);
}

#[test]
fn a_found_folder_may_start_with_a_sign() {
    for folder in ["@native", "$native", "#native", "a native"] {
        let header = format!("{folder}/u.h");
        let (_dir, root) = project(&[
            ("src/a.c", b"#include \"u.h\"\n#include \"good.h\"\nU a;\n"),
            (&header, b"typedef int U;\n"),
            ("inc/good.h", b"#define P\n"),
        ]);
        clean(&lint(&root, &["src/a.c"], None));
    }
}

#[test]
fn a_standard_passed_on_to_clang_leaves_the_other_flags_whole() {
    let main =
        b"#include \"d.h\"\n#ifdef Q\nint q(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let (_dir, root) = project(&[("a.c", main), ("inc/d.h", b"#define P\n")]);
    for given in [
        ["-DQ", "-Iinc", "-Xclang", "-std=c++17"],
        ["-Xclang", "-std=c++17", "-Iinc", "-DQ"],
    ] {
        listed(&root, "a.c", &given);
        let linted = lint(&root, &["a.c"], None);
        clean(&linted);
        assert_eq!(linted.lines(RULE, "a.c"), [3]);
    }
}

#[test]
fn a_header_filter_sees_a_found_folder_as_written() {
    let header = b"static inline int h(void) { return (int)sizeof(sizeof(int)); }\n";
    let (_dir, root) = project(&[
        (
            "src/a.c",
            b"#include \"h.h\"\nint a(void) { return h(); }\n",
        ),
        ("inc/h.h", header),
        (
            ".clang-tidy",
            b"Checks: bugprone-*\nHeaderFilterRegex: '^inc[/\\\\]'\n",
        ),
    ]);
    let linted = lint(&root, &["src/a.c"], None);
    assert_eq!(linted.lines(RULE, "inc/h.h"), [1]);
}

#[test]
fn a_header_of_objective_c_and_cpp_is_read_in_the_language_that_shows_the_most() {
    let class = "#import <Own/Missing.h>\n@interface A\n- (int)a;\n@end\n";
    let size = "inline unsigned long size() { return sizeof(sizeof(int)); }\n";
    let space = format!("{class}namespace own {{\n{size}}}\n");
    let guarded = format!("{class}#ifdef __cplusplus\n{size}#endif\n");
    let defined = format!("{class}#if defined(__cplusplus)\n{size}#endif\n");
    let plain = format!("@class A;\n#ifdef __cplusplus\n#else\n{size}#endif\n").replace(
        "inline unsigned long size()",
        "static inline unsigned long size(void)",
    );
    let list = "#import <vector>\n#import <Own/Missing.h>\n@class B;\n";
    let (_dir, root) = project(&[
        ("a.h", space.as_bytes()),
        ("b.h", guarded.as_bytes()),
        ("c.h", defined.as_bytes()),
        ("d.h", list.as_bytes()),
        ("e.h", plain.as_bytes()),
    ]);
    let linted = lint(&root, &["."], None);
    for name in ["a.h", "b.h", "c.h"] {
        assert_eq!(
            linted.lines("clang-tidy/bugprone-sizeof-expression", name),
            [6],
            "{name}"
        );
    }
    assert_eq!(
        linted.lines("clang-tidy/bugprone-sizeof-expression", "e.h"),
        [4]
    );
    let missing: Vec<_> = linted
        .errors()
        .into_iter()
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect();
    assert_eq!(missing, [("a.h", 1), ("b.h", 1), ("c.h", 1), ("d.h", 2)]);
}

#[test]
fn a_header_is_not_read_in_a_language_that_clang_gives_up_on() {
    let library: Vec<_> = (0..30)
        .map(|part| format!("namespace n{part} {{ class C {{ int a; }}; }}\n"))
        .collect();
    let library = format!("#pragma once\n{}", library.concat());
    let header = "#import <vector>\n#import <Own/Missing.h>\n@class B;\n";
    let (_dir, root) = project(&[("own.h", header.as_bytes())]);
    let (_library, folder) = project(&[("vector", library.as_bytes())]);
    let config = format!(
        "Checks: 'bugprone-*'\nExtraArgs: ['--target=x86_64-pc-windows-msvc', '-isystem{}']\n",
        folder.to_string_lossy().replace('\\', "/")
    );
    std::fs::write(root.join(".clang-tidy"), config).unwrap();
    let linted = lint(&root, &["."], None);
    let missing: Vec<_> = linted
        .errors()
        .into_iter()
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect();
    assert_eq!(missing, [("own.h", 2)]);
}

const LACKING: &str = "static int helper(int a);\ninline int twice(int a);\ninline int used(int a) { return helper(a) + twice(a); }\n";

const DEFINING: &str = "#include \"part.h\"\nstatic int helper(int a) { return a; }\ninline int twice(int a) { return 2 * a; }\nint all(void) { return used(1); }\n";

fn lacking(files: &[(&str, &[u8])]) -> Vec<(String, u64)> {
    let (_dir, root) = project(files);
    let linted = lint(&root, &["part.h"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    let found = linted.found.into_iter();
    found
        .filter(|(rule, _, _)| rule.starts_with("clang-tidy/clang-diagnostic-undefined-"))
        .map(|(_, path, line)| (path, line))
        .collect()
}

#[test]
fn a_function_that_only_the_includer_defines_is_no_warning_in_the_header() {
    let both = vec![("part.h".to_owned(), 1), ("part.h".to_owned(), 2)];
    let missing = "#include \"part.h\"\nint all(void) { return used(1); }\n";
    let broken = format!("#include \"nowhere.h\"\n{DEFINING}");
    let left_out = "#ifdef NEVER\n#include \"part.h\"\n#endif\nint none;\n";
    let part = ("part.h", LACKING.as_bytes());
    let one = |text: &str| lacking(&[part, ("whole.cpp", text.as_bytes())]);
    assert_eq!(one(DEFINING), []);
    assert_eq!(one(missing), both);
    assert_eq!(one(&broken), both);
    assert_eq!(one(left_out), both);
    assert_eq!(
        lacking(&[
            part,
            ("a.cpp", left_out.as_bytes()),
            ("b.cpp", left_out.as_bytes()),
            ("c.cpp", left_out.as_bytes()),
            ("d.cpp", DEFINING.as_bytes()),
        ]),
        []
    );
}

#[test]
fn a_function_that_nobody_defines_stays_a_warning_in_a_header_of_the_header() {
    let part = "#include \"decl.h\"\ninline int used(int a) { return helper(a); }\n";
    let found = lacking(&[
        ("decl.h", b"#pragma once\nstatic int helper(int a);\n"),
        ("part.h", part.as_bytes()),
        (
            "a.cpp",
            b"#include \"part.h\"\nint all() { return used(1); }\n",
        ),
    ]);
    assert_eq!(found, [("decl.h".to_owned(), 2)]);
}
#[test]
fn the_macros_of_a_header_are_not_called_unused() {
    const UNUSED: &str = "clang-tidy/clang-diagnostic-unused-macros";
    let header = b"#ifndef PART_H\n#define PART_H\n#define SIZE 4\nstatic inline int part(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let flags = ["-Wunused-macros", "-Werror"];
    for place in ["compile_commands.json", "compile_flags.txt", ".clang-tidy"] {
        let (_dir, root) = project(&[
            ("src/part.h", header),
            (
                "src/main.c",
                b"#include \"part.h\"\n#define LEFT 1\nint m(void) { return part(); }\n",
            ),
        ]);
        match place {
            "compile_commands.json" => listed(&root, "src/main.c", &flags),
            "compile_flags.txt" => std::fs::write(root.join(place), flags.join("\n")).unwrap(),
            _ => {
                let config = "Checks: 'bugprone-*'\nExtraArgs: ['-Weverything', '-Werror']\n";
                std::fs::write(root.join(place), config).unwrap();
            }
        }
        let linted = lint(&root, &["."], None);
        clean(&linted);
        assert_eq!(
            linted.lines(UNUSED, "src/part.h"),
            Vec::<u64>::new(),
            "{place}"
        );
        assert_eq!(linted.lines(UNUSED, "src/main.c"), [2], "{place}");
        assert_eq!(linted.lines(RULE, "src/part.h"), [4], "{place}");
    }
}

#[test]
fn a_namespace_alias_of_a_header_is_not_called_unused() {
    const UNUSED: &str = "clang-tidy/misc-unused-alias-decls";
    let header = "#pragma once\nnamespace longer {}\nnamespace part = longer;\ninline int part_size() { return (int)sizeof(sizeof(int)); }\n";
    let source = "#include \"part.hpp\"\nnamespace left = longer;\n";
    let config = "Checks: 'bugprone-*,misc-*'\nWarningsAsErrors: '*'\n";
    let (_dir, root) = project(&[
        ("src/part.hpp", header.as_bytes()),
        ("src/main.cpp", source.as_bytes()),
        (".clang-tidy", config.as_bytes()),
    ]);
    for database in [false, true] {
        if database {
            listed(&root, "src/main.cpp", &[]);
        }
        let linted = lint(&root, &["."], None);
        clean(&linted);
        assert_eq!(
            linted.lines(UNUSED, "src/part.hpp"),
            Vec::<u64>::new(),
            "{database}"
        );
        assert_eq!(linted.lines(UNUSED, "src/main.cpp"), [2], "{database}");
        assert_eq!(linted.lines(RULE, "src/part.hpp"), [4], "{database}");
    }
}

#[test]
fn extra_args_of_the_config_do_not_bring_the_unused_macros_of_a_header_back() {
    const UNUSED: &str = "clang-tidy/clang-diagnostic-unused-macros";
    let header = "#ifndef PART_H\n#define PART_H\n#ifndef WITH\n#error built without WITH\n#endif\n#define SIZE 4\nstatic inline int part(void) { return (int)sizeof(sizeof(int)); }\n#endif\n";
    let source = "#include \"part.h\"\n#define LEFT 1\nint m(void) { return part(); }\n";
    let config = "Checks: 'bugprone-*,misc-unused-alias-decls'\nExtraArgs: ['-DWITH', '-Wunused-macros', '-Werror=unused-macros']\n";
    let alias = "#pragma once\nnamespace longer {}\nnamespace part = longer;\n#define WIDE 4\ninline int wide() { return (int)sizeof(sizeof(int)); }\n";
    let commands = [
        None,
        Some(["cc", "-c", "src/main.c"].as_slice()),
        Some(["cc", "-c", "--", "src/main.c"].as_slice()),
    ];
    for database in commands {
        let (dir, root) = project(&[
            ("src/part.h", header.as_bytes()),
            ("src/late.hpp", alias.as_bytes()),
            ("src/main.c", source.as_bytes()),
            (".clang-tidy", config.as_bytes()),
        ]);
        if let Some(arguments) = database {
            let entry = serde_json::json!([{
                "directory": dunce::simplified(&root),
                "file": "src/main.c",
                "arguments": arguments,
            }]);
            std::fs::write(root.join("compile_commands.json"), entry.to_string()).unwrap();
        }
        let cache = dir.path().join("cache");
        for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
            let linted = lint(&root, &["."], cache);
            clean(&linted);
            assert_eq!(places(&linted, UNUSED), [("src/main.c", 2)], "{database:?}");
            assert_eq!(
                places(&linted, "clang-tidy/misc-unused-alias-decls"),
                [],
                "{database:?}"
            );
            assert_eq!(
                places(&linted, RULE),
                [("src/late.hpp", 5), ("src/part.h", 7)],
                "{database:?}"
            );
        }
    }
}

#[test]
fn an_alias_of_a_header_is_not_called_unused_when_the_checks_are_named_in_the_settings_of_rasp() {
    let header = "#pragma once\nnamespace longer {}\nnamespace part = longer;\n";
    let source = "#include \"part.hpp\"\nnamespace left = longer;\n";
    let (_dir, root) = project(&[
        ("src/part.hpp", header.as_bytes()),
        ("src/main.cpp", source.as_bytes()),
        (
            "rasp.toml",
            b"[lint.cpp]\nchecks = \"-*,misc-unused-alias-decls\"\n",
        ),
    ]);
    let linted = lint(&root, &["."], None);
    clean(&linted);
    assert_eq!(
        places(&linted, "clang-tidy/misc-unused-alias-decls"),
        [("src/main.cpp", 2)]
    );
}
