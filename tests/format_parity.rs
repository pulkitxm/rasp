use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn official(env: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(env) {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "{env} must point at the official {name} binary in CI"
    );
    None
}

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn piped(program: &Path, args: &[String], dir: &Path, text: &str) -> String {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{} failed", program.display());
    String::from_utf8(output.stdout).unwrap()
}

fn check(files: &[(&str, &str)], official: &Path, args: impl Fn(&Path, &str) -> Vec<String>) {
    let (_dir, root) = project(files);
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let (_expected_dir, expected) = project(files);
    let mut changed = 0;
    for (rel, original) in files {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        let Some(dir) = expected.join(rel).parent().map(Path::to_path_buf) else {
            continue;
        };
        if args(&expected, rel).is_empty() {
            assert_eq!(got, *original, "{rel} is left alone");
            continue;
        }
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            piped(official, &args(&expected, rel), &dir, original),
            "{rel} differs from {}",
            official.display()
        );
    }
    assert!(changed > 0, "the corpus needed formatting");
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "rasp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn c_family_matches_clang_format() {
    let Some(clang_format) = official("RASP_PARITY_CLANG_FORMAT", "clang-format") else {
        return;
    };
    let files = [
        (
            "src/main.c",
            "#include <stdio.h>\nint main(int argc,char**argv){if(argc>1){printf(\"%s\\n\",argv[1]);}return 0;}\n",
        ),
        (
            "src/vec.hpp",
            "#pragma once\n#include <vector>\nnamespace demo{template<typename T>class Vec{public:Vec(){}std::vector<T> items;};}\n",
        ),
        (
            "lib/widget.cc",
            "#include \"widget.h\"\nvoid Widget::draw( int x , int y ){ for(int i=0;i<x;++i){ paint(i,y); } }\n",
        ),
        (
            "lib/.clang-format",
            "BasedOnStyle: Google\nIndentWidth: 4\n",
        ),
        (
            "lib/widget.h",
            "class Widget{public:void draw(int x,int y);void paint(int,int);};\n",
        ),
    ];
    check(&files, &clang_format, |root, rel| {
        if rel.ends_with(".clang-format") {
            return Vec::new();
        }
        vec![format!("--assume-filename={}", root.join(rel).display())]
    });
}
