#[path = "support/clang_tidy.rs"]
mod support;

use support::{Linted, lint, project};

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

fn whole(folder: &str) -> String {
    WHOLE.replace("parts", folder)
}

fn utf16(text: &str, bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    format!("\u{feff}{text}")
        .encode_utf16()
        .flat_map(bytes)
        .collect()
}

#[test]
fn headers_with_an_extension_clang_does_not_know_are_linted() {
    let names = ["one.h++", "two.cuh"];
    let guarded = format!("#pragma once\n{SLIP}");
    let files = names.map(|name| (name, guarded.as_bytes()));
    let (dir, root) = project(&files);
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        for name in names {
            assert_eq!(linted.lines(RULE, name), [3], "{name}: {:?}", linted.found);
            assert!(
                linted
                    .lines(
                        "clang-tidy/clang-diagnostic-pragma-once-outside-header",
                        name
                    )
                    .is_empty(),
                "{name}: {:?}",
                linted.found
            );
        }
    }
}

const PART: &str = "HIDDEN int part(size_t a) {\n  if (a = 1) return LIMIT;\n  return 3;\n}\n";

const WHOLE: &str = "typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n#include \"../parts/middle.h++\"\nint whole(void) { return part(1); }\n";

const MIDDLE: &str = "  #  include  \"part.h++\"\n";

#[test]
fn a_part_of_a_file_is_linted_through_the_file_that_includes_it() {
    let (dir, root) = project(&[
        ("parts/part.h++", PART.as_bytes()),
        ("parts/middle.h++", MIDDLE.as_bytes()),
        ("src/whole.c", WHOLE.as_bytes()),
    ]);
    let cache = dir.path().join("cache");
    for (args, cache) in [
        (&["."][..], None),
        (&["parts/part.h++"], None),
        (&["parts/part.h++"], Some(cache.as_path())),
        (&["parts/part.h++"], Some(cache.as_path())),
    ] {
        let linted = lint(&root, args, cache);
        assert!(linted.failed.is_empty(), "{args:?}: {:?}", linted.failed);
        assert_eq!(
            linted.lines(RULE, "parts/part.h++"),
            [2],
            "{:?}",
            linted.found
        );
        assert!(linted.errors().is_empty(), "{:?}", linted.found);
    }
    std::fs::write(
        root.join("src/whole.c"),
        WHOLE.replace("#define LIMIT 9\n", ""),
    )
    .unwrap();
    let linted = lint(&root, &["parts/part.h++"], Some(&cache));
    assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
    assert_eq!(linted.failed.len(), 1, "a changed includer was not seen");
}

#[test]
fn a_header_read_through_a_source_keeps_the_findings_of_the_fragments_it_includes() {
    let (dir, root) = project(&[
        ("include/slip.inl", SLIP.as_bytes()),
        ("include/more.ipp", b"#include \"slip.inl\"\n"),
        (
            "include/two.h",
            b"inline size_type two(size_type a) { return a; }\n#include \"more.ipp\"\n",
        ),
        (
            "other/far.inl",
            SLIP.replace("slip", "far").as_bytes(),
        ),
        (
            "src/main.cpp",
            b"typedef unsigned long size_type;\n#include \"../include/two.h\"\n#include \"../other/far.inl\"\n",
        ),
    ]);
    let cache = dir.path().join("cache");
    for (args, cache) in [
        (&["include"][..], None),
        (&["include/two.h"], Some(cache.as_path())),
        (&["include/two.h"], Some(cache.as_path())),
    ] {
        let linted = lint(&root, args, cache);
        assert!(linted.failed.is_empty(), "{args:?}: {:?}", linted.failed);
        assert_eq!(
            linted.lines(RULE, "include/slip.inl"),
            [2],
            "{args:?}: {:?}",
            linted.found
        );
        assert!(
            linted
                .found
                .iter()
                .all(|found| found.1 == "include/slip.inl"),
            "{args:?}: {:?}",
            linted.found
        );
    }
    let whole = lint(&root, &["."], None);
    assert_eq!(whole.lines(RULE, "include/slip.inl"), [2]);
    assert_eq!(whole.lines(RULE, "other/far.inl"), [2]);
}

#[test]
fn a_part_that_compiles_nowhere_is_named_and_brings_no_false_errors() {
    let left_out = WHOLE
        .replace("#include", "#if 0\n#include")
        .replace("int whole", "#endif\nint whole");
    for (whole, reason) in [
        (
            WHOLE.replace("#define LIMIT 9\n", ""),
            "or in src/whole.c (parts/part.h++:2: use of undeclared identifier 'LIMIT')",
        ),
        (
            left_out.replace("return part(1)", "return 1"),
            "or in src/whole.c (it is left out there)",
        ),
        (
            "#include <parts/middle.h++>\n".to_owned(),
            "or in src/whole.c (parts/part.h++:1: unknown type name 'HIDDEN')",
        ),
    ] {
        let (_dir, root) = project(&[
            ("parts/part.h++", PART.as_bytes()),
            ("parts/middle.h++", MIDDLE.as_bytes()),
            ("src/whole.c", whole.as_bytes()),
        ]);
        assert_eq!(lint(&root, &["."], None).code, Some(2));
        let linted = lint(&root, &["parts/part.h++"], None);
        assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
        assert!(linted.found.is_empty(), "{:?}", linted.found);
        let [message] = &linted.failed[..] else {
            panic!("{:?}", linted.failed)
        };
        assert!(
            message.starts_with("clang-tidy could not lint parts/part.h++: it does not compile on its own (parts/part.h++:1: unknown type name 'HIDDEN')"),
            "{message}"
        );
        assert!(message.ends_with(reason), "{message}");
    }
}

#[test]
fn a_part_that_no_source_includes_waits_for_one() {
    let (_dir, root) = project(&[
        ("parts/part.h++", PART.as_bytes()),
        ("parts/middle.h++", MIDDLE.as_bytes()),
    ]);
    for args in [".", "parts/part.h++"] {
        let linted = lint(&root, &[args], None);
        assert_eq!(linted.code, Some(0), "{:?}", linted.unread());
        assert!(linted.found.is_empty(), "{:?}", linted.found);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        assert!(
            linted.unread().contains(
                &"parts/part.h++: does not compile without the file that includes it, and no source file here does (parts/part.h++:1: unknown type name 'HIDDEN')"
            ),
            "{:?}",
            linted.unread()
        );
    }
}

#[test]
fn utf16_sources_are_linted_and_keep_their_bytes() {
    let text = format!("// größe \u{1f600}\r\n{}", SLIP.replace('\n', "\r\n"));
    let little = utf16(&text, u16::to_le_bytes);
    let big = utf16(&text.replace("slip", "slop"), u16::to_be_bytes);
    let user = "#include \"../inc/little.h\"\nint user(int a) {\n  if (a = 2) return slip(a);\n  return 0;\n}\n";
    let (dir, root) = project(&[
        ("inc/little.h", &little),
        ("inc/big.h", &big),
        ("src/user.c", user.as_bytes()),
        ("src/plain.c", SLIP.as_bytes()),
    ]);
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        assert!(linted.errors().is_empty(), "{:?}", linted.found);
        for (path, line) in [
            ("inc/little.h", 3),
            ("inc/big.h", 3),
            ("src/user.c", 3),
            ("src/plain.c", 2),
        ] {
            assert_eq!(
                linted.lines(RULE, path),
                [line],
                "{path}: {:?}",
                linted.found
            );
        }
    }
    assert_eq!(std::fs::read(root.join("inc/little.h")).unwrap(), little);
    assert_eq!(std::fs::read(root.join("inc/big.h")).unwrap(), big);
}

#[test]
fn a_malformed_utf16_source_is_named() {
    let mut bytes = utf16(SLIP, u16::to_le_bytes);
    bytes.push(b'x');
    let (_dir, root) = project(&[("odd.c", &bytes), ("plain.c", SLIP.as_bytes())]);
    let linted = lint(&root, &["."], None);
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.failed);
    assert!(
        linted
            .failed
            .iter()
            .all(|message| message.contains("odd.c")),
        "{:?}",
        linted.failed
    );
    assert_eq!(linted.lines(RULE, "plain.c"), [2], "{:?}", linted.found);
}

#[test]
fn a_check_that_crashes_leaves_the_other_checks_their_findings() {
    let crash = "struct State;\nnamespace {\nGone<State *, int> table;\n}\nvoid use(State *key) { int &value = table[key]; }\n";
    let source = format!("{crash}{SLIP}");
    let check = "bugprone-pointer-arithmetic-on-polymorphic-object";
    let config = format!("Checks: '-*,bugprone-assignment-in-if-condition,{check}'\n");
    let from_command =
        format!("[lint.cpp]\nchecks = \"-*,bugprone-assignment-in-if-condition,{check}\"\n");
    for (name, text) in [
        ("notes.txt", ""),
        (".clang-tidy", config.as_str()),
        ("rasp.toml", from_command.as_str()),
    ] {
        let (_dir, root) = project(&[("crash.cpp", source.as_bytes()), (name, text.as_bytes())]);
        let linted = lint(&root, &["crash.cpp"], None);
        assert_eq!(linted.lines(RULE, "crash.cpp"), [7], "{name}");
        assert_eq!(
            linted.failed,
            [format!(
                "clang-tidy could not lint crash.cpp: clang-tidy crashes on it in {check}, so only the other checks ran"
            )],
            "{name}"
        );
        assert_eq!(linted.code, Some(2), "{name}");
    }
}

#[test]
fn parts_with_unusual_bytes_are_linted_and_keep_them() {
    let slip = SLIP.trim_end();
    let files = [
        ("bom.h++", format!("\u{feff}{SLIP}")),
        ("windows.h++", SLIP.replace('\n', "\r\n")),
        ("open end.h++", slip.to_owned()),
        ("größe/日本.h++", format!("// größe 日本\n{SLIP}")),
        ("empty.h++", String::new()),
    ];
    let bytes: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    let (_dir, root) = project(&bytes);
    let locked = root.join("open end.h++");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("bom.h++", root.join("link.h++")).unwrap();
    let linted = lint(&root, &["."], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    for (name, line) in [
        ("bom.h++", 2),
        ("windows.h++", 2),
        ("open end.h++", 2),
        ("größe/日本.h++", 3),
    ] {
        assert_eq!(
            linted.lines(RULE, name),
            [line],
            "{name}: {:?}",
            linted.found
        );
    }
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    for (name, text) in &files {
        assert_eq!(
            std::fs::read(root.join(name)).unwrap(),
            text.as_bytes(),
            "{name}"
        );
    }
}

#[test]
fn a_part_keeps_its_own_checks_whatever_includes_it() {
    let (_dir, root) = project(&[
        ("lib/part.h++", PART.as_bytes()),
        ("lib/middle.h++", MIDDLE.as_bytes()),
        ("quiet/.clang-tidy", b"Checks: '-*'\n"),
        ("quiet/part.h++", PART.as_bytes()),
        ("quiet/middle.h++", MIDDLE.as_bytes()),
        ("quiet/whole.c", whole("lib").as_bytes()),
        ("src/whole.c", whole("quiet").as_bytes()),
    ]);
    let linted = lint(&root, &["lib/part.h++", "quiet/part.h++"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert_eq!(
        linted.lines(RULE, "lib/part.h++"),
        [2],
        "{:?}",
        linted.found
    );
    assert_eq!(linted.lines(RULE, "quiet/part.h++"), Vec::<u64>::new());
}

#[test]
fn a_part_of_a_header_is_linted_through_the_source_behind_it() {
    let (_dir, root) = project(&[
        (
            "a.h",
            b"class Shape {\n  int slip(int a);\n};\n#include \"a.h++\"\n",
        ),
        (
            "a.h++",
            b"inline int Shape::slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n",
        ),
        ("main.cpp", b"#include \"a.h\"\nint main() { return 0; }\n"),
    ]);
    let linted = lint(&root, &["a.h++"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert_eq!(linted.lines(RULE, "a.h++"), [2], "{:?}", linted.found);
}

#[test]
fn a_part_that_only_c_files_include_is_read_as_c() {
    let (_dir, root) = project(&[
        ("names.h++", b"char *name(void) { return \"x\"; }\n"),
        ("names.c", b"#include \"names.h++\"\n"),
    ]);
    let linted = lint(&root, &["names.h++"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert!(linted.found.is_empty(), "{:?}", linted.found);
}

#[test]
fn a_part_is_linted_again_when_another_includer_starts_to_work() {
    let (dir, root) = project(&[
        ("parts/part.h++", PART.as_bytes()),
        ("parts/middle.h++", MIDDLE.as_bytes()),
        (
            "a/a.c",
            b"#include \"later.h\"\n#include \"../parts/middle.h++\"\n",
        ),
        ("src/whole.c", whole("parts").as_bytes()),
    ]);
    let cache = dir.path().join("cache");
    let lines = |linted: &Linted| linted.lines(RULE, "parts/part.h++");
    assert_eq!(lines(&lint(&root, &["parts/part.h++"], Some(&cache))), [2]);
    std::fs::write(
        root.join("a/later.h"),
        "#define HIDDEN static inline int\n#define LIMIT 9\n#define if while\n",
    )
    .unwrap();
    let cached = lint(&root, &["parts/part.h++"], Some(&cache));
    let fresh = lint(&root, &["parts/part.h++"], None);
    assert_eq!(lines(&cached), lines(&fresh));
}

#[test]
fn an_includer_with_a_mark_and_others_with_the_include_in_a_comment() {
    let comment = "/*\n#include \"parts/part.h++\"\n*/\nint other(void);\n";
    let whole = "\u{feff}#include \"parts/size.h\"\n#include \"parts/part.h++\"\nint whole(void) { return part(1); }\n";
    let bare = "\u{feff}#include \"part.h++\"\n";
    let (_dir, root) = project(&[
        ("a1.cpp", comment.as_bytes()),
        ("a2.cpp", comment.as_bytes()),
        ("a3.cpp", comment.as_bytes()),
        ("parts/k.hpp", bare.as_bytes()),
        (
            "parts/size.h",
            b"typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n",
        ),
        ("parts/part.h++", PART.as_bytes()),
        (
            "z.cpp",
            whole.replace("parts/part.h++", "parts/k.hpp").as_bytes(),
        ),
    ]);
    let linted = lint(&root, &["parts/part.h++"], None);
    assert_eq!(linted.failed, Vec::<String>::new());
    assert_eq!(linted.lines(RULE, "parts/part.h++"), [2]);
}

#[cfg(unix)]
#[test]
fn a_project_entered_through_a_link_keeps_its_paths() {
    let (dir, root) = project(&[
        ("parts/part.h++", PART.as_bytes()),
        ("parts/middle.h++", MIDDLE.as_bytes()),
        ("src/whole.c", whole("parts").as_bytes()),
    ]);
    let link = dir.path().canonicalize().unwrap().join("link");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "parts/part.h++"])
        .current_dir(&link)
        .env("PWD", &link)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    assert_eq!(report["diagnostics"][0]["path"], "parts/part.h++");
    assert_eq!(report["diagnostics"][0]["line"], 2);
}

#[cfg(unix)]
#[test]
fn a_part_behind_a_linked_folder_is_not_taken_for_its_namesake() {
    let (_dir, root) = project(&[
        ("deep/real/keep.h", b"int keep(void);\n"),
        ("deep/part.h++", PART.as_bytes()),
        (
            "part.h++",
            b"HIDDEN int other(size_t a) { return LIMIT; }\n",
        ),
        (
            "whole.c",
            whole("parts")
                .replace("../parts/middle.h++", "link/../part.h++")
                .as_bytes(),
        ),
    ]);
    std::os::unix::fs::symlink("deep/real", root.join("link")).unwrap();
    let linted = lint(&root, &["part.h++"], None);
    assert_eq!(linted.found, [], "{:?}", linted.failed);
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.failed);
}

#[test]
fn a_config_that_cannot_be_read_is_named_for_a_header_read_through_a_source() {
    let (dir, root) = project(&[
        ("include/.clang-tidy", b"Checks: [\n  broken: {\n"),
        ("include/a.h", b"point origin(void);\n"),
        (
            "src/a.c",
            b"typedef struct { int x; } point;\n#include \"../include/a.h\"\n",
        ),
    ]);
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        assert_eq!(linted.failed.len(), 1, "{:?}", linted.failed);
        assert!(
            linted.failed[0].contains("include/a.h: include/.clang-tidy could not be read"),
            "{:?}",
            linted.failed
        );
        assert_ne!(linted.code, Some(0));
    }
}

#[test]
fn a_message_with_the_time_of_day_is_the_same_in_every_run() {
    let text = "#define SHOWN(x) #x\n#define TEXT(x) SHOWN(x)\n#pragma message(\"built at \" TEXT(__TIME__))\nint a;\n";
    let (_dir, root) = project(&[("a.c", text.as_bytes())]);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(&root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("SOURCE_DATE_EPOCH")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let said = report["diagnostics"][0]["message"].as_str().unwrap();
    assert_eq!(said, "built at \"00:00:00\"", "{report}");
}
