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
    let arguments: Vec<&str> = std::iter::once("cc")
        .chain(flags.iter().copied())
        .chain(["-c", file])
        .collect();
    serde_json::json!({ "directory": dunce::simplified(folder), "file": file, "arguments": arguments })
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
    assert!(linted.unread().is_empty(), "{:?}", linted.unread());
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
}

fn check_unusable(database: Option<&str>, why: &str) {
    let user = [b"#ifndef WITH\n#error built without WITH\n#endif\n", USER].concat();
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", &user),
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
                &["-I", "../inc", "-DWITH"],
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
                "and without a command it does not compile (src/user.c:2: built without WITH)"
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
            "clang-tidy could not use build/compile_commands.json: it has no command that fits, so 1 file had to be read without a command"
        ]
    );
    assert_eq!(linted.code, Some(0));
}

#[test]
fn a_folder_that_appears_later_makes_the_database_work_again() {
    let user = [b"#ifndef WITH\n#error built without WITH\n#endif\n", USER].concat();
    let (dir, root) = project(&[("inc/dep.h", DEP), ("src/user.c", &user)]);
    let build = dir.path().join("a build");
    let include = format!("-I{}", root.join("inc").display());
    let file = root.join("src/user.c");
    write(
        &root,
        NAME,
        &[entry(
            &build,
            &file.to_string_lossy(),
            &[&include, "-DWITH"],
        )],
    );
    let cache = dir.path().join("cache");
    let linted = lint(&root, &["."], Some(&cache));
    assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
    std::fs::create_dir_all(&build).unwrap();
    let linted = lint(&root, &["."], Some(&cache));
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 6)]);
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
fn a_cpp_header_beside_a_listed_c_file_is_read_as_cpp_when_no_listed_file_includes_it() {
    let header = "#include <cstddef>\nnamespace net {\ninline std::size_t slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n}\n";
    let (dir, root) = project(&[
        ("src/listed.c", OTHER),
        ("net/part.h", header.as_bytes()),
        (
            "net/part.cpp",
            b"#include \"part.h\"\n#include \"gone.h\"\n",
        ),
    ]);
    write(
        &root,
        "build/compile_commands.json",
        &[entry(&root, "src/listed.c", &[])],
    );
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["net/part.h"], cache);
        clean(&linted);
        assert_eq!(places(&linted), [("net/part.h", 4)]);
    }
}

#[test]
fn extra_args_of_the_config_reach_a_file_the_database_leaves_out() {
    let text = "#include \"dep.h\"\n#ifndef WITH\n#error built without WITH\n#endif\n#if WIDE != 2\n#error the config comes last\n#endif\nstatic inline int part(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n";
    let class = format!("{text}class Shape {{}};\n");
    let config = "Checks: '-*,bugprone-assignment-in-if-condition'\nExtraArgs: ['-DWITH', '-UWIDE', '-DWIDE=2']\n";
    let left_out = [
        ("src/late.c", text),
        ("src/late.cpp", &class),
        ("src/late.h", text),
        ("src/late.hpp", &class),
        ("src/-late.c", text),
    ];
    let files: Vec<(&str, &[u8])> = left_out
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .chain([
            ("inc/dep.h", DEP),
            (".clang-tidy", config.as_bytes()),
            ("src/user.c", text.as_bytes()),
        ])
        .collect();
    let (dir, root) = project(&files);
    let flags = ["-I", "inc", "-DWIDE=1"];
    let mut ended = entry(&root, "src/user.c", &flags);
    ended["arguments"] =
        serde_json::json!(["cc", "-I", "inc", "-DWIDE=1", "-c", "--", "src/user.c"]);
    for (at, entry) in [entry(&root, "src/user.c", &flags), ended]
        .into_iter()
        .enumerate()
    {
        write(&root, "build/compile_commands.json", &[entry]);
        let cache = dir.path().join(format!("cache {at}"));
        for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
            let linted = lint(&root, &["."], cache);
            clean(&linted);
            assert_eq!(
                places(&linted),
                [
                    ("src/-late.c", 9),
                    ("src/late.c", 9),
                    ("src/late.cpp", 9),
                    ("src/late.h", 9),
                    ("src/late.hpp", 9),
                    ("src/user.c", 9)
                ]
            );
            assert_eq!(linted.code, Some(0));
        }
    }
}

#[test]
fn extra_args_of_the_config_reach_a_file_that_clang_cl_compiles() {
    let text = "#ifndef WITH\n#error built without WITH\n#endif\nint part(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";
    let config = b"Checks: '-*,bugprone-assignment-in-if-condition'\nExtraArgs: ['-DWITH']\n";
    let (_dir, root) = project(&[
        (".clang-tidy", config),
        ("src/late.c", text.as_bytes()),
        ("src/late.cpp", text.as_bytes()),
        ("src/user.c", text.as_bytes()),
    ]);
    let mut entry = entry(&root, "src/user.c", &[]);
    entry["arguments"] = serde_json::json!(["clang-cl", "-c", "--", "src/user.c"]);
    write(&root, NAME, &[entry]);
    let linted = lint(&root, &["."], None);
    clean(&linted);
    assert_eq!(
        places(&linted),
        [("src/late.c", 5), ("src/late.cpp", 5), ("src/user.c", 5)]
    );
}

#[cfg(unix)]
#[test]
fn a_clang_tidy_that_cannot_remove_an_argument_still_lints() {
    use std::os::unix::fs::PermissionsExt as _;

    let config = b"Checks: '-*,bugprone-assignment-in-if-condition'\nExtraArgs: ['-DWITH']\n";
    let (dir, root) = project(&[(".clang-tidy", config), ("src/user.c", OTHER)]);
    write(&root, NAME, &[entry(&root, "src/user.c", &[])]);
    let tidy = dir.path().join("clang-tidy");
    let script = r#"#!/bin/sh
for arg in "$@"; do
  case "$arg" in
    --removed-arg=*)
      echo "$0: Unknown command line argument '$arg'.  Try: '$0 --help'" >&2
      exit 1 ;;
  esac
done
echo "$PWD/src/user.c:2:9: warning: an assignment [bugprone-assignment-in-if-condition]"
"#;
    std::fs::write(&tidy, script).unwrap();
    std::fs::set_permissions(&tidy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let linted = support::lint_with(
        &root,
        &["."],
        None,
        &[("RASP_CLANG_TIDY", tidy.as_os_str())],
    );
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 2)]);
}

#[cfg(unix)]
#[test]
fn a_missing_cuda_is_not_asked_for_again_with_each_file() {
    use std::os::unix::fs::PermissionsExt as _;

    let cores = std::thread::available_parallelism().unwrap().get();
    let names: Vec<String> = (0..2 * cores)
        .map(|n| format!("src/kernel{n:04}.cu"))
        .collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), OTHER)).collect();
    let (dir, root) = project(&files);
    let tidy = dir.path().join("clang-tidy");
    let script = r#"#!/bin/sh
case "$*" in *--version*) echo "LLVM version 23.1.7"; exit 0 ;; esac
for file in "$@"; do case "$file" in *.cu) break ;; esac; done
case "$*" in
  *-nocudainc*)
    echo "$PWD/$file:2:9: warning: an assignment [bugprone-assignment-in-if-condition]" ;;
  *)
    echo "$file" >> "$0.log"
    echo "error: cannot find CUDA installation; provide its path via '--cuda-path' [clang-diagnostic-error]"
    exit 1 ;;
esac
"#;
    std::fs::write(&tidy, script).unwrap();
    std::fs::set_permissions(&tidy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let linted = support::lint_with(
        &root,
        &["."],
        None,
        &[("RASP_CLANG_TIDY", tidy.as_os_str())],
    );
    let want: Vec<(&str, u64)> = names.iter().map(|name| (name.as_str(), 2)).collect();
    assert_eq!(places(&linted), want);
    let asked = std::fs::read_to_string(dir.path().join("clang-tidy.log")).unwrap();
    assert!(asked.lines().count() <= cores, "{asked}");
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
    for foreign in [
        &["-fno-such-pass", "--other-magic", "-mno-such"][..],
        &["-Werror", "-Wlogical-op", "-fno-gcse", "-stdlib=nothing"],
    ] {
        let flags = [&["-I", "inc", "-Wno-error=parentheses"], foreign].concat();
        let entries = ["src/user.c", "src/fine.c"].map(|file| entry(&root, file, &flags));
        write(&root, NAME, &entries);
        let linted = lint(&root, &["."], None);
        clean(&linted);
        assert_eq!(places(&linted), [("src/user.c", 3)], "{foreign:?}");
    }
}

#[test]
fn a_command_clang_follows_in_part_keeps_its_findings_and_is_named() {
    let (_dir, root) = project(&[("inc/dep.h", DEP), ("src/user.c", USER)]);
    let flags = ["-I", "inc", "-fsanitize=nothing"];
    write(&root, NAME, &[entry(&root, "src/user.c", &flags)]);
    let linted = lint(&root, &["src/user.c"], None);
    assert_eq!(places(&linted), [("src/user.c", 3)]);
    assert_eq!(
        linted.failed,
        [
            "clang-tidy could not lint src/user.c: unsupported argument 'nothing' to option '-fsanitize='"
        ]
    );
    assert_eq!(linted.code, Some(2));
}

#[test]
fn the_flags_of_compile_flags_txt_are_used() {
    let user = [b"#ifndef WITH\n#error built without WITH\n#endif\n", USER].concat();
    let (dir, root) = project(&[
        ("inc/dep.h", DEP),
        ("src/user.c", &user),
        ("compile_flags.txt", b"-Iinc\r\n\n  -DWITH  \n"),
    ]);
    let cache = dir.path().join("cache");
    let linted = lint(&root, &["."], Some(&cache));
    clean(&linted);
    assert_eq!(places(&linted), [("src/user.c", 6)]);
    std::fs::write(root.join("compile_flags.txt"), "-Iinc\n").unwrap();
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

#[test]
fn headers_of_the_project_are_found_without_a_database() {
    let deep = b"#pragma once\n#include <net/dep.h>\nstatic inline int deep(int a) {\n  if (a = 1) return DEP;\n  return 3;\n}\n";
    let user = "#include <string.h>\n#include \"net/deep.h\"\n#include \"values.def\"\nint slip(const char *a) {\n  int size = strlen(a);\n  if (size = 1) return DEP + deep(1);\n  return VALUE;\n}\n";
    let (dir, root) = project(&[
        ("lib/a folder/include/net/dep.h", DEP),
        ("lib/a folder/include/net/deep.h", deep),
        ("lib/a folder/compat/string.h", b"#error not the string.h of the system\n"),
        ("data/values.def", b"#define VALUE 3\n"),
        ("src/user.c", user.as_bytes()),
        ("src/mark.c", b"\xEF\xBB\xBF#include \"net/deep.h\"\r\nint mark(int a) {\r\n  if (a = 1) return DEP;\r\n  return 3;\r\n}"),
    ]);
    let cache = dir.path().join("cache");
    let args = [
        "src/user.c",
        "src/mark.c",
        "lib/a folder/include/net/deep.h",
    ];
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &args, cache);
        clean(&linted);
        assert_eq!(
            places(&linted),
            [
                ("lib/a folder/include/net/deep.h", 4),
                ("src/mark.c", 3),
                ("src/user.c", 6)
            ]
        );
    }
}

#[test]
fn a_header_in_angles_is_found_when_another_one_is_nowhere() {
    let (_dir, root) = project(&[
        (
            "lib/part.h",
            b"#include \"gone/first.h\"\nint part(void);\n",
        ),
        ("main.c", b"#include <lib/part.h>\nint m(void);\n"),
    ]);
    let linted = lint(&root, &["main.c"], None);
    let errors: Vec<_> = linted
        .errors()
        .into_iter()
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect();
    assert_eq!(errors, [("lib/part.h", 1)]);
}

#[test]
fn a_header_with_two_equally_near_places_is_not_guessed() {
    let (dir, root) = project(&[
        ("one/net/dep.h", DEP),
        ("two/net/dep.h", b"#define DEP 5\n"),
        (
            "src/user.c",
            b"#include \"net/dep.h\"\nint user(void) { return DEP; }\n",
        ),
    ]);
    let cache = dir.path().join("cache");
    let errors = || lint(&root, &["src/user.c"], Some(&cache)).errors().len();
    assert_eq!(errors(), 1);
    std::fs::remove_file(root.join("two/net/dep.h")).unwrap();
    assert_eq!(errors(), 0, "the cache kept the error");
    std::fs::write(root.join("two/net/dep.h"), "#define DEP 5\n").unwrap();
    assert_eq!(errors(), 1, "the cache kept the guess");
}

#[test]
fn a_found_header_that_does_not_fit_keeps_the_first_error() {
    let (_dir, root) = project(&[
        ("tests/fake/config.h", b"#error only for the tests\n"),
        (
            "src/user.c",
            b"#include \"config.h\"\n#include <gone.h>\nint user(void) { return 1; }\n",
        ),
    ]);
    let linted = lint(&root, &["src/user.c"], None);
    let errors: Vec<_> = linted
        .errors()
        .iter()
        .map(|(_, path, line)| (path.as_str(), *line))
        .collect();
    assert_eq!(errors, [("src/user.c", 1)], "{:?}", linted.found);
}

#[test]
fn a_source_that_another_source_includes_is_read_through_it() {
    let part = b"static int part(size_t a) {\n  if (a = 1) return LIMIT;\n  return 3;\n}\n";
    let (_dir, root) = project(&[
        ("src/part.c", part),
        (
            "src/whole.c",
            b"#include <stddef.h>\n#define LIMIT 4\n#include \"part.c\"\nint whole(void) { return part(1); }\n",
        ),
        ("src/alone.c", b"int alone(void) { return LIMIT; }\n"),
    ]);
    let linted = lint(&root, &["."], None);
    assert_eq!(places(&linted), [("src/part.c", 2)]);
    let errors = linted.errors();
    assert_eq!(errors.len(), 1, "{:?}", linted.found);
    assert_eq!(errors[0].1, "src/alone.c");
}

#[test]
fn a_file_with_many_errors_of_a_check_is_read_to_its_end() {
    let wrong = "int *f(void) {\n  long a = 0;\n  return a;\n}\n";
    let text: String = (0..30)
        .map(|at| wrong.replace("f(void)", &format!("f{at}(void)")))
        .chain([String::from_utf8(OTHER.to_vec()).unwrap()])
        .collect();
    let (_dir, root) = project(&[("many.c", text.as_bytes())]);
    let linted = lint(&root, &["many.c"], None);
    clean(&linted);
    let conversions = linted.lines("clang-tidy/clang-diagnostic-int-conversion", "many.c");
    assert_eq!(conversions.len(), 30);
    assert_eq!(places(&linted), [("many.c", 122)]);
}

#[test]
fn a_file_with_many_compile_errors_is_read_to_its_end() {
    let text: Vec<String> = (0..30)
        .map(|at| format!("int f{at}(void) {{ return gone{at}; }}\n"))
        .collect();
    let text = text.concat();
    let cpp: Vec<String> = (0..30)
        .map(|at| format!("class C{at} {{ int f() {{ return gone{at}; }} }};\n"))
        .collect();
    let cpp = cpp.concat();
    let check = |files: &[(&str, &String)], database: Option<&str>| {
        let bytes: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(file, text)| (*file, text.as_bytes()))
            .collect();
        let (_dir, root) = project(&bytes);
        if let Some(file) = database {
            write(&root, NAME, &[entry(&root, file, &[])]);
        }
        let linted = lint(&root, &["."], None);
        for (file, _) in files {
            let told: Vec<u64> = linted
                .errors()
                .iter()
                .filter(|(_, path, _)| path == file)
                .map(|(_, _, line)| *line)
                .collect();
            assert_eq!(told, (1..=30).collect::<Vec<u64>>(), "{file}");
        }
    };
    check(&[("many.c", &text), ("listed.c", &text)], Some("listed.c"));
    check(&[("plain.h", &text)], None);
    check(&[("shape.h", &cpp), ("shape.hpp", &cpp)], None);
}

#[test]
fn a_standard_in_compile_flags_txt_applies_to_its_language_only() {
    let (_dir, root) = project(&[
        ("compile_flags.txt", b"-std=c++17\n"),
        ("old.c", OTHER),
        ("new.cpp", OTHER),
        ("plain.h", b"int f(int a);\n"),
        ("shape.h", SHAPE),
    ]);
    let linted = lint(&root, &["."], None);
    clean(&linted);
    assert_eq!(
        places(&linted),
        [("new.cpp", 2), ("old.c", 2), ("shape.h", 7)]
    );
    std::fs::write(root.join("compile_flags.txt"), "-xc++\n").unwrap();
    let linted = lint(&root, &["shape.h"], None);
    clean(&linted);
    assert!(
        linted
            .found
            .iter()
            .all(|(rule, _, _)| !rule.contains("pragma-once")),
        "{:?}",
        linted.found
    );
}

#[test]
fn a_build_folder_that_disappears_is_named_from_the_cache_too() {
    let (dir, root) = project(&[("src/other.c", OTHER)]);
    let build = dir.path().join("build");
    std::fs::create_dir_all(&build).unwrap();
    let file = root.join("src/other.c");
    write(
        &root,
        NAME,
        &[entry(&build, &file.to_string_lossy(), &["-DWITH"])],
    );
    let cache = dir.path().join("cache");
    clean(&lint(&root, &["."], Some(&cache)));
    std::fs::remove_dir_all(&build).unwrap();
    for _ in 0..2 {
        let linted = lint(&root, &["."], Some(&cache));
        assert_eq!(linted.failed.len(), 1);
        assert!(
            linted.failed[0].contains("names the folder"),
            "{:?}",
            linted.failed
        );
    }
}

#[test]
fn a_renamed_build_folder_does_not_move_findings_or_hide_changes() {
    let (dir, root) = project(&[("inc/dep.h", DEP), ("src/user.c", USER)]);
    for hidden in [
        "-ffile-compilation-dir=.",
        "-fdebug-compilation-dir=.",
        "-ffile-compilation-dir=/proc/self/cwd",
        "-fdebug-compilation-dir=/a place",
    ] {
        std::fs::write(root.join("inc/dep.h"), DEP).unwrap();
        write(
            &root,
            "build/compile_commands.json",
            &[entry(
                &root.join("build"),
                "../src/user.c",
                &["-I../inc", hidden],
            )],
        );
        let cache = dir.path().join("cache");
        let linted = lint(&root, &["."], Some(&cache));
        clean(&linted);
        assert_eq!(places(&linted), [("src/user.c", 3)]);
        std::fs::write(root.join("inc/dep.h"), "#define DEP 4\n#define if while\n").unwrap();
        assert_eq!(places(&lint(&root, &["."], Some(&cache))), []);
    }
}

#[test]
fn a_broken_database_is_named_when_clang_tidy_would_take_other_flags() {
    let (dir, root) = project(&[("other.c", OTHER), ("build/compile_commands.json", b"[{")]);
    for beside in [
        root.join("compile_flags.txt"),
        dir.path().join("compile_flags.txt"),
    ] {
        std::fs::write(&beside, "-DWITH\n").unwrap();
        let linted = lint(&root, &["."], None);
        assert_eq!(places(&linted), [("other.c", 2)]);
        assert_eq!(linted.failed.len(), 1);
        assert!(
            linted.failed[0].contains("build/compile_commands.json: it cannot be read"),
            "{:?}",
            linted.failed
        );
        std::fs::remove_file(beside).unwrap();
    }
}

#[test]
fn a_changed_response_file_is_seen() {
    let (dir, root) = project(&[("other.c", OTHER), ("flags.rsp", b"-Dif=while\n")]);
    write(&root, NAME, &[entry(&root, "other.c", &["@flags.rsp"])]);
    let cache = dir.path().join("cache");
    assert_eq!(places(&lint(&root, &["."], Some(&cache))), []);
    std::fs::write(root.join("flags.rsp"), "-DWITH\n").unwrap();
    assert_eq!(places(&lint(&root, &["."], Some(&cache))), [("other.c", 2)]);
}

#[test]
fn a_run_with_many_files_says_that_it_does_not_look_for_include_folders() {
    let (_dir, root) = project(&[
        (".clang-tidy", b"Checks: '-*,misc-redundant-expression'\n"),
        ("inc/dep.h", DEP),
        ("src/user.c", USER),
    ]);
    for file in 0..499 {
        std::fs::write(root.join(format!("src/{file}.c")), "\n").unwrap();
    }
    let limit = "rasp searches the project for them only when it lints at most 500 C and C++ files, and this run has 501";
    for (args, searched) in [(["src"], true), (["."], false)] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .args(args)
            .current_dir(&root)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = [output.stdout, output.stderr].concat();
        let text = String::from_utf8_lossy(&text);
        assert_eq!(text.contains("file not found"), !searched, "{text}");
        assert_eq!(text.contains(limit), !searched, "{text}");
    }
}

#[test]
fn a_file_read_without_a_broken_database_is_not_called_unlinted() {
    let (_dir, root) = project(&[("other.c", OTHER), ("compile_commands.json", b"[{")]);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--no-cache", "."])
        .current_dir(&root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("warning: clang-tidy could not use compile_commands.json: "),
        "{stderr}"
    );
    assert!(!stderr.contains("not linted"), "{stderr}");
    let printed = format!("{}{stderr}", String::from_utf8_lossy(&output.stdout));
    assert!(
        printed.contains("clang-tidy could not use its setup"),
        "{printed}"
    );
    assert!(!printed.contains("could not lint"), "{printed}");
}

#[test]
fn files_with_settings_of_their_own_are_counted_apart() {
    let (_dir, root) = project(&[
        (".clang-tidy", b"Checks: '-*,misc-redundant-expression'\n"),
        ("a/user.c", b"#include \"nowhere.h\"\n"),
        (
            "b/rasp.toml",
            b"[lint.cpp]\nchecks = \"-*,misc-misplaced-const\"\n",
        ),
    ]);
    std::fs::create_dir_all(root.join("b")).unwrap();
    for file in 0..501 {
        std::fs::write(root.join(format!("b/{file}.c")), "\n").unwrap();
    }
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(&root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    assert!(text.contains("'nowhere.h' file not found"), "{text}");
    assert!(!text.contains("rasp searches the project"), "{text}");
}
