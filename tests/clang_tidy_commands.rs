#[path = "support/clang_tidy.rs"]
mod support;

use std::path::Path;

use support::{Linted, lint, project};

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

const NAME: &str = "compile_commands.json";

const DEP: &[u8] = b"#pragma once\n#define DEP 4\nint dep(int a);\n";

const USER: &[u8] =
    b"#include \"dep.h\"\nint slip(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n";

const OTHER: &[u8] = b"int other(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

fn entry(folder: &Path, file: &str, flags: &[&str]) -> serde_json::Value {
    let arguments: Vec<&str> = ["cc"]
        .into_iter()
        .chain(flags.iter().copied())
        .chain(["-c", file])
        .collect();
    serde_json::json!({ "directory": folder, "file": file, "arguments": arguments })
}

fn write(root: &Path, rel: &str, entries: &[serde_json::Value]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_string(entries).unwrap()).unwrap();
}

fn places(linted: &Linted) -> Vec<(&str, u64)> {
    linted
        .found
        .iter()
        .filter(|(rule, _, _)| rule == RULE)
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect()
}

fn clean(linted: &Linted) {
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
}

fn check_unusable(database: Option<&str>, why: &str) {
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", USER),
        ("src/other.c", OTHER),
    ]);
    match database {
        Some(text) => std::fs::write(root.join(NAME), text).unwrap(),
        None => write(
            &root,
            NAME,
            &[entry(
                &dir.path().join("gone"),
                "src/user.c",
                &["-I", "../inc"],
            )],
        ),
    }
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        assert_eq!(places(&linted), [("src/other.c", 2)], "{why}");
        assert!(linted.errors().is_empty(), "{why}: {:?}", linted.found);
        let [file, all] = &linted.failed[..] else {
            panic!("{why}: {:?}", linted.failed)
        };
        assert!(
            file.starts_with(&format!(
                "clang-tidy could not lint src/user.c: {NAME} {why}"
            )),
            "{file}"
        );
        assert!(
            file.ends_with(
                "and without a command it does not compile (src/user.c:1: 'dep.h' file not found)"
            ),
            "{file}"
        );
        assert!(
            all.starts_with(&format!("clang-tidy could not use {NAME}: it {why}")),
            "{all}"
        );
        assert!(
            all.ends_with(
                "so 3 files had to be read without a command, and 1 of them could not be checked"
            ),
            "{all}"
        );
        assert_eq!(linted.code, Some(2), "{why}");
    }
}

#[test]
fn a_database_without_commands_is_named() {
    check_unusable(Some("[]"), "has no command that fits");
}

#[test]
fn a_database_that_is_not_json_is_named() {
    check_unusable(Some(""), "cannot be read (");
    check_unusable(Some("[{"), "cannot be read (");
    check_unusable(Some("{\"a\": 1}"), "cannot be read (");
}

#[test]
fn a_database_of_another_machine_is_named() {
    check_unusable(None, "names the folder ");
}

#[test]
fn files_that_need_no_command_are_checked_and_the_empty_database_is_a_warning() {
    let (_dir, root) = project(&[("other.c", OTHER), ("build/compile_commands.json", b"[]")]);
    let linted = lint(&root, &["."], None);
    assert_eq!(linted.lines(RULE, "other.c"), [2]);
    assert_eq!(
        linted.failed,
        [
            "clang-tidy could not lint build/compile_commands.json: it has no command that fits, so 1 file had to be read without a command"
        ]
    );
    assert_eq!(linted.code, Some(0));
}

#[test]
fn a_folder_that_appears_later_makes_the_database_work_again() {
    let (dir, root) = project(&[("inc/dep.h", DEP), ("src/user.c", USER)]);
    let build = dir.path().join("a build");
    let include = format!("-I{}", root.join("inc").display());
    let file = root.join("src/user.c");
    write(
        &root,
        NAME,
        &[entry(&build, &file.to_string_lossy(), &[&include])],
    );
    let cache = dir.path().join("cache");
    let linted = lint(&root, &["."], Some(&cache));
    assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
    std::fs::create_dir(&build).unwrap();
    let linted = lint(&root, &["."], Some(&cache));
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 3)]);
}

#[test]
fn a_file_the_database_leaves_out_takes_the_flags_of_its_neighbour() {
    let header = "#include \"dep.h\"\n#ifndef WITH\n#error built without WITH\n#endif\nstatic inline int part(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n";
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", USER),
        ("src/late.c", USER),
        ("src/late.h", header.as_bytes()),
    ]);
    write(
        &root,
        "build/compile_commands.json",
        &[entry(&root, "src/user.c", &["-I", "inc", "-DWITH"])],
    );
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        clean(&linted);
        assert_eq!(
            places(&linted),
            [("src/late.c", 3), ("src/late.h", 6), ("src/user.c", 3)]
        );
    }
}

#[test]
fn findings_of_a_database_with_paths_from_the_build_folder_are_placed_in_the_project() {
    let part = "HIDDEN int part(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n";
    let mark: Vec<u8> =
        "\u{feff}static int wide(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
    let user = "#include \"dep.h\"\n#define HIDDEN static\n#include \"part.inl\"\n#include \"wide.h\"\nint slip(int a) {\n  if (a = 1) return part(a) + wide(a);\n  return 3;\n}\n";
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("inc/part.inl", part.as_bytes()),
        ("inc/wide.h", &mark),
        ("src/user.c", user.as_bytes()),
    ]);
    write(
        &root,
        "build/compile_commands.json",
        &[entry(&root.join("build"), "../src/user.c", &["-I../inc"])],
    );
    let cache = dir.path().join("cache");
    for (args, cache) in [
        (&["."][..], None),
        (&["."], Some(cache.as_path())),
        (&["."], Some(cache.as_path())),
    ] {
        let linted = lint(&root, args, cache);
        clean(&linted);
        assert_eq!(
            places(&linted),
            [("inc/part.inl", 2), ("inc/wide.h", 2), ("src/user.c", 6)]
        );
    }
    std::fs::write(
        root.join("inc/dep.h"),
        "#pragma once\n#define DEP 4\n#define if while\n",
    )
    .unwrap();
    assert!(
        places(&lint(&root, &["."], Some(&cache))).is_empty(),
        "a changed header was not seen"
    );
    assert_eq!(std::fs::read(root.join("inc/wide.h")).unwrap(), mark);
}

#[test]
fn flags_that_only_another_compiler_knows_are_left_out() {
    let (_dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", USER),
        (
            "src/fine.c",
            b"#include \"dep.h\"\nint fine(void) { return DEP; }\n",
        ),
    ]);
    let flags = ["-I", "inc", "-fno-such-pass", "--other-magic", "-mno-such"];
    let entries = ["src/user.c", "src/fine.c"].map(|file| entry(&root, file, &flags));
    write(&root, NAME, &entries);
    let linted = lint(&root, &["."], None);
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 3)]);
}

#[test]
fn a_command_clang_cannot_follow_is_named_beside_its_findings() {
    let (_dir, root) = project(&[("inc/dep.h", DEP), ("src/user.c", USER)]);
    let flags = [
        "-I",
        "inc",
        "--target=x86_64-linux-gnu",
        "-mthumb-interwork",
        "-march=nothing",
    ];
    write(&root, NAME, &[entry(&root, "src/user.c", &flags)]);
    let linted = lint(&root, &["src/user.c"], None);
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.found);
    assert!(
        linted.failed[0].starts_with("clang-tidy could not lint src/user.c: "),
        "{:?}",
        linted.failed
    );
    assert_eq!(linted.code, Some(2));
}

#[test]
fn the_flags_of_compile_flags_txt_are_used() {
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", USER),
        ("compile_flags.txt", b"-Iinc\r\n\n  -DWITH  \n"),
    ]);
    let cache = dir.path().join("cache");
    let linted = lint(&root, &["."], Some(&cache));
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 3)]);
    std::fs::write(root.join("compile_flags.txt"), "-Inowhere\n").unwrap();
    assert_eq!(lint(&root, &["."], Some(&cache)).errors().len(), 1);
}

const SHAPE: &[u8] = b"#pragma once\n#include <string>\nclass Shape {\n public:\n  std::string name;\n  int slip(int a) {\n    if (a = 1) return 2;\n    return 3;\n  }\n};\n";

#[test]
fn a_cpp_header_named_h_is_read_as_cpp() {
    let old = b"#ifdef __cplusplus\nextern \"C\" {\n#endif\nstatic inline int *old(int class) {\n  void *p = 0;\n  if (class = 1) return p;\n  return p;\n}\n#ifdef __cplusplus\n}\n#endif\n";
    let (dir, root) = project(&[
        ("inc/shape.h", SHAPE),
        ("inc/lonely shape.h", SHAPE),
        ("inc/old.h", old),
        ("src/shape.cpp", b"#include \"../inc/shape.h\"\n"),
    ]);
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        clean(&linted);
        assert_eq!(
            places(&linted),
            [
                ("inc/lonely shape.h", 7),
                ("inc/old.h", 6),
                ("inc/shape.h", 7)
            ]
        );
    }
}

#[test]
fn a_header_that_needs_its_includer_is_read_through_it() {
    let header =
        b"static inline int need(size_t a) {\n  if (a = 1) return LIMIT;\n  return 3;\n}\n";
    let user = "#include <stddef.h>\n#define LIMIT 4\n#include \"need.h\"\nint user(void) { return need(1); }\n";
    let (dir, root) = project(&[("need.h", header), ("user.c", user.as_bytes())]);
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["need.h"], cache);
        clean(&linted);
        assert_eq!(linted.lines(RULE, "need.h"), [2]);
    }
    std::fs::write(root.join("user.c"), user.replace("#define LIMIT 4\n", "")).unwrap();
    let linted = lint(&root, &["need.h"], Some(&cache));
    assert!(
        !linted.errors().is_empty(),
        "a changed includer was not seen"
    );
    std::fs::write(root.join("another.c"), user).unwrap();
    clean(&lint(&root, &["need.h"], Some(&cache)));
}

#[test]
fn a_header_with_a_real_error_keeps_it() {
    let (_dir, root) = project(&[
        ("odd.h", b"int odd(int a) { return b; }\n"),
        ("odd.c", b"#include \"odd.h\"\n"),
        (
            "shape.h",
            b"#include <string>\nclass Shape { std::string name() { return b; } };\n",
        ),
    ]);
    let linted = lint(&root, &["."], None);
    assert_eq!(linted.code, Some(1));
    let mut places: Vec<(&str, u64)> = linted
        .errors()
        .iter()
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect();
    places.dedup();
    assert_eq!(places, [("odd.h", 1), ("shape.h", 2)]);
}
