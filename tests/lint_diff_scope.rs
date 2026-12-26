use std::path::Path;
use std::process::{Command, Output};

const RUBY: &str = "# frozen_string_literal: true\n\nputs \"a\"\n";
const SCRIPT: &str = "var x = 1;\nexport { x };\n";
const PYTHON: &str = "import os\n";
const LIBRARY: &str = "pub fn first(all: &[u8]) -> bool {\n    return all.is_empty();\n}\n";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = project.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    project
}

fn lint(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn shown(output: &Output) -> (String, String) {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace('\\', "/");
    (text(&output.stdout), text(&output.stderr))
}

fn names_what_has_no_diff(root: &Path, args: &[&str], file: &str) {
    let output = lint(root, args);
    let (out, error) = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {out}{error}");
    let named = error
        .lines()
        .any(|line| line.contains("there is no diff of") && line.contains(file));
    assert!(named, "{args:?}: {out}{error}");
}

const NO_VAR: (&str, &str) = (".oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n");

#[test]
fn a_diff_names_every_file_that_a_fix_would_change_without_a_diff() {
    let project = project(&[NO_VAR, ("a.js", SCRIPT), ("r.rb", RUBY)]);
    let root = project.path();
    for (file, text) in [("a.js", SCRIPT), ("r.rb", RUBY)] {
        for more in [
            &[][..],
            &["--exit-zero"],
            &["--quiet"],
            &["--fix"],
            &["--output-format", "json"],
        ] {
            let args: Vec<&str> = ["--diff", file].iter().chain(more).copied().collect();
            names_what_has_no_diff(root, &args, file);
            let after = std::fs::read_to_string(root.join(file)).unwrap();
            assert_eq!(after, text, "{args:?} changed the file");
        }
        let output = lint(root, &["--fix", file]);
        let after = std::fs::read_to_string(root.join(file)).unwrap();
        assert_ne!(after, text, "{output:?}");
        let output = lint(root, &["--diff", file]);
        let (out, error) = shown(&output);
        assert_eq!(output.status.code(), Some(0), "{file}: {out}{error}");
        assert!(!error.contains("no diff"), "{file}: {error}");
    }
}

#[test]
fn a_diff_of_rust_is_named_as_left_out() {
    let project = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", LIBRARY),
    ]);
    names_what_has_no_diff(project.path(), &["--diff", "src/lib.rs"], "src/lib.rs");
    let after = std::fs::read_to_string(project.path().join("src/lib.rs")).unwrap();
    assert_eq!(after, LIBRARY);
}

#[test]
fn a_diff_of_a_mixed_folder_shows_python_and_names_the_rest() {
    let project = project(&[
        NO_VAR,
        ("a.js", SCRIPT),
        ("p.py", PYTHON),
        ("r.rb", RUBY),
        ("s.rb", RUBY),
    ]);
    let output = lint(project.path(), &["--diff"]);
    let (out, error) = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{out}{error}");
    assert!(out.contains("-import os"), "{out}");
    assert!(error.contains("there is no diff of a.js:"), "{error}");
    let ruby = "there is no diff of r.rb and 1 other file:";
    assert!(error.contains(ruby), "{error}");
}

#[test]
fn a_diff_without_anything_to_fix_elsewhere_keeps_its_exit_code() {
    let clean = "# frozen_string_literal: true\n\nputs 'a'\n";
    let unfixable = "export const a = 1 == NaN;\n";
    let project = project(&[
        ("a.js", unfixable),
        ("p.py", PYTHON),
        ("r.rb", clean),
        ("q.py", "a = 1\n"),
    ]);
    for (args, code) in [
        (&["--diff"][..], 1),
        (&["--diff", "p.py"], 1),
        (&["--diff", "q.py"], 0),
        (&["--diff", "r.rb"], 0),
        (&["--diff", "a.js"], 0),
    ] {
        let output = lint(project.path(), args);
        let (out, error) = shown(&output);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {out}{error}");
        assert!(!error.contains("no diff"), "{args:?}: {error}");
    }
}
