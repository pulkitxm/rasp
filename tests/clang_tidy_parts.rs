#[path = "support/clang_tidy.rs"]
mod support;

use support::{lint, project};

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

fn lacking(files: &[(&str, &[u8])]) -> Vec<(String, u64)> {
    let (_dir, root) = project(files);
    let linted = lint(&root, &["part.inl"], None);
    assert!(linted.failed.is_empty(), "{:?}", linted.failed);
    let found = linted.found.into_iter();
    found
        .filter(|(rule, _, _)| rule.starts_with("clang-tidy/clang-diagnostic-undefined-"))
        .map(|(_, path, line)| (path, line))
        .collect()
}

const PART: &str = "static int helper(int a);\ninline int twice(int a);\ninline int used(int a) { return helper(a) + twice(a); }\n";

const DEFINED: &str = "#include \"part.inl\"\nstatic int helper(int a) { return a; }\ninline int twice(int a) { return 2 * a; }\nint all(void) { return used(1); }\n";

#[test]
fn a_function_that_only_the_includer_defines_is_no_warning_in_the_part() {
    let both = vec![("part.inl".to_owned(), 1), ("part.inl".to_owned(), 2)];
    let missing = "#include \"part.inl\"\nint all(void) { return used(1); }\n";
    let broken = format!("#include \"nowhere.h\"\n{DEFINED}");
    let left_out = "#ifdef NEVER\n#include \"part.inl\"\n#endif\nint none;\n";
    let part = ("part.inl", PART.as_bytes());
    let one = |text: &str| lacking(&[part, ("whole.cpp", text.as_bytes())]);
    assert_eq!(one(DEFINED), []);
    assert_eq!(one(missing), both);
    assert_eq!(one(&broken), both);
    assert_eq!(one(left_out), both);
    assert_eq!(
        lacking(&[
            part,
            ("a.cpp", left_out.as_bytes()),
            ("b.cpp", left_out.as_bytes()),
            ("c.cpp", left_out.as_bytes()),
            ("d.cpp", DEFINED.as_bytes()),
        ]),
        []
    );
}

#[test]
fn a_function_that_nobody_defines_stays_a_warning_in_a_header_of_the_part() {
    let part = "#include \"decl.h\"\ninline int used(int a) { return helper(a); }\n";
    let found = lacking(&[
        ("decl.h", b"#pragma once\nstatic int helper(int a);\n"),
        ("part.inl", part.as_bytes()),
        (
            "a.cpp",
            b"#include \"part.inl\"\nint all() { return used(1); }\n",
        ),
    ]);
    assert_eq!(found, [("decl.h".to_owned(), 2)]);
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
    assert_eq!(linted.code, Some(0));
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    assert_eq!(linted.lines(RULE, "box.inl"), [4], "{:?}", linted.found);
}

#[cfg(unix)]
mod cuda {
    use std::path::{Path, PathBuf};

    use super::support::{lint, lint_with, project};

    fn toolkit(dir: &Path) -> PathBuf {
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

    #[test]
    fn a_cuda_source_is_linted_again_when_the_toolkit_appears() {
        let source = "#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
        for listed in [false, true] {
            let (dir, root) = project(&[("wide.cu", source.as_bytes())]);
            if listed {
                let database = serde_json::json!([{
                    "directory": root,
                    "file": "wide.cu",
                    "arguments": ["clang++", "-c", "wide.cu"],
                }]);
                std::fs::write(root.join("compile_commands.json"), database.to_string()).unwrap();
            }
            let cache = dir.path().join("cache");
            for _ in 0..2 {
                let linted = lint(&root, &["wide.cu"], Some(&cache));
                assert!(!linted.errors().is_empty() || !linted.failed.is_empty());
            }
            let toolkit = toolkit(dir.path());
            let path = std::env::var_os("PATH").unwrap();
            let path = std::iter::once(toolkit.join("bin")).chain(std::env::split_paths(&path));
            let path = std::env::join_paths(path).unwrap();
            let linted = lint_with(&root, &["wide.cu"], Some(&cache), &[("PATH", &path)]);
            assert!(linted.failed.is_empty(), "{listed} {:?}", linted.failed);
            assert!(
                linted.errors().iter().all(|error| error.1 != "wide.cu"),
                "{listed} {:?}",
                linted.found
            );
        }
    }

    #[test]
    fn a_cuda_source_of_the_database_keeps_its_toolkit_beside_one_without() {
        let source = b"#include \"cuda_runtime.h\"\nint wide(void) { return WIDTH; }\n";
        let names: Vec<String> = (0..24).map(|at| format!("b/{at}.cu")).collect();
        let mut files: Vec<(&str, &[u8])> = names
            .iter()
            .map(|name| (name.as_str(), &source[..]))
            .collect();
        files.push(("a/0.cu", b"#ifdef LISTED\n#error listed\n#endif\nint a;\n"));
        let (dir, root) = project(&files);
        let path = format!("--cuda-path={}", toolkit(dir.path()).display());
        let entries: Vec<_> = names
            .iter()
            .map(|name| {
                serde_json::json!({
                    "directory": root,
                    "file": name,
                    "arguments": ["clang++", path, "-DLISTED", "-c", name],
                })
            })
            .collect();
        let database = serde_json::Value::from(entries).to_string();
        std::fs::write(root.join("compile_commands.json"), database).unwrap();
        let linted = lint(&root, &["."], None);
        let wrong = |text: &str| text.contains(".cu");
        assert!(
            !linted.failed.iter().any(|text| wrong(text)),
            "{:?}",
            linted.failed
        );
        assert!(
            !linted.errors().iter().any(|error| wrong(&error.1)),
            "{:?}",
            linted.found
        );
    }
}
