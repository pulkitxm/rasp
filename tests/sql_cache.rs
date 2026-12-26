#![cfg(feature = "sql")]

use std::path::{Path, PathBuf};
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

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("work/project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    for (rel, text) in FILES {
        write(&root, rel, text);
    }
    (dir, root)
}

fn rasp(root: &Path, cache: Option<&Path>, args: &[&str]) -> String {
    let home = root.ancestors().nth(2).unwrap().join("home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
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
    let compared = |args: &[&str]| {
        let known = || ["first", "second"].map(|run| (run, rasp(root, Some(cache), args)));
        let (fresh, known) = rayon::join(|| rasp(root, None, args), known);
        for (run, known) in known {
            assert_eq!(known, fresh, "{args:?}, {step}, {run} run");
        }
        fresh
    };
    let fmt = || [&["fmt", "--check"][..], &["fmt", "--diff"]].map(compared);
    let (fmt, lint) = rayon::join(fmt, || compared(&["lint"]));
    fmt.concat() + &lint
}

#[test]
fn sql_files_are_known_until_they_or_their_settings_change() {
    let (dir, root) = project();
    let root = &root;
    let cache = tempfile::tempdir().unwrap();
    let cache = cache.path();
    let start = same(root, cache, "start");
    assert!(start.contains("could not be parsed"), "{start}");
    let kept = || {
        let stats = rasp(root, Some(cache), &["cache", "stats"]);
        assert!(stats.contains("fmt-sqruff  6 files"), "{stats}");
        assert!(stats.contains("lint-sqruff 6 files"), "{stats}");
    };
    kept();

    let policy = "[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy = lower\n";
    write(root, "with space/.sqruff", policy);
    let nested = same(root, cache, "settings of a folder");
    assert_ne!(nested, start);
    kept();
    write(root, ".sqruff", policy);
    let all = same(root, cache, "settings of the project");
    assert!(all.contains("clean.sql"), "{all}");
    write(root, ".sqruff", "[sqruff]\ndialect = nothing\n");
    let wrong = same(root, cache, "settings that cannot be used");
    assert!(wrong.contains("unknown dialect"), "{wrong}");
    std::fs::remove_file(root.join(".sqruff")).unwrap();
    std::fs::remove_file(root.join("with space/.sqruff")).unwrap();
    assert_eq!(same(root, cache, "no settings"), start);
    for place in ["home/.sqruff", "work/.sqruff"] {
        write(dir.path(), place, policy);
        assert_eq!(same(root, cache, place), all, "{place}");
        std::fs::remove_file(dir.path().join(place)).unwrap();
        assert_eq!(same(root, cache, "no settings again"), start);
    }
    kept();

    write(root, "clean.sql", "SELECT a from b;\n");
    let edited = same(root, cache, "edited with the same size");
    assert!(edited.contains("clean.sql"), "{edited}");
}

#[test]
fn a_known_sql_file_is_written_as_without_the_cache() {
    let (_known, known) = project();
    let (_fresh, fresh) = project();
    let cache = tempfile::tempdir().unwrap();
    drop(rasp(&known, Some(cache.path()), &["fmt", "--check"]));
    assert_eq!(
        rasp(&known, Some(cache.path()), &["fmt"]),
        rasp(&fresh, None, &["fmt"])
    );
    for (rel, _) in FILES {
        assert_eq!(
            std::fs::read(known.join(rel)).unwrap(),
            std::fs::read(fresh.join(rel)).unwrap(),
            "{rel}"
        );
    }
}

#[test]
fn a_dialect_that_the_project_shows_is_not_remembered() {
    let (_dir, root) = project();
    let cache = tempfile::tempdir().unwrap();
    let cache = cache.path();
    let depends = |package: &str| format!("{{\"dependencies\": {{\"{package}\": \"1\"}}}}\n");
    write(&root, "unread.sql", "SELECT a FROM t WHERE (;\n");
    write(&root, "table.sql", "ALTER TABLE t DROP CONSTRAINT p;\n");
    write(&root, "package.json", &depends("pg"));
    let postgres = same(&root, cache, "a driver of postgres");
    assert!(postgres.contains("postgres"), "{postgres}");
    write(&root, "package.json", &depends("mysql2"));
    let mysql = same(&root, cache, "a driver of mysql");
    assert!(mysql.contains("mysql"), "{mysql}");
    write(&root, "rasp.toml", "[sql]\ndialect = \"postgres\"\n");
    let set = same(&root, cache, "a dialect in rasp.toml");
    assert!(!set.contains("no SQL dialect is set"), "{set}");
}
