use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Project {
    root: PathBuf,
    cache: tempfile::TempDir,
    _dir: tempfile::TempDir,
}

struct Ran {
    code: Option<i32>,
    text: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self {
            root,
            cache: tempfile::tempdir().unwrap(),
            _dir: dir,
        }
    }

    fn fmt(&self, args: &[&str]) -> Ran {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(&self.root)
            .env("RASP_CACHE_DIR", self.cache.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        Ran {
            code: output.status.code(),
            text: format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        }
    }

    fn reported(&self, code: &str) -> Vec<(String, String)> {
        let args = ["--check", "--preview", "--output-format", "json"];
        let ran = self.fmt(&args);
        let mut reports = serde_json::Deserializer::from_str(&ran.text).into_iter::<Vec<Value>>();
        let report = reports.next().unwrap().unwrap();
        report
            .iter()
            .filter(|item| item["code"] == code)
            .map(|item| {
                let path = PathBuf::from(item["filename"].as_str().unwrap());
                let path = path.strip_prefix(&self.root).unwrap_or(&path);
                (
                    path.to_string_lossy().replace('\\', "/"),
                    item["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

const LEFT_ALONE: &[(&[(&str, &str)], &str, &str)] = &[
    (
        &[
            (".prettierrc", "{ \"requirePragma\": true }\n"),
            ("a.js", "const  a = 1\n"),
        ],
        "a.js",
        "has no `@format` comment",
    ),
    (
        &[(
            "de.ts",
            "<?xml version=\"1.0\"?>\n<!DOCTYPE TS>\n<TS version=\"2.1\"></TS>\n",
        )],
        "de.ts",
        "holds XML",
    ),
    (
        &[("a.html", "<p>\n<% if (x) { %>\n  <b>\n<% } %>\n</p>\n")],
        "a.html",
        "is a template with code for a server",
    ),
    (
        &[
            ("rustfmt.toml", "ignore = [\"a.rs\"]\n"),
            ("a.rs", "fn  main() {}\n"),
        ],
        "a.rs",
        "is listed under `ignore` in the rustfmt config",
    ),
    (
        &[
            (".swiftformat", "--indent 2\n"),
            ("a.swift", "let  a = 1\n"),
        ],
        "a.swift",
        "is formatted by SwiftFormat",
    ),
    (
        &[(
            "a.fsh",
            "#version 120\nvoid main() {\n  gl_FragColor = vec4(1.0);\n}\n",
        )],
        "a.fsh",
        "is a shader",
    ),
];

#[test]
fn a_file_that_fmt_leaves_as_it_is_is_counted_with_its_reason() {
    for (files, name, reason) in LEFT_ALONE {
        let project = Project::new(files);
        for run in ["first", "second"] {
            let skipped = project.reported("skipped");
            assert!(
                skipped
                    .iter()
                    .any(|(path, message)| path == name && message.contains(reason)),
                "{name}, {run} run: {skipped:?}"
            );
            let ran = project.fmt(&["--check"]);
            assert_eq!(ran.code, Some(0), "{name}, {run} run: {}", ran.text);
            assert!(
                ran.text.contains(name) && ran.text.contains(reason),
                "{name}, {run} run: {}",
                ran.text
            );
        }
        let before = std::fs::read(project.root.join(name)).unwrap();
        assert_eq!(project.fmt(&[]).code, Some(0), "{name}");
        assert_eq!(std::fs::read(project.root.join(name)).unwrap(), before);
    }
}

const BROKEN_BLOCKS: &[(&str, &str, &str)] = &[
    (
        "a.vue",
        "<template>\n  <p>é</p>\n</template>\n\n<script>\nconst  a = 1;\nconst b = ;\n</script>\n",
        "7:11",
    ),
    (
        "b.vue",
        "<template>\n  <p>a</p>\n</template>\n\n<style scoped>\na {\n  color: red;\n</style>\n",
        "",
    ),
    (
        "a.svelte",
        "<script lang=\"ts\">\n  let a = 1;\n  let b = ;\n</script>\n\n<p>{a}</p>\n",
        "3:11",
    ),
    (
        "a.astro",
        "---\nconst a = 1;\nconst b = ;\n---\n\n<p>{a}</p>\n",
        "3:11",
    ),
];

#[test]
fn a_broken_block_fails_its_component_at_the_right_place() {
    for (name, text, place) in BROKEN_BLOCKS {
        let project = Project::new(&[(name, text)]);
        for run in ["first", "second"] {
            let ran = project.fmt(&["--check"]);
            assert_eq!(ran.code, Some(2), "{name}, {run} run: {}", ran.text);
            assert!(
                ran.text.contains(name) && ran.text.contains(place),
                "{name}, {run} run: {}",
                ran.text
            );
        }
        assert_eq!(project.fmt(&[]).code, Some(2), "{name}");
        let after = std::fs::read_to_string(project.root.join(name)).unwrap();
        assert_eq!(after, *text, "{name}");
    }
}

#[test]
fn components_with_languages_rasp_does_not_read_are_no_failure() {
    let files = [
        (
            "a.vue",
            "<template lang=\"pug\">\np a\n</template>\n\n<script lang=\"coffee\">\nx = -> 1\n</script>\n\n<style lang=\"stylus\">\na\n  color red\n</style>\n",
        ),
        (
            "b.svelte",
            "<p>a</p>\n\n<style lang=\"stylus\">\n  a\n    color red\n</style>\n",
        ),
        (
            "c.vue",
            "<i18n>\n{ \"a\": \"b\" }\n</i18n>\n\n<template>\n  <p @click=\"a = 1; b()\">{{ a | upper }}</p>\n</template>\n",
        ),
        (
            "d.astro",
            "<p>a</p>\n<script type=\"text/x-template\">\n  {{ not js }}\n</script>\n",
        ),
    ];
    for (name, text) in files {
        let project = Project::new(&[(name, text)]);
        let ran = project.fmt(&[]);
        assert_eq!(ran.code, Some(0), "{name}: {}", ran.text);
    }
}
