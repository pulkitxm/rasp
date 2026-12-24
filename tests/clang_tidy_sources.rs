use std::path::{Path, PathBuf};
use std::process::Command;

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

fn project(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, bytes) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    (dir, root)
}

fn whole(folder: &str) -> String {
    WHOLE.replace("parts", folder)
}

fn utf16(text: &str, bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    format!("\u{feff}{text}")
        .encode_utf16()
        .flat_map(bytes)
        .collect()
}

struct Linted {
    code: Option<i32>,
    found: Vec<(String, String, u64)>,
    failed: Vec<String>,
}

impl Linted {
    fn lines(&self, rule: &str, path: &str) -> Vec<u64> {
        self.found
            .iter()
            .filter(|(found, at, _)| found == rule && at == path)
            .map(|(_, _, line)| *line)
            .collect()
    }

    fn errors(&self) -> Vec<&(String, String, u64)> {
        self.found
            .iter()
            .filter(|(rule, _, _)| rule == "clang-tidy/clang-diagnostic-error")
            .collect()
    }
}

fn lint(root: &Path, args: &[&str], cache: Option<&Path>) -> Linted {
    lint_with(root, args, cache, &[])
}

fn lint_with(
    root: &Path,
    args: &[&str],
    cache: Option<&Path>,
    env: &[(&str, &std::ffi::OsStr)],
) -> Linted {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json"])
        .args(args)
        .current_dir(root)
        .envs(env.iter().copied())
        .env_remove("GITHUB_ACTIONS");
    _ = match cache {
        Some(cache) => command
            .env("RASP_CACHE_DIR", cache)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    Linted {
        code: output.status.code(),
        found: report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["rule"].as_str().unwrap().to_owned(),
                    item["path"].as_str().unwrap().to_owned(),
                    item["line"].as_u64().unwrap(),
                )
            })
            .collect(),
        failed: report["failed"].as_array().map_or_default(|failed| {
            failed
                .iter()
                .map(|item| item["message"].as_str().unwrap().to_owned())
                .collect()
        }),
    }
}

#[test]
fn headers_with_an_extension_clang_does_not_know_are_linted() {
    let names = ["one.inl", "two.ipp", "three.h++", "four.cuh"];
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

const WHOLE: &str = "typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n#include \"../parts/middle.inl\"\nint whole(void) { return part(1); }\n";

const MIDDLE: &str = "  #  include  \"part.inl\"\n";

#[test]
fn a_part_of_a_file_is_linted_through_the_file_that_includes_it() {
    let (dir, root) = project(&[
        ("parts/part.inl", PART.as_bytes()),
        ("parts/middle.inl", MIDDLE.as_bytes()),
        ("src/whole.c", WHOLE.as_bytes()),
    ]);
    let cache = dir.path().join("cache");
    for (args, cache) in [
        (&["."][..], None),
        (&["parts/part.inl"], None),
        (&["parts/part.inl"], Some(cache.as_path())),
        (&["parts/part.inl"], Some(cache.as_path())),
    ] {
        let linted = lint(&root, args, cache);
        assert!(linted.failed.is_empty(), "{args:?}: {:?}", linted.failed);
        assert_eq!(
            linted.lines(RULE, "parts/part.inl"),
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
    let linted = lint(&root, &["parts/part.inl"], Some(&cache));
    assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
    assert_eq!(linted.failed.len(), 1, "a changed includer was not seen");
}

#[test]
fn a_part_that_compiles_nowhere_is_named_and_brings_no_false_errors() {
    let left_out = WHOLE
        .replace("#include", "#if 0\n#include")
        .replace("int whole", "#endif\nint whole");
    for (whole, reason) in [
        (
            None,
            "and no source file that rasp lints includes it by name",
        ),
        (
            Some(WHOLE.replace("#define LIMIT 9\n", "")),
            "or in src/whole.c (parts/part.inl:2: use of undeclared identifier 'LIMIT')",
        ),
        (
            Some(left_out.replace("return part(1)", "return 1")),
            "or in src/whole.c (it is left out there)",
        ),
        (
            Some("#include <parts/middle.inl>\n".to_owned()),
            "or in src/whole.c (src/whole.c:1: 'parts/middle.inl' file not found)",
        ),
    ] {
        let (_dir, root) = project(&[
            ("parts/part.inl", PART.as_bytes()),
            ("parts/middle.inl", MIDDLE.as_bytes()),
        ]);
        if let Some(whole) = whole {
            std::fs::create_dir_all(root.join("src")).unwrap();
            std::fs::write(root.join("src/whole.c"), whole).unwrap();
        }
        let linted = lint(&root, &["parts/part.inl"], None);
        assert_eq!(linted.code, Some(2), "{:?}", linted.failed);
        assert!(linted.found.is_empty(), "{:?}", linted.found);
        let [message] = &linted.failed[..] else {
            panic!("{:?}", linted.failed)
        };
        assert!(
            message.starts_with("clang-tidy could not lint parts/part.inl: it does not compile on its own (parts/part.inl:1: unknown type name 'HIDDEN')"),
            "{message}"
        );
        assert!(message.ends_with(reason), "{message}");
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
        ("bom.inl", format!("\u{feff}{SLIP}")),
        ("windows.inl", SLIP.replace('\n', "\r\n")),
        ("open end.inl", slip.to_owned()),
        ("größe/日本.inl", format!("// größe 日本\n{SLIP}")),
        ("empty.inl", String::new()),
    ];
    let bytes: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    let (_dir, root) = project(&bytes);
    let locked = root.join("open end.inl");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("bom.inl", root.join("link.inl")).unwrap();
    let linted = lint(&root, &["."], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    for (name, line) in [
        ("bom.inl", 2),
        ("windows.inl", 2),
        ("open end.inl", 2),
        ("größe/日本.inl", 3),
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
        ("lib/part.inl", PART.as_bytes()),
        ("lib/middle.inl", MIDDLE.as_bytes()),
        ("quiet/.clang-tidy", b"Checks: '-*'\n"),
        ("quiet/part.inl", PART.as_bytes()),
        ("quiet/middle.inl", MIDDLE.as_bytes()),
        ("quiet/whole.c", whole("lib").as_bytes()),
        ("src/whole.c", whole("quiet").as_bytes()),
    ]);
    let linted = lint(&root, &["lib/part.inl", "quiet/part.inl"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert_eq!(
        linted.lines(RULE, "lib/part.inl"),
        [2],
        "{:?}",
        linted.found
    );
    assert_eq!(linted.lines(RULE, "quiet/part.inl"), Vec::<u64>::new());
}

#[test]
fn a_part_of_a_header_is_linted_through_the_source_behind_it() {
    let (_dir, root) = project(&[
        (
            "a.h",
            b"class Shape {\n  int slip(int a);\n};\n#include \"a.inl\"\n",
        ),
        (
            "a.inl",
            b"inline int Shape::slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n",
        ),
        ("main.cpp", b"#include \"a.h\"\nint main() { return 0; }\n"),
    ]);
    let linted = lint(&root, &["a.inl"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert_eq!(linted.lines(RULE, "a.inl"), [2], "{:?}", linted.found);
}

#[test]
fn a_part_that_only_c_files_include_is_read_as_c() {
    let (_dir, root) = project(&[
        ("names.inl", b"char *name(void) { return \"x\"; }\n"),
        ("names.c", b"#include \"names.inl\"\n"),
    ]);
    let linted = lint(&root, &["names.inl"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert!(linted.found.is_empty(), "{:?}", linted.found);
}

#[test]
fn a_part_is_linted_again_when_another_includer_starts_to_work() {
    let (dir, root) = project(&[
        ("parts/part.inl", PART.as_bytes()),
        ("parts/middle.inl", MIDDLE.as_bytes()),
        (
            "a/a.c",
            b"#include \"later.h\"\n#include \"../parts/middle.inl\"\n",
        ),
        ("src/whole.c", whole("parts").as_bytes()),
    ]);
    let cache = dir.path().join("cache");
    let lines = |linted: &Linted| linted.lines(RULE, "parts/part.inl");
    assert_eq!(lines(&lint(&root, &["parts/part.inl"], Some(&cache))), [2]);
    std::fs::write(
        root.join("a/later.h"),
        "#define HIDDEN static inline int\n#define LIMIT 9\n#define if while\n",
    )
    .unwrap();
    let cached = lint(&root, &["parts/part.inl"], Some(&cache));
    let fresh = lint(&root, &["parts/part.inl"], None);
    assert_eq!(lines(&cached), lines(&fresh));
}

#[test]
fn an_includer_with_a_mark_and_others_with_the_include_in_a_comment() {
    let comment = "/*\n#include \"parts/part.inl\"\n*/\nint other(void);\n";
    let whole = "\u{feff}#include \"parts/size.h\"\n#include \"parts/part.inl\"\nint whole(void) { return part(1); }\n";
    let bare = "\u{feff}#include \"part.inl\"\n";
    let (_dir, root) = project(&[
        ("a1.cpp", comment.as_bytes()),
        ("a2.cpp", comment.as_bytes()),
        ("a3.cpp", comment.as_bytes()),
        ("parts/k.hpp", bare.as_bytes()),
        (
            "parts/size.h",
            b"typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n",
        ),
        ("parts/part.inl", PART.as_bytes()),
        (
            "z.cpp",
            whole.replace("parts/part.inl", "parts/k.hpp").as_bytes(),
        ),
    ]);
    let linted = lint(&root, &["parts/part.inl"], None);
    assert_eq!(linted.failed, Vec::<String>::new());
    assert_eq!(linted.lines(RULE, "parts/part.inl"), [2]);
}

#[cfg(unix)]
#[test]
fn a_cuda_source_is_linted_again_when_the_toolkit_appears() {
    use std::os::unix::fs::PermissionsExt as _;
    let source = "#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
    let (dir, root) = project(&[("wide.cu", source.as_bytes())]);
    let cache = dir.path().join("cache");
    for _ in 0..2 {
        let linted = lint(&root, &["."], Some(&cache));
        assert_eq!(linted.errors().len(), 1, "{:?}", linted.found);
    }
    let toolkit = dir.path().join("cuda");
    for (file, text) in [
        ("bin/ptxas", "#!/bin/sh\n"),
        ("include/cuda.h", "#define CUDA_VERSION 12000\n"),
        ("include/cuda_runtime.h", "#define WIDTH 4\n"),
        ("nvvm/libdevice/libdevice.10.bc", ""),
    ] {
        let path = toolkit.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let ptxas = toolkit.join("bin/ptxas");
    std::fs::set_permissions(ptxas, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = std::iter::once(toolkit.join("bin")).chain(std::env::split_paths(&path));
    let path = std::env::join_paths(path).unwrap();
    let linted = lint_with(&root, &["."], Some(&cache), &[("PATH", &path)]);
    let own = |error: &&(String, String, u64)| error.1 == "wide.cu";
    assert!(!linted.errors().iter().any(own), "{:?}", linted.found);
}

#[test]
fn a_part_is_linted_through_its_includer_with_a_compile_database_too() {
    let (_dir, root) = project(&[
        ("parts/part.inl", PART.as_bytes()),
        ("parts/middle.inl", MIDDLE.as_bytes()),
        ("src/whole.cpp", whole("parts").as_bytes()),
        ("src/lost.inl", b"UNKNOWN int lost(void);\n"),
    ]);
    let database = serde_json::json!([{
        "directory": root,
        "file": "src/whole.cpp",
        "arguments": ["clang++", "-c", "src/whole.cpp"],
    }]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let linted = lint(&root, &["."], None);
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    assert_eq!(
        linted.lines(RULE, "parts/part.inl"),
        [2],
        "{:?}",
        linted.found
    );
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.failed);
    assert!(
        linted.failed[0].contains("src/lost.inl"),
        "{:?}",
        linted.failed
    );
}

#[test]
fn a_function_that_only_the_includer_defines_is_no_warning_in_the_part() {
    let part = "static int helper(int a);\ninline int twice(int a);\ninline int used(int a) { return helper(a) + twice(a); }\n";
    let end = "int all(void) { return used(1); }\n";
    let defined = format!(
        "#include \"part.inl\"\nstatic int helper(int a) {{ return a; }}\ninline int twice(int a) {{ return 2 * a; }}\n{end}"
    );
    let missing = format!("#include \"part.inl\"\n{end}");
    let broken = format!("#include \"nowhere.h\"\n{defined}");
    for (whole, warnings, unchecked) in [(defined, 0, 0), (missing, 2, 0), (broken, 0, 1)] {
        let (_dir, root) = project(&[
            ("part.inl", part.as_bytes()),
            ("whole.cpp", whole.as_bytes()),
        ]);
        let linted = lint(&root, &["part.inl"], None);
        let own = linted.found.iter().filter(|found| found.1 == "part.inl");
        assert_eq!(own.count(), warnings, "{whole} {:?}", linted.found);
        assert_eq!(linted.failed.len(), unchecked, "{:?}", linted.failed);
    }
}

#[test]
fn a_part_beside_c_sources_of_a_compile_database_is_read_as_its_own_language() {
    let part = format!("#pragma once\ntemplate <typename T> struct Box {{ T held; }};\n{SLIP}");
    let (_dir, root) = project(&[
        ("box.inl", part.as_bytes()),
        ("box.c", b"int box(void) { return 1; }\n"),
    ]);
    let database = serde_json::json!([{
        "directory": root,
        "file": "box.c",
        "arguments": ["clang", "-std=c11", "-c", "box.c"],
    }]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let linted = lint(&root, &["."], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    assert_eq!(linted.lines(RULE, "box.inl"), [4], "{:?}", linted.found);
}

#[test]
fn a_compile_database_in_a_build_folder_with_relative_paths_keeps_paths_in_the_project() {
    let (_dir, root) = project(&[
        ("src/part.inl", PART.as_bytes()),
        ("src/middle.inl", MIDDLE.as_bytes()),
        ("src/whole.cpp", whole("src").as_bytes()),
        ("src/slip.cpp", SLIP.as_bytes()),
    ]);
    std::fs::create_dir_all(root.join("build")).unwrap();
    let entry = |file: &str| {
        serde_json::json!({
            "directory": root.join("build"),
            "file": file,
            "arguments": ["clang++", "-c", file],
        })
    };
    let database = serde_json::json!([entry("../src/whole.cpp"), entry("../src/slip.cpp")]);
    std::fs::write(
        root.join("build/compile_commands.json"),
        database.to_string(),
    )
    .unwrap();
    let linted = lint(&root, &["."], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    assert_eq!(
        linted.lines(RULE, "src/part.inl"),
        [2],
        "{:?}",
        linted.found
    );
    assert_eq!(
        linted.lines(RULE, "src/slip.cpp"),
        [2],
        "{:?}",
        linted.found
    );
    let paths = linted.found.iter().map(|found| &found.1);
    assert!(
        paths.clone().all(|path| path.starts_with("src/")),
        "{:?}",
        linted.found
    );
}

#[test]
fn a_finding_of_a_source_that_the_compile_database_lacks_stays_in_its_own_header() {
    let includes = "#include \"common.h\"\nint use() { return f(1); }\n";
    let (_dir, root) = project(&[
        (
            "liba/inc/common.h",
            b"#pragma once\ninline int f(int a) { return a; }\n",
        ),
        (
            "libb/inc/common.h",
            b"#pragma once\ninline int f(int a) { if (a = 1) { return 2; } return a; }\n",
        ),
        ("liba/x.cpp", includes.as_bytes()),
        ("libb/y.cpp", includes.as_bytes()),
        ("libb/y_new.cpp", includes.as_bytes()),
    ]);
    let entry = |folder: &str, file: &str| {
        serde_json::json!({
            "directory": root.join(folder),
            "file": file,
            "arguments": ["clang++", "-Iinc", "-c", file],
        })
    };
    let database = serde_json::json!([entry("liba", "x.cpp"), entry("libb", "y.cpp")]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let cache = tempfile::tempdir().unwrap();
    for (args, cache) in [
        (&["libb/y_new.cpp"][..], None),
        (&["."][..], None),
        (&["libb/y_new.cpp"][..], Some(cache.path())),
        (&["libb/y_new.cpp"][..], Some(cache.path())),
    ] {
        let linted = lint(&root, args, cache);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        let paths: Vec<&str> = linted.found.iter().map(|found| &*found.1).collect();
        assert!(
            paths.contains(&"libb/inc/common.h"),
            "{args:?} {:?}",
            linted.found
        );
        assert!(
            !paths.contains(&"liba/inc/common.h"),
            "{args:?} {:?}",
            linted.found
        );
    }
}

#[test]
fn a_changed_header_is_seen_when_the_flags_hide_the_folder_of_the_build() {
    let good = "#pragma once\ninline int f(int a) { return a; }\n";
    let bad = "#pragma once\r\ninline int f(int a) { if (a = 1) { return 2; } return a; }";
    let flags = [
        "-DPLAIN",
        "-ffile-compilation-dir=.",
        "-fdebug-compilation-dir=/elsewhere",
    ];
    for (folder, flag) in flags
        .map(|flag| ("lib b", flag))
        .into_iter()
        .chain((!cfg!(windows)).then_some(("lib \"$b", "-DPLAIN")))
    {
        let header = format!("{folder}/inc/common.h");
        let use_it = b"#include \"common.h\"\nint use() { return f(1); }\n";
        let (_dir, root) = project(&[
            ("a/inc/common.h", good.as_bytes()),
            ("a/x.cpp", use_it),
            (&header, bad.as_bytes()),
            (&format!("{folder}/y.cpp"), use_it),
            (&format!("{folder}/new.cpp"), use_it),
        ]);
        let entry = |folder: &str, file: &str| {
            serde_json::json!({
                "directory": root.join(folder),
                "file": file,
                "arguments": ["clang++", "-Iinc", flag, "-c", file],
            })
        };
        let database = serde_json::json!([entry("a", "x.cpp"), entry(folder, "y.cpp")]);
        std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
        let cache = tempfile::tempdir().unwrap();
        for (text, wrong) in [(bad, true), (bad, true), (good, false), (bad, true)] {
            std::fs::write(root.join(&header), text).unwrap();
            for file in ["y.cpp", "new.cpp"] {
                let file = format!("{folder}/{file}");
                let linted = lint(&root, &[&file], Some(cache.path()));
                assert!(linted.failed.is_empty(), "{:?}", linted.failed);
                let expected: &[u64] = if wrong { &[2] } else { &[] };
                assert_eq!(
                    linted.lines(RULE, &header),
                    expected,
                    "{flag} {file} {:?}",
                    linted.found
                );
                assert!(
                    linted.found.iter().all(|found| found.1 == header),
                    "{flag} {file} {:?}",
                    linted.found
                );
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn a_project_entered_through_a_link_keeps_its_paths() {
    let (dir, root) = project(&[
        ("parts/part.inl", PART.as_bytes()),
        ("parts/middle.inl", MIDDLE.as_bytes()),
        ("src/whole.c", whole("parts").as_bytes()),
    ]);
    let link = dir.path().canonicalize().unwrap().join("link");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "parts/part.inl"])
        .current_dir(&link)
        .env("PWD", &link)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["failed"], serde_json::json!([]), "{report}");
    assert_eq!(report["diagnostics"][0]["path"], "parts/part.inl");
    assert_eq!(report["diagnostics"][0]["line"], 2);
}

#[cfg(unix)]
#[test]
fn a_part_behind_a_linked_folder_is_not_taken_for_its_namesake() {
    let (_dir, root) = project(&[
        ("deep/real/keep.h", b"int keep(void);\n"),
        ("deep/part.inl", PART.as_bytes()),
        (
            "part.inl",
            b"HIDDEN int other(size_t a) { return LIMIT; }\n",
        ),
        (
            "whole.c",
            whole("parts")
                .replace("../parts/middle.inl", "link/../part.inl")
                .as_bytes(),
        ),
    ]);
    std::os::unix::fs::symlink("deep/real", root.join("link")).unwrap();
    let linted = lint(&root, &["part.inl"], None);
    assert_eq!(linted.found, [], "{:?}", linted.failed);
    assert_eq!(linted.failed.len(), 1, "{:?}", linted.failed);
}
