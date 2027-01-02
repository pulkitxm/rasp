use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

fn rasp(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("RASP_NO_DAEMON", "1")
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("rasp.toml"), "[i18n]\nsource = \"en\"\n").unwrap();
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    dir
}

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn parsed(dir: &Path, name: &str) -> Value {
    serde_json::from_str(&read(dir, name)).unwrap()
}

fn done(dir: &Path, args: &[&str]) -> String {
    let (code, said) = rasp(dir, args);
    assert_eq!(code, Some(0), "{args:?}\n{said}");
    said
}

fn split_and_merge(catalog: &Value, more: &[&str]) -> tempfile::TempDir {
    let text = format!("{}\n", serde_json::to_string_pretty(catalog).unwrap());
    let dir = project(&[("messages/en.json", &text)]);
    let split = [&["i18n", "split", "messages/en.json", "--remove"], more].concat();
    drop(done(dir.path(), &split));
    assert!(!dir.path().join("messages/en.json").exists());
    let keeps = more.contains(&"--keep-prefix") || more.contains(&"route");
    let merge = if keeps {
        &["i18n", "merge", "messages/en", "--keep-prefix"][..]
    } else {
        &["i18n", "merge", "messages/en"]
    };
    drop(done(dir.path(), merge));
    assert_eq!(read(dir.path(), "messages/en.json"), text, "{more:?}");
    dir
}

#[test]
fn a_catalog_comes_back_from_its_parts_as_it_was() {
    let catalogs = [
        json!({
            "Loading...": "Loading...",
            "Save": "Save",
            "Save. Then go on.": "Save. Then go on.",
            "home": { "title": "Home", "v1.2": "What is new in 1.2", "e.g.": { "a": "x" } },
            "...": "More",
        }),
        json!({ "home.title": "Home", "cart.empty": "Empty", "home.hero.cta": "Go", "ok": "OK" }),
        json!({ "v1.2": { "title": "News" }, "v1": { "title": "Old" }, "": { "a": "b" }, "x": { "": "y" } }),
        json!({ "Yes/No": { "a": "1" }, "Yes": { "No": { "b": "2" } }, "a/b": "c" }),
        json!({ "_root": { "a": "1" }, "a": "2", ".rasp-split": { "a": "3" }, "b": { "_root": { "c": "4" } } }),
        json!({ "empty": {}, "list": ["a", { "b": "c" }], "n": { "one": 1, "none": null } }),
        json!({}),
    ];
    for catalog in &catalogs {
        for depth in ["1", "2", "3"] {
            drop(split_and_merge(catalog, &["--depth", depth]));
            drop(split_and_merge(
                catalog,
                &["--depth", depth, "--keep-prefix"],
            ));
        }
        drop(split_and_merge(catalog, &["--by", "route"]));
    }
}

#[test]
fn a_sentence_is_no_namespace() {
    let catalog =
        json!({ "Loading...": "a", "Go. Now": "b", "home.title": "c", "e.g.": { "x": "d" } });
    let dir = project(&[("messages/en.json", &catalog.to_string())]);
    let said = done(dir.path(), &["i18n", "split", "messages/en.json"]);
    assert!(said.contains("messages/en/_root.json  3 keys"), "{said}");
    assert_eq!(
        parsed(dir.path(), "messages/en/_root.json"),
        json!({ "Loading...": "a", "Go. Now": "b", "e.g.": { "x": "d" } })
    );
    assert_eq!(
        parsed(dir.path(), "messages/en/home.json"),
        json!({ "title": "c" })
    );
}

#[test]
fn a_key_added_to_a_part_is_merged_in_the_form_of_the_catalog() {
    for (catalog, expected) in [
        (
            json!({ "home": { "title": "a" } }),
            json!({ "home": { "title": "a", "more": "b" } }),
        ),
        (
            json!({ "home.title": "a" }),
            json!({ "home.title": "a", "home.more": "b" }),
        ),
    ] {
        let dir = project(&[("messages/en.json", &catalog.to_string())]);
        let dir = dir.path();
        drop(done(dir, &["i18n", "split", "messages/en.json"]));
        write(
            dir,
            "messages/en/home.json",
            "{\"title\":\"a\",\"more\":\"b\"}",
        );
        drop(done(dir, &["i18n", "merge", "messages/en"]));
        assert_eq!(parsed(dir, "messages/en.json"), expected);
    }
}

#[test]
fn a_part_that_git_ignores_is_merged_too() {
    let dir = project(&[
        ("messages/en/build.json", "{\"a\":\"1\"}"),
        ("messages/en/home.json", "{\"a\":\"2\"}"),
        (".ignore", "build.json\n"),
    ]);
    drop(done(dir.path(), &["i18n", "merge", "messages/en"]));
    assert_eq!(
        parsed(dir.path(), "messages/en.json"),
        json!({ "build": { "a": "1" }, "home": { "a": "2" } })
    );
}

#[test]
fn a_split_that_would_lose_a_text_writes_nothing() {
    let twice = "{\"a\":{\"b\":\"1\"},\"a.b\":\"2\"}";
    let good = "{\"a\":{\"b\":\"1\"}}";
    for (files, why) in [
        (vec![("messages/en.json", twice)], "`a.b` is there twice"),
        (
            vec![("messages/en.json", good), ("messages/fr.json", twice)],
            "`a.b` is there twice",
        ),
        (
            vec![
                ("messages/en.json", good),
                ("messages/en/a.json", "{\"c\":\"mine\"}"),
            ],
            "holds something else",
        ),
    ] {
        let dir = project(&files);
        let split = [
            "i18n",
            "split",
            "messages/en.json",
            "--all-locales",
            "--remove",
        ];
        let (code, said) = rasp(dir.path(), &split);
        assert_eq!(code, Some(2), "{said}");
        assert!(said.contains(why), "{said}");
        for (name, text) in &files {
            assert_eq!(read(dir.path(), name), *text, "{said}");
        }
        assert!(
            !dir.path().join("messages/en/.rasp-split.json").exists(),
            "{said}"
        );
    }
}
