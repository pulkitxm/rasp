#[path = "support/clang_tidy.rs"]
mod support;

use support::{lint, lint_with, project};

const SLIP: &str = "int slip(int a) {\n  if (a = 1) return 2;\n  return 3;\n}\n";

const RULE: &str = "clang-tidy/bugprone-assignment-in-if-condition";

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
    assert_eq!(linted.code, Some(0));
    assert!(linted.errors().is_empty(), "{:?}", linted.found);
    assert_eq!(linted.lines(RULE, "box.inl"), [4], "{:?}", linted.found);
}
