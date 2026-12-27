use std::path::{Path, PathBuf};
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
        self.rasp(&[&["fmt"], args].concat())
    }

    fn rasp(&self, args: &[&str]) -> Ran {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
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
        let mut reports = serde_json::Deserializer::from_str(&ran.text).into_iter::<Value>();
        let report = reports.next().unwrap().unwrap();
        if code == "skipped" {
            let text = |value: &Value| value.as_str().unwrap().to_owned();
            return report["skipped"]
                .as_array()
                .unwrap()
                .iter()
                .map(|file| (text(&file["path"]), text(&file["reason"])))
                .collect();
        }
        report["diagnostics"]
            .as_array()
            .unwrap()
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

type LeftAlone = (
    &'static [(&'static str, &'static str)],
    &'static str,
    &'static str,
);

const LEFT_ALONE: &[LeftAlone] = &[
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
        "holds template code that a new layout could break",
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
        &[("a.sh", "#define PI 3.14\nfloat  f(float x);\n")],
        "a.sh",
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
            let code = if reason.starts_with("holds template code") {
                2
            } else {
                0
            };
            assert_eq!(ran.code, Some(code), "{name}, {run} run: {}", ran.text);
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
        "crlf.vue",
        "<script>\r\nconst a = 1;\r\nconst b = ;\r\n</script>\r\n",
        "3:11",
    ),
    (
        "second.svelte",
        "<!-- a <style> tag -->\n<svelte:head>\n  <style>\n    b {\n      color: red;\n    }\n  </style>\n</svelte:head>\n\n<style>\n  a {\n    color red;\n  }\n</style>\n",
        "12:",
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

fn assert_broken(ran: &Ran, name: &str, place: &str) {
    let is_svelte = Path::new(name)
        .extension()
        .is_some_and(|extension| extension == "svelte");
    let (is_told, wanted) = if is_svelte {
        let kept = format!("{name} holds code that does not parse, so that code stays as written");
        (ran.code.is_some_and(|code| matches!(code, 0 | 2)), kept)
    } else {
        (ran.code == Some(2), place.to_owned())
    };
    assert!(
        is_told && ran.text.contains(name) && ran.text.contains(&wanted),
        "{name}: {:?}: {}",
        ran.code,
        ran.text
    );
}

#[test]
fn a_broken_block_fails_its_component_at_the_right_place() {
    for (name, text, place) in BROKEN_BLOCKS {
        let project = Project::new(&[(name, text)]);
        for run in ["first", "second"] {
            let ran = project.fmt(&["--check"]);
            assert!(ran.text.contains(name), "{run} run: {}", ran.text);
            assert_broken(&ran, name, place);
        }
        assert_broken(&project.fmt(&[]), name, place);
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
            "a.astro",
            "---\nconst id = <T>(x: T) => x;\nconst el = <HTMLElement>id;\n---\n\n<p>{el}</p>\n",
        ),
        (
            "s.svelte",
            "<style type=\"text/scss\">\n  $a: 1px;\n  a {\n    // note\n    b { width: $a }\n  }\n</style>\n",
        ),
        (
            "p.svelte",
            "<script>\n  let a = 1;\n</script>\n\n<style lang=\"pcss\">\n  a {\n    // note\n    color: red;\n  }\n</style>\n",
        ),
        (
            "p.vue",
            "<style lang=\"postcss\">\na {\n  // note\n  color: red;\n}\n</style>\n",
        ),
        (
            "flow.vue",
            "<script>\n// @flow\ntype A = {| a: 1 |}\n</script>\n",
        ),
        (
            "blocks.vue",
            "<custom lang=\"js\">\nconst = ;\n</custom>\n\n<script>\nconst a = 1;\n</script>\n",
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

#[test]
fn a_named_file_that_nothing_reads_is_never_passed_over_in_silence() {
    let project = Project::new(&[
        ("rasp.toml", "[files]\nexclude = [\"data\"]\n"),
        ("data/a.json", "{\"a\":1}\n"),
        ("data/b.py", "x=1\n"),
        ("notes.txt", "hello\n"),
        ("c.sh", "#!/bin/sh\necho hello\n"),
    ]);
    let excluded = "left out by `files.exclude`";
    for (args, reason) in [
        (&["check", "data/a.json"][..], excluded),
        (&["spell", "data/a.json"], excluded),
        (&["fmt", "--check", "data/a.json"], excluded),
        (
            &["check", "data"],
            "Skipped 1 folder: 1 left out by `files.exclude`",
        ),
        (&["lint", "notes.txt"], "has no linter in rasp"),
        (&["lint", "notes.txt", "c.sh"], "has no linter in rasp"),
    ] {
        let ran = project.rasp(args);
        assert_eq!(ran.code, Some(0), "{args:?}: {}", ran.text);
        assert!(ran.text.contains(reason), "{args:?}: {}", ran.text);
        let is_checked = args.contains(&"c.sh");
        assert_eq!(
            ran.text.contains("no problems"),
            is_checked,
            "{args:?}: {}",
            ran.text
        );
    }
    let ran = project.rasp(&["fmt", "--check", "data/b.py"]);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    assert!(!ran.text.contains("left unformatted"), "{}", ran.text);
}

#[test]
fn a_tag_that_is_only_named_hides_no_broken_block() {
    let script = "<script>\nconst a = ;\n</script>\n";
    let told = [
        (
            "a.vue",
            "<template>\n  <p>{{ 'use a <style> tag' }}</p>\n</template>\n\n",
        ),
        (
            "b.vue",
            "<docs>\nPut it before the <style> block.\n</docs>\n\n",
        ),
        (
            "c.vue",
            "<template>\n  <p title=\"<!--\">a</p>\n</template>\n\n",
        ),
        ("d.astro", "<p>{\"a <!-- b, <style> and <script>\"}</p>\n"),
        ("e.svelte", "<p>{\"a <!-- b, <style> and <script>\"}</p>\n"),
    ];
    for (name, before) in told {
        let line = before.lines().count() + 2;
        let project = Project::new(&[(name, &format!("{before}{script}"))]);
        for args in [&["--check"][..], &[], &["--check"]] {
            let ran = project.fmt(args);
            let wanted = format!("failed {name}  Unexpected token at {line}:11");
            assert_broken(&ran, name, &wanted);
        }
        let style = "<style lang=\"postcss\">\na {\n  // note\n  color: red;\n}\n</style>\n";
        let project = Project::new(&[(name, &format!("{before}{style}"))]);
        let ran = project.fmt(&[]);
        assert_eq!(ran.code, Some(0), "{name}: {}", ran.text);
    }
    let named =
        "<docs>\nUse a <style lang=\"postcss\"> block.\n</docs>\n\n<style>\na {{\n</style>\n";
    let project = Project::new(&[("a.vue", named)]);
    assert_eq!(project.fmt(&["--check"]).code, Some(2));
}

#[test]
fn front_matter_below_a_comment_keeps_its_lines() {
    let text = "<!-- hi -->\n\n---\nconst a = 1;\nconst b = 2; // two\nconst c   = 3;\n---\n\n<p>{a}</p>\n";
    let wanted =
        "<!-- hi -->\n---\nconst a = 1;\nconst b = 2; // two\nconst c = 3;\n---\n\n<p>{a}</p>\n";
    for (before, after) in [
        (text.to_owned(), wanted.to_owned()),
        (format!("\u{feff}{text}"), format!("\u{feff}{wanted}")),
        (text.replace('\n', "\r\n"), wanted.to_owned()),
        (
            "\u{feff}---\nconst a = 1;\n---\n".to_owned(),
            "\u{feff}---\nconst a = 1;\n---\n".to_owned(),
        ),
    ] {
        let project = Project::new(&[("a.astro", &before)]);
        for _ in 0..2 {
            let ran = project.fmt(&[]);
            assert_eq!(ran.code, Some(0), "{}", ran.text);
            let written = std::fs::read_to_string(project.root.join("a.astro")).unwrap();
            assert_eq!(written, after);
        }
    }
    let long = text.replace("hi", "hi\nthere");
    let project = Project::new(&[
        ("a.astro", &long),
        (".prettierrc", "{ \"endOfLine\": \"crlf\" }\n"),
    ]);
    assert_eq!(project.fmt(&["a.astro"]).code, Some(0));
    let written = std::fs::read_to_string(project.root.join("a.astro")).unwrap();
    assert_eq!(
        written.matches('\n').count(),
        written.matches("\r\n").count()
    );
    let broken = text.replace("= 1;", "= ;");
    let project = Project::new(&[("a.astro", &broken)]);
    let ran = project.fmt(&["--check"]);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    assert!(ran.text.contains("at 4:11"), "{}", ran.text);
}

#[test]
fn astro_code_in_markdown_keeps_the_lines_of_its_front_matter() {
    let text = "```astro\n\n---\nconst a   = 1;\n---\n```\n";
    let project = Project::new(&[("a.md", text)]);
    assert_eq!(project.fmt(&[]).code, Some(0));
    let written = std::fs::read_to_string(project.root.join("a.md")).unwrap();
    assert!(written.contains("const a = 1;"), "{written}");
    let text = "```astro\n<!-- a -->\n---\nconst a = 1; // one\nconst b = 2;\n---\n```\n";
    let project = Project::new(&[("a.md", text)]);
    assert_eq!(project.fmt(&[]).code, Some(0));
    let written = std::fs::read_to_string(project.root.join("a.md")).unwrap();
    assert_eq!(written, text);
}

#[test]
fn broken_json_in_a_block_is_named_and_an_expression_is_not() {
    let block = |body: &str| format!("<script type=\"application/ld+json\">{body}</script>\n");
    for name in ["a.astro", "a.vue", "a.svelte"] {
        let project = Project::new(&[(name, &block("\n{ \"a\": }\n"))]);
        assert_broken(&project.fmt(&["--check"]), name, "");
        for body in ["", "\n{{ data | json }}\n", "\n{ \"a\": 1 }\n"] {
            let project = Project::new(&[(name, &block(body))]);
            let ran = project.fmt(&["--check"]);
            assert_ne!(ran.code, Some(2), "{name} {body}: {}", ran.text);
        }
    }
}

#[test]
fn code_that_is_only_shown_is_not_a_block_of_the_file() {
    let template = "const a = html`<style>${css}</style>`;\n\
                    const b = /* HTML */ `<style>:host { ${s} }</style>`;\n\
                    const c = html`<script type=\"module\">import ${a} from ${b};<\\/script>`;\n\
                    const d = html`<script type=\"application/json\">${JSON.stringify(x)}<\\/script>`;\n";
    let shown = "```vue\n<script setup>\n...\n</script>\n```\n";
    for (name, text) in [
        ("a.vue", format!("<script>\n{template}</script>\n")),
        ("a.svelte", format!("<script>\n{template}</script>\n")),
        ("a.astro", format!("<script>\n{template}</script>\n")),
        ("b.astro", format!("---\n{template}---\n\n<p>a</p>\n")),
        (
            "c.svelte",
            "<script>\nconst a = html`<SCRIPT src=\"a\"><\\/SCRIPT>`;\n</script>\n".to_owned(),
        ),
        (
            "b.vue",
            format!("<docs lang=\"md\">\n{shown}</docs>\n\n<script>\nconst a = 1;\n</script>\n"),
        ),
        (
            "c.vue",
            "<docs lang=\"html\">\n<script>\n...\n</script>\n</docs>\n\n<script>\nconst a = 1;\n</script>\n"
                .to_owned(),
        ),
    ] {
        let project = Project::new(&[(name, &text)]);
        let ran = project.fmt(&[]);
        assert_eq!(ran.code, Some(0), "{name}: {}", ran.text);
        let written = std::fs::read_to_string(project.root.join(name)).unwrap();
        let escaped = |text: &str| {
            text.to_ascii_lowercase()
                .matches("<\\/script>")
                .count()
        };
        if name != "b.astro" {
            assert_eq!(escaped(&written), escaped(&text), "{written}");
        }
        let ran = project.fmt(&["--check"]);
        assert_eq!(ran.code, Some(0), "{name}: {}", ran.text);
        let broken = text.replace("const a = ", "const = ");
        let project = Project::new(&[(name, &broken)]);
        assert_broken(&project.fmt(&["--check"]), name, "");
    }
}

#[test]
fn a_comment_in_an_opening_tag_does_not_hide_the_block() {
    for (names, open) in [
        (&["a.astro", "a.svelte"][..], "<script /* it's */ async>"),
        (&["a.astro", "a.svelte"], "<script /* a > b */ async>"),
        (&["a.astro", "a.svelte"], "<script\n// it's\nasync>"),
        (&["a.astro"], "<script define:vars={{\n// it's\na: 1 }}>"),
        (
            &["a.astro"],
            "<script define:vars={{ a: 1, // a > b {\n }}>",
        ),
        (&["a.astro"], "<script define:vars={{ a: /'/ }}>"),
        (&["a.astro"], "<script define:vars={{ a: '</script>' }}>"),
        (&["a.astro"], "<script data-a={/[\"']/.test(x)}>"),
    ] {
        for name in names {
            let project = Project::new(&[(name, &format!("{open}\nconst a = ;\n</script>\n"))]);
            let ran = project.fmt(&["--check"]);
            assert_eq!(ran.code, Some(2), "{name} {open}: {}", ran.text);
        }
    }
}

#[test]
fn a_mark_at_the_start_of_a_svelte_file_stays_there() {
    let text = "\u{feff}<p>a</p>\n\n<script>\n  let a = 1;\n</script>\n";
    let project = Project::new(&[("a.svelte", text)]);
    assert_eq!(project.fmt(&[]).code, Some(0));
    let written = std::fs::read_to_string(project.root.join("a.svelte")).unwrap();
    assert_eq!(written.matches('\u{feff}').count(), 1, "{written:?}");
    assert!(written.starts_with('\u{feff}'), "{written:?}");
}
