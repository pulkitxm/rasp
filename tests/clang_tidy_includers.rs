#[path = "support/clang_tidy.rs"]
mod support;

use support::{lint, project};

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

const PART: &str = "HIDDEN int part(size_t a) {\n  if (a = 1) return LIMIT;\n  return 3;\n}\n";

const WHOLE: &str = "typedef __SIZE_TYPE__ size_t;\n#define HIDDEN static\n#define LIMIT 9\n#include \"../parts/middle.h++\"\nint whole(void) { return part(1); }\n";

const MIDDLE: &str = "  #  include  \"part.h++\"\n";

fn whole(folder: &str) -> String {
    WHOLE.replace("parts", folder)
}

#[cfg(target_os = "linux")]
fn cuda_toolkit(dir: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let toolkit = dir.join("cuda");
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
    toolkit
}

#[cfg(target_os = "linux")]
#[test]
fn a_cuda_source_is_linted_again_when_the_toolkit_comes_or_goes() {
    let source = "#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
    let (dir, root) = project(&[("wide.cu", source.as_bytes())]);
    let cache = dir.path().join("cache");
    let toolkit = cuda_toolkit(dir.path());
    let path = std::env::var_os("PATH").unwrap();
    let path = std::iter::once(toolkit.join("bin")).chain(std::env::split_paths(&path));
    let path = std::env::join_paths(path).unwrap();
    let plain = std::env::var_os("PATH").unwrap();
    let mut seen = Vec::new();
    for path in [&plain, &path, &plain, &path] {
        let env = [("PATH", path.as_os_str())];
        let cached = support::lint_with(&root, &["."], Some(&cache), &env);
        let fresh = support::lint_with(&root, &["."], None, &env);
        assert_eq!(cached.found, fresh.found);
        assert_eq!(cached.unread(), fresh.unread());
        assert!(cached.failed.is_empty(), "{:?}", cached.failed);
        let unread: Vec<String> = cached.unread().into_iter().map(str::to_owned).collect();
        seen.push((cached.found, unread));
    }
    let (found, unread) = &seen[0];
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(
        unread[..],
        ["wide.cu: waiting for the CUDA toolkit, which it is written for"]
    );
    assert_ne!(seen[0], seen[1]);
    assert_eq!(seen[0], seen[2]);
}

#[test]
fn a_part_is_linted_through_its_includer_with_a_compile_database_too() {
    let (_dir, root) = project(&[
        ("parts/part.h++", PART.as_bytes()),
        ("parts/middle.h++", MIDDLE.as_bytes()),
        ("src/whole.cpp", whole("parts").as_bytes()),
        ("src/lost.h++", b"UNKNOWN int lost(void);\n"),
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
        linted.lines(RULE, "parts/part.h++"),
        [2],
        "{:?}",
        linted.found
    );
    let unread = linted.unread();
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert!(unread[0].contains("src/lost.h++"), "{unread:?}");
}

#[test]
fn a_part_beside_c_sources_of_a_compile_database_is_read_as_its_own_language() {
    let part = format!("#pragma once\ntemplate <typename T> struct Box {{ T held; }};\n{SLIP}");
    let (_dir, root) = project(&[
        ("box.h++", part.as_bytes()),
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
    assert_eq!(linted.lines(RULE, "box.h++"), [4], "{:?}", linted.found);
}

#[test]
fn headers_with_an_extension_clang_does_not_know_keep_the_command_the_database_lists_for_them() {
    let header = |language: &str| {
        format!(
            "#pragma once\n#include \"limit.h\"\n#if LIMIT != 3 || !{language}\n#error \"read without its command\"\n#endif\n{SLIP}"
        )
    };
    let (dir, root) = project(&[
        ("one.h++", header("defined(__cplusplus)").as_bytes()),
        ("two.cuh", header("defined(__CUDA__)").as_bytes()),
        ("include/limit.h", b"#define LIMIT (3 + EXTRA)\n"),
    ]);
    let names = ["one.h++", "two.cuh"];
    let database = serde_json::Value::from_iter(names.map(|name| {
        serde_json::json!({
            "directory": root,
            "file": name,
            "arguments": ["clang++", "-I", "include", "-DEXTRA=0", "-c", name],
        })
    }));
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &names, cache);
        assert!(linted.failed.is_empty(), "{:?}", linted.failed);
        assert!(linted.errors().is_empty(), "{:?}", linted.found);
        for name in names {
            assert_eq!(linted.lines(RULE, name), [7], "{name}: {:?}", linted.found);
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

#[test]
fn a_compile_database_in_a_build_folder_with_relative_paths_keeps_paths_in_the_project() {
    let (_dir, root) = project(&[
        ("src/part.h++", PART.as_bytes()),
        ("src/middle.h++", MIDDLE.as_bytes()),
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
        linted.lines(RULE, "src/part.h++"),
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
fn a_part_keeps_the_error_it_has_with_the_flags_of_its_includer() {
    let (_dir, root) = project(&[
        (
            "part.h++",
            b"#ifdef NEW\nint broken( { return 1; }\n#endif\n",
        ),
        ("whole.cpp", b"#include \"part.h++\"\n"),
    ]);
    let database = serde_json::json!([{
        "directory": root,
        "file": "whole.cpp",
        "arguments": ["clang++", "-DNEW", "-c", "whole.cpp"],
    }]);
    std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
    let linted = lint(&root, &["part.h++"], None);
    assert!(
        linted
            .failed
            .iter()
            .any(|failed| failed.contains("part.h++:2")),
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
        assert_eq!(linted.code, Some(0), "{:?}", linted.unread());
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

#[test]
fn a_header_that_only_c_includes_is_read_as_cpp_only_when_that_compiles() {
    let header = "extern wchar_t first(const wchar_t *text);\nextern int last(const wchar_t *text);\nextern count_t count(void);\n";
    let user = "#include \"gone.h\"\n#include \"wide.h\"\n#include \"clean.h\"\n";
    let mut files = vec![
        ("c/wide.h".to_owned(), header),
        ("c/clean.h".to_owned(), "extern bool clean(void);\n"),
        ("app/app.cpp".to_owned(), "int main() { return 0; }\n"),
    ];
    files.extend((0..9).map(|number| (format!("c/main{number}.c"), user)));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(rel, text)| (rel.as_str(), text.as_bytes()))
        .collect();
    let (dir, root) = project(&files);
    let cache = dir.path().join("cache");
    let rule = "clang-tidy/clang-diagnostic-error";
    let lines = || {
        let linted = lint(&root, &["."], Some(&cache));
        assert_eq!(linted.lines(rule, "c/clean.h"), Vec::<u64>::new());
        linted.lines(rule, "c/wide.h")
    };
    let as_c = [1, 1, 2, 3];
    assert_eq!(lines(), as_c);
    assert_eq!(lines(), as_c);
    for includer in ["z.cpp", "z.hpp", "unity.cpp"] {
        let path = root.join(includer);
        let text = user.replace("wide.h", "main0.c");
        std::fs::write(&path, if includer == "unity.cpp" { &text } else { user }).unwrap();
        assert_eq!(lines(), [3], "{includer}");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(lines(), as_c, "{includer}");
    }
}

#[test]
fn a_cached_part_is_linted_again_when_cpp_starts_to_include_it() {
    let (dir, root) = project(&[
        ("c/names.h++", b"char *name(void) { return \"x\"; }\n"),
        ("c/names.c", b"#include \"names.h++\"\n"),
        ("app/app.cpp", b"int main() { return 0; }\n"),
    ]);
    let cache = dir.path().join("cache");
    let as_c = lint(&root, &["c"], Some(&cache));
    std::fs::write(root.join("app/all.hpp"), "#include \"../c/names.h++\"\n").unwrap();
    let cached = lint(&root, &["c"], Some(&cache));
    let fresh = lint(&root, &["c"], None);
    assert_ne!(as_c.found, fresh.found);
    assert_eq!(cached.found, fresh.found);
    assert_eq!(cached.failed, fresh.failed);
}

#[cfg(target_os = "linux")]
#[test]
fn listed_cuda_sources_keep_their_toolkit_beside_one_without() {
    let source = b"#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
    let names: Vec<String> = (0..24).map(|at| format!("b/{at}.cu")).collect();
    let with_toolkit = names.iter().map(|name| (name.as_str(), &source[..]));
    let alone: (&str, &[u8]) = ("a/0.cu", b"#ifdef LISTED\n#error listed\n#endif\nint a;\n");
    let files: Vec<(&str, &[u8])> = with_toolkit.chain([alone]).collect();
    let (dir, root) = project(&files);
    let flag = format!("--cuda-path={}", cuda_toolkit(dir.path()).display());
    let entry = |name: &String| {
        serde_json::json!({
            "directory": root,
            "file": name,
            "arguments": ["clang++", flag, "-DLISTED", "-c", name],
        })
    };
    let database = serde_json::Value::from_iter(names.iter().map(entry)).to_string();
    std::fs::write(root.join("compile_commands.json"), database).unwrap();
    let linted = lint(&root, &["."], None);
    let is_cuda = |text: &str| text.contains(".cu");
    assert!(
        !linted.failed.iter().any(|text| is_cuda(text)),
        "{:?}",
        linted.failed
    );
    let errors = linted.errors();
    assert!(!errors.iter().any(|error| is_cuda(&error.1)), "{errors:?}");
}

const OLD_HEADER: &str = "#ifdef __cplusplus\nextern \"C\" {\n#endif\nextern bool ready(void);\nextern bool done(void);\nstatic int _sum(int first) {\n  register int all = first;\n  register int more = all;\n  register int most = more;\n  return most;\n}\nextern gone_t gone(void);\n#ifdef __cplusplus\n}\n#endif\n";

fn assert_read_as_c(settings: &[(&str, &[u8])]) {
    let sources: [(&str, &[u8]); 2] = [
        ("old.h", OLD_HEADER.as_bytes()),
        ("app/app.cpp", b"int main() { return 0; }\n"),
    ];
    let (_dir, root) = project(&[&sources[..], settings].concat());
    let linted = lint(&root, &["."], None);
    let lines = |rule| linted.lines(rule, "old.h");
    assert_eq!(lines("clang-tidy/clang-diagnostic-error"), [4, 5, 12]);
    assert_eq!(lines("clang-tidy/bugprone-reserved-identifier"), [6]);
    assert_eq!(lines("clang-tidy/clang-diagnostic-register"), [0; 0]);
    assert_eq!(
        lines("clang-tidy/clang-diagnostic-deprecated-register"),
        [0; 0]
    );
}

#[test]
fn a_header_with_the_register_of_c_is_not_read_as_cpp() {
    assert_read_as_c(&[]);
}

const FOR_WINDOWS: (&str, &[u8]) = (
    ".clang-tidy",
    b"Checks: 'clang-diagnostic-*,bugprone-reserved-identifier'\nExtraArgs: ['--target=x86_64-pc-windows-msvc']\n",
);

#[test]
fn a_header_with_the_register_of_c_is_not_read_as_cpp_for_windows() {
    assert_read_as_c(&[FOR_WINDOWS]);
}

fn assert_read_as_objective_c(settings: &[(&str, &[u8])]) {
    let header = b"#import <Own/Missing.h>\n@class A;\n#ifdef __cplusplus\nextern \"C\" {\n#endif\nvoid *_kept(void);\n#ifdef __cplusplus\n}\n#endif\n";
    let user = b"#import \"kept.h\"\n";
    let app: (&str, &[u8]) = ("app/app.cpp", b"int main() { return 0; }\n");
    for others in [&[][..], &[app]] {
        let mut files: Vec<(&str, &[u8])> = vec![("kept.h", header), ("kept.m", user)];
        files.extend(others);
        files.extend(settings);
        let (dir, root) = project(&files);
        let cache = dir.path().join("cache");
        let lines = || {
            let linted = lint(&root, &["."], Some(&cache));
            assert_eq!(
                linted.lines("clang-tidy/clang-diagnostic-error", "kept.h"),
                [1]
            );
            linted.lines("clang-tidy/bugprone-reserved-identifier", "kept.h")
        };
        assert_eq!(lines(), [6]);
        std::fs::write(root.join("other.mm"), user).unwrap();
        assert_eq!(lines(), [0; 0]);
        std::fs::remove_file(root.join("other.mm")).unwrap();
        assert_eq!(lines(), [6]);
        std::fs::remove_file(root.join("kept.m")).unwrap();
        assert_eq!(lines(), [0; 0]);
    }
}

#[test]
fn a_header_that_only_objective_c_includes_is_not_read_as_objective_cpp() {
    assert_read_as_objective_c(&[]);
}

#[test]
fn a_header_that_only_objective_c_includes_is_not_read_as_objective_cpp_for_windows() {
    assert_read_as_objective_c(&[FOR_WINDOWS]);
}

fn assert_imports_are_read(settings: &[(&str, &[u8])]) {
    let slip = "static int _Low(int a) {\n  if (a = 1) return 2;\n  return a;\n}\n";
    let part = format!("#include \"mid.h\"\n{slip}");
    let class = format!("#include \"mid.h\"\nclass Box {{ int held; }};\n{slip}");
    let own = format!("#import \"leaf.h\"\nmissing_t gone(void);\n{slip}");
    let files: [(&str, &[u8]); 7] = [
        ("part.h", part.as_bytes()),
        ("class.h", class.as_bytes()),
        ("own.h", own.as_bytes()),
        ("whole.hpp", class.as_bytes()),
        ("mid.h", b"#import \"leaf.h\"\n"),
        ("leaf.h", b"int leaf(void);\n"),
        ("part.m", b"#import \"part.h\"\n#import \"own.h\"\n"),
    ];
    let (dir, root) = project(&[&files[..], settings].concat());
    let cache = dir.path().join("cache");
    for cache in [None, Some(cache.as_path()), Some(cache.as_path())] {
        let linted = lint(&root, &["."], cache);
        assert!(linted.unread().is_empty(), "{:?}", linted.unread());
        let errors: Vec<(&str, u64)> = linted
            .errors()
            .into_iter()
            .map(|(_, path, line)| (path.as_str(), *line))
            .collect();
        assert_eq!(errors, [("own.h", 2)]);
        for (name, line) in [
            ("part.h", 2),
            ("class.h", 3),
            ("own.h", 3),
            ("whole.hpp", 3),
        ] {
            let lines = linted.lines("clang-tidy/bugprone-reserved-identifier", name);
            assert_eq!(lines, [line], "{name}");
        }
    }
}

#[test]
fn an_import_in_a_header_or_in_what_it_includes_is_read() {
    assert_imports_are_read(&[]);
}

#[test]
fn an_import_in_a_header_or_in_what_it_includes_is_read_for_windows() {
    assert_imports_are_read(&[FOR_WINDOWS]);
}

#[test]
fn an_import_in_a_header_beside_listed_sources_is_read() {
    for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"] {
        let settings = format!(
            "Checks: 'clang-diagnostic-*,bugprone-reserved-identifier'\nExtraArgsBefore: ['--target={target}']\n"
        );
        let (_dir, root) = project(&[
            (".clang-tidy", settings.as_bytes()),
            ("main.c", b"int main(void) { return 0; }\n"),
            (
                "kept.h",
                b"#import <Own/Missing.h>\n@class A;\nvoid *_kept(void);\n",
            ),
            ("part.h", b"#include \"mid.h\"\nvoid *_part(void);\n"),
            ("mid.h", b"#import \"leaf.h\"\n"),
            ("leaf.h", b"int leaf(void);\n"),
        ]);
        let database = serde_json::json!([{
            "directory": root,
            "file": "main.c",
            "arguments": ["clang", "-c", "main.c"],
        }]);
        std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
        let linted = lint(&root, &["."], None);
        assert!(linted.unread().is_empty(), "{:?}", linted.unread());
        let errors: Vec<(&str, u64)> = linted
            .errors()
            .into_iter()
            .map(|(_, path, line)| (path.as_str(), *line))
            .collect();
        assert_eq!(errors, [("kept.h", 1)], "{target}");
        for (name, line) in [("kept.h", 3), ("part.h", 2)] {
            let lines = linted.lines("clang-tidy/bugprone-reserved-identifier", name);
            assert_eq!(lines, [line], "{target} {name}");
        }
    }
}

#[test]
fn a_header_that_calls_a_function_of_the_file_that_includes_it_is_no_error() {
    let (_dir, root) = project(&[
        ("a.h", b"static inline int outer(void) { return inner(); }\n"),
        (
            "main.c",
            b"static int inner(void) { return 1; }\n#include \"a.h\"\nint main(void) { return outer(); }\n",
        ),
    ]);
    for target in [".", "a.h"] {
        let linted = lint(&root, &[target], None);
        assert_eq!(linted.found, [], "{target}");
        assert!(linted.failed.is_empty(), "{target} {:?}", linted.failed);
    }
    std::fs::remove_file(root.join("main.c")).unwrap();
    let linted = lint(&root, &["."], None);
    let rule = "clang-tidy/clang-diagnostic-implicit-function-declaration";
    assert_eq!(linted.lines(rule, "a.h"), [1], "{:?}", linted.found);
}
