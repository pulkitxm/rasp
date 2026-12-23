#![cfg(feature = "sql")]

use std::path::Path;
use std::process::Command;

use regex::Regex;

const FILES: &[(&str, &str)] = &[
    ("clean.sql", "SELECT a FROM b;\n"),
    ("messy.sql", "SELECT  a from b;\r\n"),
    ("bom.sql", "\u{feff}SELECT  a FROM b"),
    ("empty.sql", ""),
    ("broken.sql", "SELECT FROM WHERE (;\n"),
    (
        "inline.sql",
        "-- sqruff:max_line_length:20\nSELECT aaaaaaaa, bbbbbbbb FROM cccccccc;\n",
    ),
    ("with space/a.sql", "SELECT a from \"\u{e9}\u{1f600}\";\n"),
];

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    for (rel, text) in FILES {
        write(dir.path(), rel, text);
    }
    dir
}

fn rasp(root: &Path, cache: Option<&Path>, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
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
        time.replace_all(&text, "TIME")
    )
}

fn same(root: &Path, cache: &Path, step: &str) -> String {
    let mut all = String::new();
    for args in [&["fmt", "--check"][..], &["fmt", "--diff"], &["lint"]] {
        let fresh = rasp(root, None, args);
        for run in ["first", "second"] {
            assert_eq!(
                rasp(root, Some(cache), args),
                fresh,
                "{args:?}, {step}, {run} run"
            );
        }
        all.push_str(&fresh);
    }
    all
}

#[test]
fn sql_files_are_known_until_they_or_their_settings_change() {
    let dir = project();
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    let cache = cache.path();
    let start = same(root, cache, "start");
    assert!(start.contains("could not be parsed"), "{start}");
    let stats = rasp(root, Some(cache), &["cache", "stats"]);
    assert!(stats.contains("fmt-sqruff  7 files"), "{stats}");
    assert!(stats.contains("lint-sqruff 6 files"), "{stats}");

    let policy = "[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = lower\n";
    write(root, "with space/.sqruff", policy);
    let nested = same(root, cache, "settings of a folder");
    assert_ne!(nested, start);
    write(root, ".sqruff", policy);
    let all = same(root, cache, "settings of the project");
    assert!(all.contains("clean.sql"), "{all}");
    write(root, ".sqruff", "[sqruff]\ndialect = nothing\n");
    let wrong = same(root, cache, "settings that cannot be used");
    assert!(wrong.contains("unknown dialect"), "{wrong}");
    std::fs::remove_file(root.join(".sqruff")).unwrap();
    std::fs::remove_file(root.join("with space/.sqruff")).unwrap();
    assert_eq!(same(root, cache, "no settings"), start);

    write(root, "clean.sql", "SELECT a from b;\n");
    let edited = same(root, cache, "edited with the same size");
    assert!(edited.contains("clean.sql"), "{edited}");
}

#[test]
fn a_known_sql_file_is_written_as_without_the_cache() {
    let known = project();
    let fresh = project();
    let cache = tempfile::tempdir().unwrap();
    drop(rasp(known.path(), Some(cache.path()), &["fmt", "--check"]));
    assert_eq!(
        rasp(known.path(), Some(cache.path()), &["fmt"]),
        rasp(fresh.path(), None, &["fmt"])
    );
    for (rel, _) in FILES {
        assert_eq!(
            std::fs::read(known.path().join(rel)).unwrap(),
            std::fs::read(fresh.path().join(rel)).unwrap(),
            "{rel}"
        );
    }
}
