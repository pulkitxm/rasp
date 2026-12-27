use std::path::Path;
use std::process::Command;

use regex::Regex;

const FILES: &[(&str, &str)] = &[
    ("deploy.sh", "#!/bin/sh\nif [ -f x ];then\necho  hi\nfi\n"),
    ("scripts/ok.sh", "#!/bin/sh\necho ok\n"),
    (
        "scripts/build.sh",
        "#!/bin/bash\nbuild() {\n  echo building\n}\n",
    ),
    ("src/main.c", "int main( ){return 0;}\n"),
    (
        "src/util.c",
        "int add(int a, int b) {\n  return a + b;\n}\n",
    ),
];

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    dir
}

fn project() -> tempfile::TempDir {
    let dir = repo();
    for (rel, text) in FILES {
        write(dir.path(), rel, text);
    }
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn fmt(root: &Path, cache: Option<&Path>, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("fmt")
        .args(args)
        .arg(".")
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS");
    _ = match cache {
        Some(dir) => command
            .env("RASP_CACHE_DIR", dir)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let time = Regex::new(r"\b\d+(?:\.\d+)?(?:ns|µs|us|ms|s)\b").unwrap();
    format!(
        "exit {:?}\n{}",
        output.status.code(),
        time.replace_all(&text, "<time>")
    )
}

fn contents(root: &Path) -> Vec<String> {
    FILES
        .iter()
        .map(|(rel, _)| std::fs::read_to_string(root.join(rel)).unwrap())
        .collect()
}

fn stats(root: &Path, cache: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["cache", "stats"])
        .current_dir(root)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("RASP_NO_CACHE")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn cached_external_fmt_matches_an_uncached_run() {
    let dir = project();
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    let check = ["--check"];
    let uncached = fmt(root, None, &check);
    assert!(
        uncached.contains("deploy.sh"),
        "scripts are formatted: {uncached}"
    );
    assert!(
        uncached.contains("main.c"),
        "C files are formatted: {uncached}"
    );
    assert!(
        !uncached.contains("ok.sh"),
        "clean file not listed: {uncached}"
    );
    assert_eq!(fmt(root, Some(cache.path()), &check), uncached, "cold");
    assert_eq!(fmt(root, Some(cache.path()), &check), uncached, "warm");
    let listed = stats(root, cache.path());
    for tool in ["fmt-shfmt", "fmt-clangformat"] {
        assert!(listed.contains(tool), "{tool} cached: {listed}");
    }

    write(
        root,
        ".editorconfig",
        "[*.sh]\nindent_style = space\nindent_size = 4\n",
    );
    let configured = fmt(root, None, &check);
    assert!(
        configured.contains("build.sh"),
        "editorconfig applies: {configured}"
    );
    assert_eq!(
        fmt(root, Some(cache.path()), &check),
        configured,
        "editorconfig"
    );

    write(
        root,
        "src/.clang-format",
        "BasedOnStyle: Google\nIndentWidth: 4\n",
    );
    let styled = fmt(root, None, &check);
    assert!(
        styled.contains("util.c"),
        "clang-format config applies: {styled}"
    );
    assert_eq!(
        fmt(root, Some(cache.path()), &check),
        styled,
        "clang-format config"
    );

    write(root, "scripts/ok.sh", "#!/bin/sh\necho   ok\n");
    let edited = fmt(root, None, &check);
    assert!(edited.contains("ok.sh"), "edit shows: {edited}");
    assert_eq!(fmt(root, Some(cache.path()), &check), edited, "edited file");

    let copy = repo();
    for (rel, _) in FILES
        .iter()
        .chain(&[(".editorconfig", ""), ("src/.clang-format", "")])
    {
        write(
            copy.path(),
            rel,
            &std::fs::read_to_string(root.join(rel)).unwrap(),
        );
    }
    assert_eq!(
        fmt(root, Some(cache.path()), &[]),
        fmt(copy.path(), None, &[]),
        "write mode"
    );
    assert_eq!(contents(root), contents(copy.path()), "written files");
    assert_eq!(
        fmt(root, Some(cache.path()), &check),
        fmt(copy.path(), None, &check),
        "after writing"
    );
}

const NATIVE: &[(&str, &str)] = &[
    ("clean.ts", "export const a = 1;\n"),
    (
        "messy.ts",
        "export const   b = [1,2]\n\n\n\nexport const c = 'x'",
    ),
    ("windows line.json", "{\"a\":1,\r\n\"b\":[1,\r\n2]}\r\n"),
    ("mark.css", "\u{feff}a{color:red}"),
    ("notes.md", "Title\n===\n\n* \u{e9}\u{1f600}\n"),
    ("broken.ts", "export const = ;\n"),
    ("empty.yaml", ""),
];

#[test]
fn files_a_built_in_formatter_would_change_are_remembered() {
    let (dir, copy) = (repo(), repo());
    for (rel, text) in NATIVE {
        write(dir.path(), rel, text);
        write(copy.path(), rel, text);
    }
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    let check = ["--check"];
    let uncached = fmt(root, None, &check);
    assert!(uncached.contains("messy.ts"), "{uncached}");
    assert_eq!(fmt(root, Some(cache.path()), &check), uncached, "cold");
    let listed = stats(root, cache.path());
    assert!(
        listed.contains(&format!("{} files", NATIVE.len() - 1)),
        "all but the broken file: {listed}"
    );
    assert_eq!(fmt(root, Some(cache.path()), &check), uncached, "warm");

    let diff = ["--diff"];
    let shown = fmt(root, None, &diff);
    assert!(shown.contains("+export const b = [1, 2];"), "{shown}");
    assert_eq!(fmt(root, Some(cache.path()), &diff), shown, "diff");

    write(
        root,
        ".prettierrc",
        "{ \"tabWidth\": 8, \"semi\": false }\n",
    );
    let configured = fmt(root, None, &check);
    assert!(configured.contains("clean.ts"), "{configured}");
    assert_eq!(fmt(root, Some(cache.path()), &check), configured, "config");
    std::fs::remove_file(root.join(".prettierrc")).unwrap();

    write(root, "messy.ts", "export const b = [1, 2];\n");
    let edited = fmt(root, None, &check);
    assert!(!edited.contains("messy.ts"), "{edited}");
    assert_eq!(fmt(root, Some(cache.path()), &check), edited, "edited file");
    write(root, "messy.ts", NATIVE[1].1);

    assert_eq!(
        fmt(root, Some(cache.path()), &[]),
        fmt(copy.path(), None, &[]),
        "write mode"
    );
    for (rel, _) in NATIVE {
        assert_eq!(
            std::fs::read(root.join(rel)).unwrap(),
            std::fs::read(copy.path().join(rel)).unwrap(),
            "{rel}"
        );
    }
    assert_eq!(
        fmt(root, Some(cache.path()), &check),
        fmt(copy.path(), None, &check),
        "after writing"
    );
}

#[cfg(unix)]
#[test]
fn a_changed_global_shfmt_config_formats_every_script_again() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = repo();
    write(dir.path(), "a.sh", "a\n");
    let outside = tempfile::tempdir().unwrap();
    let path = |rel: &str| outside.path().join(rel);
    let shfmt = format!(
        "#!/bin/sh\necho run >> '{}'\nexec cat\n",
        path("log").display()
    );
    write(outside.path(), "shfmt", &shfmt);
    std::fs::set_permissions(path("shfmt"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let runs = |home: &str| {
        write(outside.path(), "log", "");
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check", "."])
            .current_dir(dir.path())
            .env("RASP_SHFMT", path("shfmt"))
            .env("XDG_CONFIG_HOME", path(home))
            .env("RASP_CACHE_DIR", path("cache"))
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        std::fs::read_to_string(path("log"))
            .unwrap()
            .lines()
            .count()
    };
    assert_eq!([runs("home"), runs("home")], [1, 0]);
    write(outside.path(), "home/shfmt/editorconfig", "root = true\n");
    assert_eq!([runs("home"), runs("home")], [1, 0]);
    write(
        outside.path(),
        "home/shfmt/editorconfig",
        "root = true\n[*]\nindent_size = 3\n",
    );
    assert_eq!([runs("home"), runs("home")], [1, 0]);
    assert_eq!([runs("other"), runs("other")], [1, 0]);
}

const BUILT_IN: &[(&str, &str)] = &[
    ("clean.js", "const a = 1;\n"),
    ("long.js", "const b = 1\nconst c = 2\nconst d = 3;\n"),
    ("windows.css", "a{b:c}\r\n"),
    ("no end.md", "*  a\n*  \u{e4}\u{65e5}"),
    ("broken.js", "const = ;\n"),
    ("empty.js", ""),
    ("clean.go", "package a\n\nvar a = 1\n"),
    ("wide.go", "package a\nvar   b=1\n"),
    ("broken.go", "package\n"),
];

fn built_in() -> tempfile::TempDir {
    let dir = repo();
    for (rel, text) in BUILT_IN {
        write(dir.path(), rel, text);
    }
    dir
}

fn cached_files(root: &Path, cache: &Path, name: &str) -> usize {
    let listed = stats(root, cache);
    let line = listed
        .lines()
        .find(|line| line.split_whitespace().next() == Some(name));
    let count = line.and_then(|line| line.split_whitespace().nth(1));
    count.map_or(0, |count| count.parse().unwrap())
}

#[test]
fn a_file_that_needs_formatting_is_known_to_the_next_check() {
    let dir = built_in();
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    let cached = |args: &[&str]| fmt(root, Some(cache.path()), args);
    let uncached = |args: &[&str]| fmt(root, None, args);
    let report = uncached(&["--check"]);
    for name in [
        "long.js",
        "windows.css",
        "no end.md",
        "wide.go",
        "broken.js",
    ] {
        assert!(report.contains(name), "{name}: {report}");
    }
    for run in ["cold", "warm", "third"] {
        assert_eq!(cached(&["--check"]), report, "{run}");
        assert_eq!(cached_files(root, cache.path(), "fmt"), 5, "{run}");
        assert_eq!(cached_files(root, cache.path(), "fmt-gofmt"), 2, "{run}");
    }
    assert_eq!(cached(&["--diff"]), uncached(&["--diff"]), "diff");
    assert_eq!(cached(&["--check"]), report, "check after diff");
    assert_eq!(
        cached(&["--check", "--diff"]),
        uncached(&["--check", "--diff"]),
        "both"
    );

    write(root, "long.js", "const b = 1\n");
    write(root, "clean.go", "package a\n\nvar  a = 1\n");
    let edited = uncached(&["--check"]);
    assert_ne!(edited, report);
    assert_eq!(cached(&["--check"]), edited, "edited");
    write(root, ".prettierrc.json", "{\"semi\":false}");
    let configured = uncached(&["--check"]);
    assert_ne!(configured, edited);
    assert_eq!(cached(&["--check"]), configured, "another config");
}

#[test]
fn a_known_file_that_needs_formatting_is_still_written() {
    let (dir, other) = (built_in(), built_in());
    for dir in [&dir, &other] {
        std::fs::remove_file(dir.path().join("broken.go")).unwrap();
    }
    let cache = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        drop(fmt(dir.path(), Some(cache.path()), &["--check"]));
    }
    for run in ["first", "second"] {
        assert_eq!(
            fmt(dir.path(), Some(cache.path()), &[]),
            fmt(other.path(), None, &[]),
            "{run}"
        );
        for (rel, _) in BUILT_IN.iter().filter(|(rel, _)| *rel != "broken.go") {
            assert_eq!(
                std::fs::read(dir.path().join(rel)).unwrap(),
                std::fs::read(other.path().join(rel)).unwrap(),
                "{run} {rel}"
            );
        }
        assert_eq!(
            fmt(dir.path(), Some(cache.path()), &["--check"]),
            fmt(other.path(), None, &["--check"]),
            "{run}"
        );
    }
    let long = std::fs::read_to_string(dir.path().join("long.js")).unwrap();
    assert_eq!(long, "const b = 1;\nconst c = 2;\nconst d = 3;\n");
}
