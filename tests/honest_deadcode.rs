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
fn every_import_of_an_mdx_page_is_read_or_named() {
    let pages: [(&str, bool); 5] = [
        (
            "import X from \"./used.js\";\nexport const meta = {\n  a: 1,\n\n  b: 2,\n};\n\n<X/>\n",
            true,
        ),
        ("import X from \"./used.js\"\n\n# Title\n", true),
        (
            "import statements, and\nexport controls are prose.\n\nimport X from \"./used.js\"\n",
            true,
        ),
        ("import X from \"./used.js\";\nSome text here\n", false),
        (
            "import X from \"./used.js\";\n\nexport const a = {\n\ntext\n",
            false,
        ),
    ];
    for (text, is_whole) in pages {
        let project = Project::new(&[
            PACKAGE,
            USED,
            ("src/other.js", b"export {};\n"),
            ("src/a.js", b"import \"./p.mdx\";\n"),
            ("src/p.mdx", text.as_bytes()),
        ]);
        let (_, out, err) = project.deadcode(FIX);
        assert!(project.has("src/used.js"), "{text}\n{out}{err}");
        assert!(!out.contains("used.js"), "{text}\n{out}{err}");
        assert_eq!(project.has("src/other.js"), !is_whole, "{text}\n{out}{err}");
        assert_eq!(
            err.contains("skipped src/p.mdx: its code was not read"),
            !is_whole,
            "{text}\n{out}{err}"
        );
        assert_eq!(
            err.contains("removed nothing from js, because src/p.mdx may use it"),
            !is_whole,
            "{text}\n{out}{err}"
        );
    }
}

#[test]
fn a_file_whose_code_was_not_read_is_in_the_json() {
    let project = Project::new(&[
        PACKAGE,
        USED,
        ("src/a.js", b"import \"./flow.js\";\n"),
        (
            "src/flow.js",
            b"// @flow\nimport \"./used.js\";\ntype A = {| a: ?string |};\n",
        ),
    ]);
    let (_, out, err) = project.deadcode(&["--reporter", "json"]);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["skipped"][0]["path"], "src/flow.js", "{out}{err}");
    assert!(err.contains("Skipped 1 file"), "{err}");
}

#[test]
fn one_broken_manifest_does_not_hide_the_other_projects() {
    let app: [(&str, &[u8]); 5] = [
        (
            "app/package.json",
            b"{ \"name\": \"a\", \"main\": \"a.js\" }\n",
        ),
        ("app/a.js", b"export {};\n"),
        ("app/dead.js", b"export {};\n"),
        (
            "tpl/package.json",
            b"{ \"name\": \"{{name}}\", {{deps}} }\n",
        ),
        ("tpl/x.js", b"export {};\n"),
    ];
    let project = Project::new(&app);
    let (code, out, err) = project.deadcode(&["--reporter", "json"]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(out.contains("app/dead.js"), "{out}{err}");
    assert!(err.contains("cannot parse tpl/package.json: "), "{err}");
    for exclude in ["tpl/package.json", "tpl/**"] {
        let config = format!("[files]\nexclude = [\"{exclude}\"]\n");
        write(&project.0.path().join("rasp.toml"), config.as_bytes());
        let (code, out, err) = project.deadcode(&[]);
        assert_eq!(code, Some(1), "{exclude}: {out}{err}");
        assert!(out.contains("app/dead.js"), "{exclude}: {out}{err}");
        assert!(!err.contains("tpl"), "{exclude}: {err}");
    }
}

#[test]
fn settings_that_cannot_be_read_are_named_and_nothing_is_removed() {
    let latin: [(&str, &[u8]); 4] = [
        (
            "tsconfig.json",
            b"{ \"compilerOptions\": { \"paths\": { \"~/*\": [\"src/*\"] } } } // \xe9\n",
        ),
        (
            "pyproject.toml",
            b"[project]\nname = \"a\" # \xe9\nversion = \"1\"\n",
        ),
        (
            "Cargo.toml",
            b"[package]\nname = \"a\" # \xe9\nversion = \"1.0.0\"\n",
        ),
        ("pnpm-workspace.yaml", b"packages: [\"p/*\"] # \xe9\n"),
    ];
    let base: [(&str, &[u8]); 4] = [
        PACKAGE,
        ("src/a.ts", b"export {};\n"),
        ("src/a.js", b"export {};\n"),
        ("m.py", b"def main():\n    return 1\n\n\nmain()\n"),
    ];
    for (name, bytes) in latin {
        let project = Project::new(&base);
        write(&project.0.path().join(name), bytes);
        let (code, out, err) = project.deadcode(&[]);
        assert_eq!(code, Some(2), "{name}: {out}{err}");
        assert!(
            err.contains(&format!("cannot read {name}: it is not UTF-8 text")),
            "{name}: {err}"
        );
    }
}

#[cfg(unix)]
#[test]
fn settings_behind_a_broken_link_are_named_and_nothing_is_removed() {
    for name in ["tsconfig.json", "package.json"] {
        let project = Project::new(&[
            ("src/a.js", b"import \"~/b\";\n"),
            ("src/b.js", b"export {};\n"),
        ]);
        if name != "package.json" {
            write(&project.0.path().join(PACKAGE.0), PACKAGE.1);
        }
        std::os::unix::fs::symlink("nowhere", project.0.path().join(name)).unwrap();
        let (code, out, err) = project.deadcode(&["--fix", "--allow-remove-files", "."]);
        assert!(project.has("src/b.js"), "{name}: {out}{err}");
        assert_eq!(code, Some(2), "{name}: {out}{err}");
        assert!(err.contains(name), "{name}: {err}");
    }
}

#[cfg(unix)]
#[test]
fn a_member_of_a_workspace_behind_a_broken_link_is_named() {
    let project = Project::new(&[
        (
            "package.json",
            b"{ \"name\": \"a\", \"main\": \"a.js\", \"workspaces\": [\"packages/*\"] }\n",
        ),
        ("a.js", b"export {};\n"),
        ("packages/x/index.js", b"export {};\n"),
    ]);
    let manifest = project.0.path().join("packages/x/package.json");
    std::os::unix::fs::symlink("nowhere", manifest).unwrap();
    let (code, out, err) = project.deadcode(FIX);
    assert!(project.has("packages/x/index.js"), "{out}{err}");
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(err.contains("cannot read packages/x/package.json"), "{err}");
}

#[test]
fn an_excluded_file_that_blocks_a_fix_is_named() {
    let project = Project::new(&[
        PACKAGE,
        ("rasp.toml", b"[files]\nexclude = [\"src/x.js\"]\n"),
        ("src/a.js", b"import \"./x.js\";\n"),
        ("src/x.js", b"let = = 1;\n"),
        ("src/dead.js", b"export {};\n"),
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert!(project.has("src/dead.js"), "{out}{err}");
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        err.contains("removed nothing from js, because src/x.js may use it"),
        "{err}"
    );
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
