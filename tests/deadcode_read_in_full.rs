use std::path::Path;
use std::process::Command;

struct Project(tempfile::TempDir);

impl Project {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in files {
            write(&dir.path().join(name), bytes);
        }
        Self(dir)
    }

    fn deadcode(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("deadcode")
            .args(args)
            .current_dir(self.0.path())
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace('\\', "/");
        (
            output.status.code(),
            text(&output.stdout),
            text(&output.stderr),
        )
    }

    fn has(&self, name: &str) -> bool {
        self.0.path().join(name).exists()
    }
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

const PACKAGE: (&str, &[u8]) = (
    "package.json",
    b"{ \"name\": \"a\", \"main\": \"src/a.js\" }\n",
);
const FIX: &[&str] = &["--fix", "--allow-remove-files"];
const USED: (&str, &[u8]) = ("src/used.js", b"export {};\n");

fn fixed(files: &[(&str, &str)], args: &[&str]) -> (Project, String) {
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes()))
        .collect();
    let project = Project::new(&files);
    let (_, out, err) = project.deadcode(args);
    (project, format!("{out}{err}"))
}

const PLAIN: (&str, &str) = (
    "package.json",
    "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\" }\n",
);

const WORKSPACE: (&str, &[u8]) = ("Cargo.toml", b"[workspace]\nmembers = [\"b\"]\n");

const MEMBER: &[u8] =
    b"[package]\nname = \"b\"\nversion = \"0.1.0\"\n[dependencies]\nlog = \"0.4\"\n";

#[test]
fn a_script_that_only_looks_commented_out_is_read() {
    let components: [(&str, &str); 8] = [
        (
            "p.astro",
            "---\nconst open = \"<!--\";\n---\n<div></div>\n<script>\nimport \"./used.js\";\n</script>\n",
        ),
        (
            "p.vue",
            "<template><p title=\"<!--\">x</p></template>\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n",
        ),
        (
            "p.vue",
            "<template><p>x</p></template>\n<!-- never closed\n<script>\nimport \"./used.js\";\n</script>\n",
        ),
        (
            "p.svelte",
            "<button onclick={() => note(\"<!--\")}>x</button>\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n",
        ),
        (
            "p.svelte",
            "<script module>\nconst open = \"<!--\";\n</script>\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n",
        ),
        (
            "p.vue",
            "<style>\np::after { content: \"<!--\"; }\n</style>\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n",
        ),
        (
            "p.vue",
            "<!-- one --><template><p>x</p></template><!-- two -->\n<script>\nimport \"./used.js\";\n</script>\n",
        ),
        (
            "p.svelte",
            "{\"<!--\"}\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n",
        ),
    ];
    for (name, text) in components {
        let main = format!("import \"./{name}\";\n");
        let page = format!("src/{name}");
        let project = Project::new(&[
            PACKAGE,
            USED,
            ("src/a.js", main.as_bytes()),
            (&page, text.as_bytes()),
        ]);
        let (code, out, err) = project.deadcode(FIX);
        assert!(project.has("src/used.js"), "{text}\n{out}{err}");
        assert!(!out.contains("used.js"), "{text}\n{out}{err}");
        assert_eq!(code, Some(0), "{text}\n{out}{err}");
    }
}

#[test]
fn a_comment_that_starts_in_a_string_hides_no_script() {
    for (name, text) in [
        ("p.svelte", "<p>{\" <!-- \"}</p>"),
        ("p.vue", "<template><p>{{ x + \"a <!--\" }}</p></template>"),
        ("p.astro", "<p>{a ? \"see <!-- here\" : \"\"}</p>"),
        ("p.vue", "<template><p>don't</p></template><!-- a -->"),
    ] {
        let page = format!("{text}\n<script>\nimport \"./used.js\";\n</script>\n<!-- end -->\n");
        let main = format!("import \"./{name}\";\n");
        let project = Project::new(&[
            PACKAGE,
            ("src/a.js", main.as_bytes()),
            (&format!("src/{name}"), page.as_bytes()),
            USED,
        ]);
        let (_, out, err) = project.deadcode(FIX);
        assert!(project.has("src/used.js"), "{text}: {out}{err}");
    }
}

#[test]
fn a_tsconfig_with_only_a_comment_is_empty() {
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"export {};\n"),
        ("tsconfig.json", b"// nothing yet\n"),
    ]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(code, Some(0), "{out}{err}");
}

#[test]
fn a_template_of_a_tsconfig_is_no_config() {
    for name in [
        "tsconfig.template.json",
        "tsconfig-template.json",
        "tsconfig.sample.json",
    ] {
        let project = Project::new(&[
            PACKAGE,
            ("src/a.js", b"\n"),
            (name, b"{ \"extends\": \"{{base}}\", {{options}} }\n"),
        ]);
        let (code, out, err) = project.deadcode(&[]);
        assert_eq!(code, Some(0), "{name}: {out}{err}");
    }
}

#[test]
fn a_tsconfig_for_the_examples_is_a_config() {
    for name in ["tsconfig.examples.json", "tsconfig.resample.json"] {
        let project = Project::new(&[
            (
                "package.json",
                b"{ \"main\": \"src/a.js\", \"devDependencies\": { \"@tsconfig/node20\": \"1\" } }\n",
            ),
            ("src/a.js", b"export {};\n"),
            (
                name,
                b"{ \"extends\": \"@tsconfig/node20/tsconfig.json\" }\n",
            ),
        ]);
        let (code, out, err) = project.deadcode(&[]);
        assert_eq!(code, Some(0), "{name}: {out}{err}");
    }
}

#[test]
fn every_kind_of_mdx_export_is_read() {
    for export in [
        "export default wrap({\n  a: 1,\n\n  b: () => import(\"./used.js\"),\n});",
        "export function* parts() {\n  yield 1;\n\n  yield import(\"./used.js\");\n}",
        "export const { a } = {\n  a: 1,\n\n  b: import(\"./used.js\"),\n};",
        "export default new Page({\n  a: 1,\n\n  b: import(\"./used.js\"),\n});",
    ] {
        let page = format!("# Title\n\n{export}\n\nText.\n");
        let project = Project::new(&[
            PACKAGE,
            ("src/a.js", b"import \"./p.mdx\";\n"),
            ("src/p.mdx", page.as_bytes()),
            USED,
        ]);
        let (_, out, err) = project.deadcode(FIX);
        assert!(project.has("src/used.js"), "{export}: {out}{err}");
        assert!(!err.contains("skipped"), "{export}: {err}");
    }
}

#[test]
fn what_the_markup_of_a_component_imports_is_in_use() {
    for (name, text) in [
        (
            "p.vue",
            "<script setup lang=\"ts\" generic=\"T extends Record<string, unknown>\">\nimport \"./used.js\";\n</script>\n",
        ),
        ("p.vue", "<script src=\"./used.js\"></script>\n"),
        (
            "p.vue",
            "<template><a @click=\"() => import('./used.js')\">a</a></template>\n",
        ),
        (
            "p.svelte",
            "{#await import(\"./used.js\")}<p>a</p>{/await}\n",
        ),
        (
            "p.svelte",
            "<button onclick={async () => await import(\"./used\")}>a</button>\n",
        ),
        (
            "p.astro",
            "---\nconst a = 1;\n---\n<script src=\"./used.js\"></script>\n",
        ),
        (
            "p.astro",
            "<p>{(await import(\"./used.js\")).default}</p>\n",
        ),
        ("p.mdx", "# Title\n\n{import(\"./used.js\")}\n"),
    ] {
        let main = format!("import \"./{name}\";\n");
        let project = Project::new(&[
            PACKAGE,
            ("src/a.js", main.as_bytes()),
            (&format!("src/{name}"), text.as_bytes()),
            USED,
        ]);
        let (code, out, err) = project.deadcode(FIX);
        assert_eq!(code, Some(0), "{text}: {out}{err}");
        assert!(project.has("src/used.js"), "{text}: {out}{err}");
        assert!(!err.contains("skipped"), "{text}: {err}");
    }
}

#[test]
fn a_component_never_gets_an_export_in_its_markup() {
    for (name, text, expected) in [
        (
            "src/B.astro",
            "---\nexport const unused = 1;\n---\n<p>hi</p>\n",
            "---\nexport const unused = 1;\n---\n<p>hi</p>\n",
        ),
        (
            "src/B.vue",
            "<script>\nexport const unused = 1;\n</script>\n<template><p>hi</p></template>\n",
            "<script>\nconst unused = 1;\n</script>\n<template><p>hi</p></template>\n",
        ),
    ] {
        let main = format!(
            "import B from \"./{}\";\n\nB;\n",
            name.trim_start_matches("src/")
        );
        let (project, said) = fixed(&[PLAIN, ("src/a.js", &main), (name, text)], &["--fix"]);
        let now = std::fs::read_to_string(project.0.path().join(name)).unwrap();
        assert_eq!(now, expected, "{said}");
    }
}

#[test]
fn every_way_to_import_a_crate_counts() {
    for code in [
        "#[macro_use]\nextern crate log;\n",
        "use log;\n",
        "use log as l;\n",
        "pub use ::log;\n",
        "use {std::fmt, log as l};\n",
        "use {\n    std::{fmt, io},\n    log::{self, info},\n};\n",
        "pub(crate) use ::{std::fmt, log};\n",
    ] {
        let project = Project::new(&[
            WORKSPACE,
            ("b/Cargo.toml", MEMBER),
            ("b/src/lib.rs", code.as_bytes()),
        ]);
        let (exit, out, err) = project.deadcode(&[]);
        assert_eq!(exit, Some(0), "{code}: {out}{err}");
    }
    for code in [
        "use crate::log;\n",
        "use crate::{log, a::Level};\n",
        "use a::{b, log};\n",
    ] {
        let project = Project::new(&[
            WORKSPACE,
            ("b/Cargo.toml", MEMBER),
            ("b/src/lib.rs", code.as_bytes()),
        ]);
        let (exit, out, err) = project.deadcode(&[]);
        assert_eq!(exit, Some(1), "{code}: {out}{err}");
    }
}
