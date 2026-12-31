use std::path::Path;
use std::process::Command;

const FILES: [(&str, &str); 10] = [
    ("A.java", "class A { void f(){ int a=1; } }\n"),
    ("a.js", "debugger;\n"),
    ("a.kt", "fun f() { val a = 1; }\n"),
    ("a.proto", "syntax = \"proto3\";\nmessage a {}\n"),
    ("a.py", "import os\n"),
    ("a.rb", "puts \"a\" if (x = 2)\n"),
    ("a.sql", "select a from b where a = null;\n"),
    ("a.swift", "let a = 1;\n"),
    ("a.tf", "variable \"a\" {}\n"),
    ("a.ts", "debugger;\n"),
];

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for folder in ["keep", "skip/deep", "skip"] {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        for (name, text) in FILES {
            std::fs::write(dir.path().join(folder).join(name), text).unwrap();
        }
    }
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn linted(dir: &Path, args: &[&str]) -> Vec<String> {
    let ran = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .args(args)
        .env("RASP_OFFLINE", "1")
        .env("RASP_CACHE_DIR", dir.join(".git/cache"))
        .current_dir(dir)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&ran.stdout)
        .unwrap_or_else(|_| panic!("{args:?}: {}", String::from_utf8_lossy(&ran.stderr)));
    let mut paths: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| found["path"].as_str().unwrap().replace('\\', "/"))
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn all_in(folders: &[&str]) -> Vec<String> {
    let mut paths: Vec<String> = folders
        .iter()
        .flat_map(|folder| FILES.map(|(name, _)| format!("{folder}/{name}")))
        .collect();
    paths.sort();
    paths
}

#[test]
fn every_linter_leaves_out_what_raspignore_names() {
    let everything = project(&[]);
    assert_eq!(
        linted(everything.path(), &[]),
        all_in(&["keep", "skip", "skip/deep"])
    );
    let dir = project(&[(".raspignore", "/skip/\n")]);
    assert_eq!(linted(dir.path(), &[]), all_in(&["keep"]));
    assert_eq!(
        linted(dir.path(), &["skip"]),
        all_in(&["skip", "skip/deep"])
    );
    for (name, _) in FILES {
        let file = format!("skip/{name}");
        assert_eq!(linted(dir.path(), &[&file]), [file.as_str()]);
    }
    let nested = project(&[("skip/.raspignore", "deep\n")]);
    assert_eq!(linted(nested.path(), &[]), all_in(&["keep", "skip"]));
    assert_eq!(linted(nested.path(), &["skip"]), all_in(&["skip"]));
    let back = project(&[
        (".raspignore", "a.*\nA.java\n"),
        ("skip/.raspignore", "!a.*\n!A.java\n"),
    ]);
    assert_eq!(linted(back.path(), &[]), all_in(&["skip", "skip/deep"]));
}

#[test]
fn every_linter_leaves_out_what_the_config_excludes() {
    let dir = project(&[("rasp.toml", "[files]\nexclude = [\"skip\"]\n")]);
    assert_eq!(linted(dir.path(), &[]), all_in(&["keep"]));
    assert_eq!(linted(dir.path(), &["skip"]), Vec::<String>::new());
    for (name, _) in FILES {
        let file = format!("skip/{name}");
        assert_eq!(linted(dir.path(), &[&file]), [file.as_str()]);
    }
    let nested = project(&[("skip/rasp.toml", "[files]\nexclude = [\"deep\"]\n")]);
    assert_eq!(linted(nested.path(), &[]), all_in(&["keep", "skip"]));
}

#[cfg(unix)]
#[test]
fn a_folder_with_a_second_name_leaves_out_the_same_files() {
    let dir = project(&[("rasp.toml", "[files]\nexclude = [\"skip\"]\n")]);
    let place = tempfile::tempdir().unwrap();
    let link = place.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let link = [link.to_str().unwrap()];
    assert_eq!(linted(dir.path(), &link), all_in(&["keep"]));
    let from_outside = linted(place.path(), &link);
    assert_eq!(from_outside.len(), FILES.len(), "{from_outside:?}");
    assert!(
        from_outside.iter().all(|path| path.contains("keep/")),
        "{from_outside:?}"
    );
}

#[test]
fn a_tool_that_reads_whole_packages_says_nothing_about_a_left_out_file() {
    let call = "import \"fmt\"\n\nfunc F() { fmt.Printf(\"%d\\n\", \"x\") }\n";
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("gen")).unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::write(dir.path().join("go.mod"), "module a\n\ngo 1.21\n").unwrap();
    std::fs::write(dir.path().join("a.go"), format!("package a\n\n{call}")).unwrap();
    std::fs::write(
        dir.path().join("gen/a.go"),
        format!("package gen\n\n{call}"),
    )
    .unwrap();
    assert_eq!(linted(dir.path(), &[]), ["a.go", "gen/a.go"]);
    std::fs::write(dir.path().join(".raspignore"), "gen\n").unwrap();
    assert_eq!(linted(dir.path(), &[]), ["a.go"]);
    assert_eq!(linted(dir.path(), &["gen"]), ["a.go", "gen/a.go"]);
}
