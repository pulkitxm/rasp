use std::path::Path;
use std::process::{Command, Output};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    for sub in ["generated", "legacy", "pkg", "named"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    std::fs::write(
        root.join("rasp.toml"),
        "[files]\nexclude = [\"generated/**\", \"named\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".raspignore"),
        "legacy/\n*_old.py\n!keep_old.py\n",
    )
    .unwrap();
    std::fs::write(root.join("pkg/.raspignore"), "local.py\n").unwrap();
    for file in [
        "main.py",
        "local.py",
        "keep_old.py",
        "a_old.py",
        "generated/gen.py",
        "legacy/leg.py",
        "pkg/local.py",
        "pkg/mod.py",
        "named/left.py",
    ] {
        std::fs::write(root.join(file), "import os\nx=1\n").unwrap();
    }
    std::fs::write(root.join("legacy/broken.ipynb"), "{ not json").unwrap();
    std::fs::write(root.join("generated/broken.ipynb"), "{ not json").unwrap();
    dir
}

fn rasp(dir: &Path, args: &[&str]) -> (String, Option<i32>) {
    let output: Output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", dir.join(".cache-for-test"))
        .env_remove("GITHUB_ACTIONS")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .replace('\\', "/");
    (text, output.status.code())
}

const KEPT: [&str; 4] = ["keep_old.py", "local.py", "main.py", "pkg/mod.py"];
const SKIPPED: [&str; 7] = [
    "named/",
    "generated/",
    "legacy/",
    "a_old.py",
    "pkg/local.py",
    "broken.ipynb",
    "invalid-syntax",
];

fn assert_only_kept(text: &str) {
    for kept in KEPT {
        assert!(text.contains(&format!("--> {kept}:")), "{kept}: {text}");
    }
    for skipped in SKIPPED {
        assert!(!text.contains(skipped), "{skipped}: {text}");
    }
}

#[test]
fn fmt_skips_python_that_rasp_excludes() {
    let dir = project();
    let (text, code) = rasp(dir.path(), &["fmt", "--check"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("4 files need formatting"), "{text}");
    assert_only_kept(&text);
}

#[test]
fn lint_skips_python_that_rasp_excludes() {
    let dir = project();
    let (text, code) = rasp(dir.path(), &["lint", "--output-format", "full"]);
    assert_eq!(code, Some(1), "{text}");
    assert_only_kept(&text);
}

#[test]
fn explicit_paths_skip_what_rasp_excludes() {
    let dir = project();
    let paths = [
        "main.py",
        "local.py",
        "keep_old.py",
        "a_old.py",
        "legacy/leg.py",
        "generated/gen.py",
        "pkg",
        "pkg/local.py",
        "named/left.py",
    ];
    for command in [
        &["fmt", "--check", "--force-exclude"][..],
        &["lint", "--output-format", "full", "--force-exclude"][..],
    ] {
        let args: Vec<&str> = command.iter().copied().chain(paths).collect();
        let (text, code) = rasp(dir.path(), &args);
        assert_eq!(code, Some(1), "{text}");
        let (warnings, report): (Vec<&str>, Vec<&str>) =
            text.lines().partition(|line| line.starts_with("warning: "));
        assert_only_kept(&report.join("\n"));
        if command[0] == "fmt" {
            for skipped in [
                "a_old.py",
                "legacy/leg.py",
                "generated/gen.py",
                "pkg/local.py",
            ] {
                assert!(
                    warnings.iter().any(|line| line.contains(skipped)),
                    "{skipped}: {text}"
                );
            }
        }
    }
}

#[test]
fn a_nested_raspignore_applies_from_a_subdirectory() {
    let dir = project();
    let (text, code) = rasp(&dir.path().join("pkg"), &["fmt", "--check"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("--> mod.py:"), "{text}");
    assert!(!text.contains("local.py"), "{text}");
}

#[test]
fn fmt_writes_only_the_files_rasp_keeps() {
    let dir = project();
    let (text, code) = rasp(dir.path(), &["fmt"]);
    assert_eq!(code, Some(0), "{text}");
    let read = |file: &str| std::fs::read_to_string(dir.path().join(file)).unwrap();
    assert_eq!(read("main.py"), "import os\n\nx = 1\n");
    for untouched in [
        "generated/gen.py",
        "legacy/leg.py",
        "a_old.py",
        "pkg/local.py",
    ] {
        assert_eq!(read(untouched), "import os\nx=1\n", "{untouched}");
    }
}

fn reported(text: &str) -> Vec<String> {
    let mut found: Vec<String> = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix(" --> ")
                .map(|rest| rest.split(':').next().unwrap_or(rest))
                .or_else(|| {
                    line.strip_prefix("would reformat ")
                        .and_then(|rest| rest.split("  ").next())
                })
        })
        .map(str::to_owned)
        .collect();
    found.sort();
    found
}

#[test]
fn python_and_javascript_skip_the_same_exclude_patterns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("rasp.toml"),
        "[files]\nexclude = [\"slashdir/\", \"starstar/**\", \"*.gen.*\", \"src/*.*\", \"legacy\", \"/lead\", \"./deep/x/only.*\"]\n",
    )
    .unwrap();
    let stems = [
        "slashdir/a",
        "starstar/a",
        "deep/x/b.gen",
        "src/top",
        "src/a/nested",
        "legacy/l",
        "keep",
        "lead/a",
        "deep/x/only",
        "deep/x/other",
    ];
    for stem in stems {
        let path = root.join(stem);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(root.join(format!("{stem}.py")), "x=1\n").unwrap();
        std::fs::write(root.join(format!("{stem}.js")), "const a = [1,2]\n").unwrap();
    }
    let (text, code) = rasp(root, &["fmt", "--check"]);
    assert_eq!(code, Some(1), "{text}");
    let found = reported(&text);
    let python: Vec<&str> = found
        .iter()
        .filter_map(|file| file.strip_suffix(".py"))
        .collect();
    let javascript: Vec<&str> = found
        .iter()
        .filter_map(|file| file.strip_suffix(".js"))
        .collect();
    assert_eq!(python, javascript, "{text}");
    assert_eq!(python, ["deep/x/other", "keep"], "{text}");
}

#[test]
fn thousands_of_excluded_files_stay_out_of_ruff() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("rasp.toml"),
        "[files]\nexclude = [\"vendor/**\", \"**/*_pb2.py\"]\n",
    )
    .unwrap();
    std::fs::write(root.join(".raspignore"), "*_gen.py\n").unwrap();
    for package in 0..20 {
        let vendor = root.join(format!("vendor/pkg{package}"));
        let proto = root.join(format!("app/proto{package}"));
        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::create_dir_all(&proto).unwrap();
        for file in 0..100 {
            std::fs::write(vendor.join(format!("m{file}.py")), "x=1\n").unwrap();
            std::fs::write(proto.join(format!("m{file}_pb2.py")), "x=1\n").unwrap();
            std::fs::write(proto.join(format!("m{file}_gen.py")), "x=1\n").unwrap();
        }
        std::fs::write(proto.join("kept.py"), "import os\nx=1\n").unwrap();
    }
    let (text, code) = rasp(root, &["fmt", "--check"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("20 files need formatting"), "{text}");
    assert!(!text.contains("vendor/"), "{text}");
    assert!(!text.contains("_pb2"), "{text}");
    assert!(!text.contains("_gen"), "{text}");
    let (text, code) = rasp(root, &["lint"]);
    assert_eq!(code, Some(1), "{text}");
    assert_eq!(text.matches("F401").count(), 20, "{text}");
    assert!(!text.contains("vendor/"), "{text}");
    assert!(!text.contains("_pb2"), "{text}");
    assert!(!text.contains("_gen"), "{text}");
}

#[test]
fn every_ruff_config_that_ruff_reads_counts_when_its_folder_is_excluded_above() {
    for (root, files, found) in [
        (
            "exclude = [\"docs\"]\n",
            [
                ("dist/ruff.toml", "line-length = 50\n"),
                ("dist/a.py", "import os\n"),
            ],
            "F401",
        ),
        (
            "extend-exclude = [\"skipped\"]\n",
            [
                ("pkg/skipped/sub/ruff.toml", "lint.select = [\"E711\"]\n"),
                ("pkg/skipped/sub/a.py", "x = 1\nprint(x == None)\n"),
            ],
            "E711",
        ),
    ] {
        let dir = project();
        let write = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("ruff.toml", root);
        write("pkg/ruff.toml", "line-length = 60\n");
        for (name, text) in files {
            write(name, text);
        }
        let (shown, code) = rasp(dir.path(), &["lint", "--no-fix"]);
        let line = |line: &str| line.contains(found) && line.contains(files[1].0);
        let (json, _) = rasp(
            dir.path(),
            &["lint", "--no-fix", "--output-format", "concise"],
        );
        assert!(json.lines().any(line), "{shown}\n{json}");
        assert_eq!(code, Some(1), "{shown}");
    }
}

#[test]
fn a_path_that_is_spelled_in_another_way_keeps_the_rules_for_paths() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/gen")).unwrap();
    std::fs::write(
        dir.path().join("ruff.toml"),
        "extend-exclude = [\"src/gen\"]\n[lint.per-file-ignores]\n\"src/c.py\" = [\"F401\"]\n",
    )
    .unwrap();
    for file in ["src/a.py", "src/c.py", "src/gen/b.py"] {
        std::fs::write(dir.path().join(file), "import os\n").unwrap();
    }
    for (folder, target) in [
        ("", "src"),
        ("", "./src"),
        ("", "src//"),
        ("", "."),
        ("src", "."),
        ("src", "../src"),
    ] {
        let args = ["lint", "--no-fix", "--output-format", "concise", target];
        let (shown, code) = rasp(&dir.path().join(folder), &args);
        assert_eq!(shown.matches("F401").count(), 1, "{target}: {shown}");
        assert_eq!(code, Some(1), "{target}: {shown}");
    }
}

#[test]
fn a_warning_about_a_config_is_said_when_a_folder_that_ruff_skips_holds_the_same() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("ruff.toml", "line-length = 80\n"),
        ("outer/ruff.toml", "extend-exclude = [\"skipme\"]\n"),
        ("outer/a.py", "x = 1\n"),
        ("outer/skipme/ruff.toml", "lint.select = [\"D211\"]\n"),
        ("outer/skipme/a.py", "x = 1\n"),
        ("zed/ruff.toml", "lint.select = [\"D211\"]\n"),
        ("zed/a.py", "x = 1\n"),
    ] {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let (shown, _) = rasp(dir.path(), &["lint", "--no-fix", "--extend-select", "D203"]);
    assert_eq!(shown.matches("are incompatible").count(), 1, "{shown}");
}
