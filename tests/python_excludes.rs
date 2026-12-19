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
    for sub in ["generated", "legacy", "pkg", "only_named"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    std::fs::write(
        root.join("rasp.toml"),
        "[files]\nexclude = [\"generated/**\", \"only_named\"]\n",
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
        "only_named/kept.py",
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

const KEPT: [&str; 5] = [
    "keep_old.py",
    "local.py",
    "main.py",
    "only_named/kept.py",
    "pkg/mod.py",
];
const SKIPPED: [&str; 6] = [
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
    assert!(text.contains("5 files need formatting"), "{text}");
    assert_only_kept(&text);
}

#[test]
fn lint_skips_python_that_rasp_excludes() {
    let dir = project();
    let (text, code) = rasp(dir.path(), &["lint"]);
    assert_eq!(code, Some(1), "{text}");
    assert_only_kept(&text);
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
