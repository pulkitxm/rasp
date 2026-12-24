#[path = "support/clang_tidy.rs"]
mod support;

use support::{lint, lint_with, project};

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

const PART: &str = "HIDDEN int part(size_t a) {\n  if (a = 1) return LIMIT;\n  return 3;\n}\n";

const WHOLE: &str = "typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n#include \"../parts/middle.inl\"\nint whole(void) { return part(1); }\n";

const MIDDLE: &str = "  #  include  \"part.inl\"\n";

fn whole(folder: &str) -> String {
    WHOLE.replace("parts", folder)
}

#[cfg(target_os = "linux")]
#[test]
fn a_cuda_source_is_linted_again_when_the_toolkit_comes_or_goes() {
    use std::os::unix::fs::PermissionsExt as _;
    let source = "#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
    let (dir, root) = project(&[("wide.cu", source.as_bytes())]);
    let cache = dir.path().join("cache");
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
    let plain = std::env::var_os("PATH").unwrap();
    let mut seen = Vec::new();
    for path in [&plain, &path, &plain, &path] {
        let env = [("PATH", path.as_os_str())];
        let cached = lint_with(&root, &["."], Some(&cache), &env);
        let fresh = lint_with(&root, &["."], None, &env);
        assert_eq!(cached.found, fresh.found);
        assert_eq!(cached.failed, fresh.failed);
        seen.push(cached.found);
    }
    assert_eq!(seen[0].len(), 1, "{:?}", seen[0]);
    assert_eq!(seen[0][0].1, "wide.cu");
    assert_ne!(seen[0], seen[1]);
    assert_eq!(seen[0], seen[2]);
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
    for (whole, warnings) in [(defined, 0), (missing, 2), (broken, 2)] {
        let (_dir, root) = project(&[
            ("part.inl", part.as_bytes()),
            ("whole.cpp", whole.as_bytes()),
        ]);
        let linted = lint(&root, &["part.inl"], None);
        let own = linted.found.iter().filter(|found| found.1 == "part.inl");
        assert_eq!(own.count(), warnings, "{whole} {:?}", linted.found);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        assert_eq!(linted.code, Some(0), "{:?}", linted.found);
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

#[test]
fn a_definition_that_goes_from_the_includer_of_a_header_is_missed_again() {
    let header =
        "#pragma once\ninline int twice(int a);\ninline int used(int a) { return twice(a); }\n";
    let end = "int all() { return used(1); }\n";
    let defined =
        format!("#include \"part.hpp\"\ninline int twice(int a) {{ return 2 * a; }}\n{end}");
    let missing = format!("#include \"part.hpp\"\n{end}");
    let (dir, root) = project(&[("part.hpp", header.as_bytes())]);
    let cache = dir.path().join("cache");
    let rule = "clang-tidy/clang-diagnostic-undefined-inline";
    for (whole, lines) in [
        (&defined, &[][..]),
        (&defined, &[]),
        (&missing, &[2]),
        (&missing, &[2]),
        (&defined, &[]),
    ] {
        std::fs::write(root.join("whole.cpp"), whole).unwrap();
        let linted = lint(&root, &["part.hpp"], Some(&cache));
        assert_eq!(linted.lines(rule, "part.hpp"), lines, "{:?}", linted.found);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    }
}

#[test]
fn a_missing_definition_is_a_warning_while_any_includer_lacks_it() {
    let header = "#pragma once\ninline int twice(int a);\n#ifndef SMALL\ninline int used(int a) { return twice(a); }\n#endif\n";
    let include = "#include \"part.hpp\"\n";
    let body = "inline int twice(int a) { return 2 * a; }\n";
    let defines = format!("{include}{body}int one() {{ return used(1); }}\n");
    let lacks = format!("{include}int two() {{ return used(2); }}\n");
    let declares = format!("inline int twice(int a);\n{lacks}");
    let broken = format!("{defines}UNKNOWN int three();\n");
    let small = format!("#define SMALL\n{include}");
    let inside =
        format!("namespace deep {{\n{include}}}\nint four() {{ return deep::used(4); }}\n");
    let silent = format!("#pragma clang diagnostic ignored \"-Wundefined-inline\"\n{lacks}");
    let rule = "clang-tidy/clang-diagnostic-undefined-inline";
    for (sources, lines) in [
        (vec![&defines], &[][..]),
        (vec![&defines, &small], &[]),
        (vec![&defines, &lacks], &[2]),
        (vec![&lacks, &defines], &[2]),
        (vec![&declares], &[2]),
        (vec![&inside], &[2]),
        (vec![&silent], &[2]),
        (vec![&small], &[2]),
        (vec![&defines, &declares], &[2]),
        (vec![&defines, &broken], &[2]),
        (vec![&defines; 8], &[2]),
    ] {
        let (_dir, root) = project(&[("part.hpp", header.as_bytes())]);
        for (at, source) in sources.iter().enumerate() {
            std::fs::write(root.join(format!("{at}.cpp")), source).unwrap();
        }
        let linted = lint(&root, &["part.hpp"], None);
        assert_eq!(
            linted.lines(rule, "part.hpp"),
            lines,
            "{sources:?} {:?}",
            linted.found
        );
    }
}

#[test]
fn a_part_keeps_the_error_it_has_with_the_flags_of_its_includer() {
    let (_dir, root) = project(&[
        (
            "part.inl",
            b"#ifdef NEW\nint broken( { return 1; }\n#endif\n",
        ),
        ("whole.cpp", b"#include \"part.inl\"\n"),
    ]);
    let database = serde_json::json!([{
        "directory": root,
        "file": "whole.cpp",
        "arguments": ["clang++", "-DNEW", "-c", "whole.cpp"],
    }]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let linted = lint(&root, &["part.inl"], None);
    assert!(
        linted
            .failed
            .iter()
            .any(|failed| failed.contains("part.inl:2")),
        "{:?} {:?}",
        linted.failed,
        linted.found
    );
}

#[test]
fn a_listed_cuda_source_is_read_the_same_alone_and_beside_others() {
    let (_dir, root) = project(&[
        ("listed.cu", SLIP.as_bytes()),
        ("other.cuh", b"#pragma once\nUNKNOWN int other();\n"),
    ]);
    let database = serde_json::json!([{
        "directory": root,
        "file": "listed.cu",
        "arguments": ["clang++", "-c", "listed.cu"],
    }]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    for target in ["listed.cu", "."] {
        let linted = lint(&root, &[target], None);
        assert_eq!(linted.lines(RULE, "listed.cu"), [2], "{:?}", linted.found);
        assert!(
            !linted
                .failed
                .iter()
                .any(|failed| failed.contains("listed.cu")),
            "{:?}",
            linted.failed
        );
    }
}
