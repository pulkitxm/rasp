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
        assert!(!err.contains("cannot parse"), "{exclude}: {err}");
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

const IMPORTS_USED: (&str, &[u8]) = ("src/a.js", b"import \"./used.js\";\n");

fn utf_16(text: &str) -> Vec<u8> {
    let units = std::iter::once(0xfeff).chain(text.encode_utf16());
    units.flat_map(u16::to_le_bytes).collect()
}

#[test]
fn a_config_that_does_not_parse_blocks_every_removal() {
    let workflow = b"jobs:\n  a:\n    steps:\n      - run: node src/used.js\n        with: [\n";
    let cases: [(&str, &[u8], Option<i32>); 3] = [
        ("jsconfig.json", b"{\n", Some(2)),
        (".github/workflows/a.yml", workflow, Some(0)),
        ("lefthook.yml", b"pre-commit: [\n", Some(0)),
    ];
    for (name, text, expected) in cases {
        let project = Project::new(&[PACKAGE, ("src/a.js", b"\n"), USED, (name, text)]);
        let (code, out, err) = project.deadcode(FIX);
        assert_eq!(code, expected, "{name}: {out}{err}");
        assert!(
            err.contains(&format!("removed nothing from js, because {name}")),
            "{name}: {err}"
        );
        assert!(project.has("src/used.js"), "{name}: {err}");
    }
}

#[test]
fn a_script_in_utf_16_keeps_what_it_imports() {
    let script = utf_16("import \"./used.js\";\n");
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"import \"./b.js\";\n"),
        ("src/b.js", &script),
        USED,
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(project.has("src/used.js"), "{out}{err}");
    let project = Project::new(&[PACKAGE, IMPORTS_USED, USED]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(code, Some(0), "{out}{err}");
}

const MEMBER: &[u8] =
    b"[package]\nname = \"b\"\nversion = \"0.1.0\"\n[dependencies]\nlog = \"0.4\"\n";
const WORKSPACE: (&str, &[u8]) = ("Cargo.toml", b"[workspace]\nmembers = [\"b\"]\n");

#[test]
fn rust_code_in_other_encodings_keeps_its_dependencies() {
    for code in [
        b"// caf\xe9\nuse log::info;\n".to_vec(),
        utf_16("use log::info;\n"),
    ] {
        let project = Project::new(&[WORKSPACE, ("b/Cargo.toml", MEMBER), ("b/src/lib.rs", &code)]);
        let (exit, out, err) = project.deadcode(&["--fix"]);
        assert_eq!(exit, Some(0), "{out}{err}");
        let kept = std::fs::read(project.0.path().join("b/Cargo.toml")).unwrap();
        assert_eq!(kept, MEMBER, "{out}{err}");
    }
}

#[test]
fn a_cargo_member_that_does_not_parse_is_named() {
    let project = Project::new(&[
        WORKSPACE,
        ("b/Cargo.toml", b"x = [\n"),
        ("b/src/lib.rs", b"\n"),
    ]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(err.contains("cannot parse b/Cargo.toml"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_rust_module_behind_a_broken_link_blocks_every_removal() {
    let project = Project::new(&[
        WORKSPACE,
        ("b/Cargo.toml", MEMBER),
        ("b/src/lib.rs", b"mod x;\n"),
    ]);
    std::os::unix::fs::symlink("nowhere", project.0.path().join("b/src/x.rs")).unwrap();
    let (code, out, err) = project.deadcode(&["--fix"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        err.contains("removed nothing from rust, because b/src/x.rs"),
        "{err}"
    );
    let kept = std::fs::read(project.0.path().join("b/Cargo.toml")).unwrap();
    assert_eq!(kept, MEMBER, "{out}{err}");
}

#[test]
fn python_settings_and_notebooks_that_were_not_read_are_named() {
    let missing = b"[project]\nname = \"x\"\nversion = \"1\"\n[tool.vulture]\npaths = [\"gone\"]\n";
    let (code, out, err) = Project::new(&[("pyproject.toml", missing)]).deadcode(&[]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(
        err.contains("pyproject.toml: `paths` in [tool.vulture] names gone, which does not exist"),
        "{err}"
    );

    let list = utf_16("requests\n");
    let project = Project::new(&[("requirements.txt", &list), ("a.py", b"print(1)\n")]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(out.contains("DEP002 'requests'"), "{out}{err}");

    let half = b"{ \"cells\": [{ \"cell_type\": \"code\", \"source\": [\"x = = 1\"] }] }";
    for text in [&b"{"[..], half] {
        let project = Project::new(&[
            ("requirements.txt", b"requests\n"),
            ("a.py", b"print(1)\n"),
            ("n.ipynb", text),
        ]);
        let (_, out, err) = project.deadcode(&[]);
        assert!(
            err.contains("skipped n.ipynb: ") && err.contains("code was"),
            "{out}{err}"
        );
    }
}

#[test]
fn an_excluded_manifest_that_does_not_parse_blocks_every_removal() {
    let workspace = b"packages:\n  - packages/*\n";
    let member = b"{ \"name\": \"b\", \"main\": \"m.js\" }\n";
    for (excluded, root, inner) in [
        ("package.json", &b"{ {{\n"[..], &member[..]),
        (
            "packages/b/package.json",
            b"{ \"name\": \"r\" }\n",
            b"{ {{\n",
        ),
        ("packages/b/**", b"{ \"name\": \"r\" }\n", b"{ {{\n"),
    ] {
        let config = format!("[files]\nexclude = [\"{excluded}\"]\n");
        let project = Project::new(&[
            ("rasp.toml", config.as_bytes()),
            ("pnpm-workspace.yaml", workspace),
            ("package.json", root),
            ("a.js", b"import \"./packages/b/lib.js\";\n"),
            ("packages/b/package.json", inner),
            ("packages/b/m.js", b"import \"./own.js\";\n"),
            ("packages/b/own.js", b"export {};\n"),
            ("packages/b/lib.js", b"export {};\n"),
        ]);
        let (_, out, err) = project.deadcode(FIX);
        assert!(
            err.contains("package.json: what its package uses is not known"),
            "{excluded}: {out}{err}"
        );
        for file in [
            "a.js",
            "packages/b/m.js",
            "packages/b/own.js",
            "packages/b/lib.js",
        ] {
            assert!(project.has(file), "{excluded}: {file}: {out}{err}");
        }
    }
}

const VITE: (&str, &[u8]) = (
    "package.json",
    b"{ \"name\": \"a\", \"main\": \"src/a.js\", \"devDependencies\": { \"vite\": \"1\" } }\n",
);
const USES: [(&str, &[u8]); 4] = [
    (
        ".github/workflows/a.yml",
        b"# caf\xe9\njobs:\n  a:\n    steps:\n      - run: node src/used.js\n",
    ),
    (
        "lefthook.yml",
        b"# caf\xe9\npre-commit:\n  commands:\n    a:\n      run: node src/used.js\n",
    ),
    (".husky/pre-commit", b"# caf\xe9\nnode src/used.js\n"),
    (
        "index.html",
        b"<!doctype html>\n<p>caf\xe9</p>\n<script type=\"module\" src=\"/src/used.js\"></script>\n",
    ),
];

#[test]
fn a_config_in_another_encoding_keeps_what_it_uses() {
    for used in USES {
        let project = Project::new(&[VITE, ("src/a.js", b"\n"), USED, used]);
        let (code, out, err) = project.deadcode(FIX);
        assert!(
            project.has("src/used.js"),
            "{}: {code:?} {out}{err}",
            used.0
        );
        assert!(!err.contains("removed nothing"), "{}: {err}", used.0);
    }
}

#[cfg(unix)]
#[test]
fn a_config_behind_a_broken_link_blocks_every_removal() {
    for (name, _) in USES {
        let project = Project::new(&[VITE, ("src/a.js", b"\n"), USED]);
        let link = project.0.path().join(name);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("nowhere", link).unwrap();
        let (_, out, err) = project.deadcode(FIX);
        assert!(project.has("src/used.js"), "{name}: {out}{err}");
        assert!(
            err.contains(&format!("removed nothing from js, because {name}")),
            "{name}: {out}{err}"
        );
    }
}

#[test]
fn a_wrong_python_setting_does_not_hide_the_other_findings() {
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"\n"),
        USED,
        ("pyproject.toml", b"[tool.vulture]\npaths = [\"gone\"]\n"),
    ]);
    let (code, out, err) = project.deadcode(&["--reporter", "json"]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(out.contains("src/used.js"), "{out}{err}");
    assert!(out.contains("names gone"), "{out}{err}");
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
fn notebooks_with_magics_are_read() {
    let cells = [
        "%%bash\\nls -l | wc",
        "%%time\\nimport requests",
        "requests?",
        "files = !ls",
        "if files:\\n    !ls",
        "%matplotlib inline",
    ]
    .map(|code| format!("{{\"cell_type\":\"code\",\"source\":[\"{code}\"]}}"))
    .join(",");
    let notebook = format!("{{\"cells\":[{cells}]}}\n");
    let project = Project::new(&[
        ("requirements.txt", b"requests\n"),
        ("a.py", b"print(1)\n"),
        ("n.ipynb", notebook.as_bytes()),
    ]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!err.contains("skipped"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_requirements_file_behind_a_broken_link_is_named() {
    let project = Project::new(&[("a.py", b"import requests\n\nprint(requests)\n")]);
    std::os::unix::fs::symlink("nowhere", project.0.path().join("requirements.txt")).unwrap();
    let (code, out, err) = project.deadcode(&["--lang", "python"]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(err.contains("requirements.txt"), "{out}{err}");
}

#[test]
fn a_script_in_an_unknown_language_blocks_every_removal() {
    let page = "<template><p>a</p></template>\n<script lang=\"coffee\">\nimport X from \"./used.js\"\n</script>\n";
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"import \"./p.vue\";\n"),
        ("src/p.vue", page.as_bytes()),
        USED,
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        err.contains("rasp cannot read the language of the script at 2:"),
        "{err}"
    );
    assert!(project.has("src/used.js"), "{out}{err}");
    let data = "<script type=\"application/ld+json\">{ \"a\": 1 }</script>\n<p>a</p>\n";
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"import \"./p.svelte\";\n"),
        ("src/p.svelte", data.as_bytes()),
    ]);
    let (code, out, err) = project.deadcode(&[]);
    assert_eq!(
        (code, err.contains("skipped")),
        (Some(0), false),
        "{out}{err}"
    );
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
fn removing_an_export_leaves_the_others_and_every_string() {
    let source = "export const a = () => 1, b = 2;\nexport const c = 1, d = 2;\nconst e = 1, f = 2;\nconst text = `export {};\nexport {a,}`;\nexport { e, f };\nexport { text, };\n";
    let project = Project::new(&[
        PACKAGE,
        ("src/a.js", b"import { a, e } from \"./b.js\";\n\na(e);\n"),
        ("src/b.js", source.as_bytes()),
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert_eq!(code, Some(0), "{out}{err}");
    let left = std::fs::read_to_string(project.0.path().join("src/b.js")).unwrap();
    assert_eq!(
        left,
        "export const a = () => 1, b = 2;\nconst c = 1, d = 2;\nconst e = 1, f = 2;\nconst text = `export {};\nexport {a,}`;\nexport { e  };\n"
    );
}

#[test]
fn a_base_config_that_is_not_there_blocks_every_removal() {
    for base in ["@acme/tsconfig/base.json", "./gone.json"] {
        let config = format!("{{ \"extends\": \"{base}\" }}\n");
        let project = Project::new(&[
            PACKAGE,
            ("src/a.js", b"import \"~/used.js\";\n"),
            ("tsconfig.json", config.as_bytes()),
            USED,
        ]);
        let (_, out, err) = project.deadcode(FIX);
        assert!(
            err.contains(&format!("tsconfig.json extends {base}, which is not there")),
            "{out}{err}"
        );
        assert!(project.has("src/used.js"), "{out}{err}");
    }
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
fn files_the_user_excludes_are_never_changed() {
    let manifest = b"{\n  \"name\": \"v\",\n  \"dependencies\": { \"left-pad\": \"1\" }\n}\n";
    let project = Project::new(&[
        (
            "package.json",
            b"{ \"name\": \"a\", \"main\": \"src/a.js\", \"workspaces\": [\"vendor/v\"] }\n",
        ),
        ("rasp.toml", b"[files]\nexclude = [\"vendor/**\"]\n"),
        ("src/a.js", b"import \"../vendor/x.js\";\n"),
        ("vendor/x.js", b"export const x = 1;\n"),
        ("vendor/v/package.json", manifest),
        ("vendor/v/dead.js", b"export {};\n"),
    ]);
    let (_, out, err) = project.deadcode(FIX);
    assert!(project.has("vendor/v/dead.js"), "{out}{err}");
    let read = |name: &str| std::fs::read(project.0.path().join(name)).unwrap();
    assert_eq!(read("vendor/v/package.json"), manifest);
    assert_eq!(read("vendor/x.js"), b"export const x = 1;\n");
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

#[test]
fn a_file_that_something_names_is_not_removed() {
    let scripts = |script: &str| {
        format!(
            "{{ \"name\": \"a\", \"main\": \"src/a.js\", \"scripts\": {{ \"x\": \"{script}\" }} }}\n"
        )
    };
    let plain = "{ \"name\": \"a\", \"main\": \"src/a.js\" }\n".to_owned();
    for (manifest, name, text) in [
        (scripts("npx tsx src/used.js"), "x", ""),
        (scripts("node $OPTS src/used.js"), "x", ""),
        (scripts("sh -c 'node src/used'"), "x", ""),
        (scripts("cd src && node used.js"), "x", ""),
        (scripts("node bin/fix.js mocha src/**/*.js"), "x", ""),
        (scripts("nyc mocha src"), "x", ""),
        (plain.clone(), "Makefile", "x:\n\tnode src/used.js\n"),
        (
            plain.clone(),
            "Dockerfile",
            "CMD [\"node\", \"/app/src/used.js\"]\n",
        ),
        (
            plain.clone(),
            ".gitlab-ci.yml",
            "x:\n  script:\n    - node ./src/used.js\n",
        ),
        (
            plain.clone(),
            "src/a.js",
            "new Worker(path.join(__dirname, \"used.js\"));\n",
        ),
        (
            plain.clone(),
            "karma.conf.cjs",
            "module.exports = { files: [{ pattern: \"src/**/*.js\" }] };\n",
        ),
        (plain.clone(), "ci.yml", "x: npx mocha 'src/**/*.js'\n"),
        (
            "{ \"name\": \"a\", \"main\": \"src/a.js\", \"files\": [\"src\"] }\n".to_owned(),
            "x",
            "",
        ),
        (plain.clone(), "x.config.js", "import \"./src/used.js\";\n"),
        (plain.clone(), "gulpfile.js", "import \"./src/used.js\";\n"),
        (
            plain,
            "src/a.js",
            "for (const file of fs.readdirSync(\"src\")) require(join(\"src\", file));\n",
        ),
    ] {
        let project = Project::new(&[
            ("package.json", manifest.as_bytes()),
            ("src/a.js", b"\n"),
            USED,
            (name, text.as_bytes()),
        ]);
        let (code, out, err) = project.deadcode(FIX);
        assert_eq!(code, Some(0), "{manifest}{text}: {out}{err}");
        assert!(project.has("src/used.js"), "{manifest}{text}: {out}{err}");
    }
}

#[test]
fn a_file_that_only_linters_and_prose_name_is_removed() {
    let project = Project::new(&[
        (
            "package.json",
            b"{ \"name\": \"a\", \"main\": \"src/a.js\", \"private\": true, \"files\": [\"src/dead.js\"], \"scripts\": { \"x\": \"eslint src/**/*.js\" } }\n",
        ),
        ("tsconfig.json", b"{ \"include\": [\"src/**/*\"] }\n"),
        ("README.md", b"See src/dead.js.\n"),
        (".prettierignore", b"src/dead.js\n"),
        ("lib/dead.js", b"export {};\n"),
        ("src/a.js", b"import \"../lib/dead.js\";\n"),
        ("src/dead.js", b"import \"./also.js\";\n"),
        ("src/also.js", b"export {};\n"),
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!project.has("src/dead.js"), "{out}{err}");
    assert!(!project.has("src/also.js"), "{out}{err}");
    assert!(project.has("lib/dead.js"), "{out}{err}");
}

#[test]
fn what_a_kept_file_uses_stays_too() {
    let files: [(&str, &[u8]); 5] = [
        (
            "package.json",
            b"{ \"name\": \"a\", \"main\": \"src/a.js\", \"scripts\": { \"x\": \"npx tsx tools/run.js\" }, \"devDependencies\": { \"left-pad\": \"1\" } }\n",
        ),
        ("src/a.js", b"import { a } from \"./b.js\";\n\na();\n"),
        ("src/b.js", b"export const a = () => 1;\nexport const b = 2;\nexport const c = 3;\n"),
        ("tools/run.js", b"import pad from \"left-pad\";\nimport { b } from \"../src/b.js\";\nimport \"./part.js\";\n\npad(b);\n"),
        ("tools/part.js", b"export {};\n"),
    ];
    for args in [FIX, &["--fix"]] {
        let project = Project::new(&files);
        let (code, out, err) = project.deadcode(args);
        assert_eq!(code, Some(0), "{out}{err}");
        assert!(
            project.has("tools/run.js") && project.has("tools/part.js"),
            "{out}{err}"
        );
        let read = |name: &str| std::fs::read_to_string(project.0.path().join(name)).unwrap();
        assert_eq!(
            read("src/b.js"),
            "export const a = () => 1;\nexport const b = 2;\nconst c = 3;\n",
            "{out}{err}"
        );
        assert!(read("package.json").contains("left-pad"), "{out}{err}");
    }
}

#[test]
fn a_crate_that_may_be_in_use_is_not_removed() {
    let package = "[package]\nname = \"b\"\nversion = \"0.1.0\"\n";
    let workspace = "[workspace]\nmembers = [\"b\"]\n";
    for (tail, code) in [
        ("log = \"1\"\n", "#[serde(with = \"log\")]\nstruct A;\n"),
        ("l-og = \"1\"\n", "use log::a;\n"),
        ("log = { version = \"1\", default-features = false }\n", ""),
        ("log = { version = \"1\", features = [\"std\"] }\n", ""),
        ("log = \"1\"\n[features]\na = [\"log/std\"]\n", ""),
        (
            "log = { version = \"1\", optional = true }\n[features]\na = [\"dep:log\"]\n",
            "",
        ),
        ("xml-rs = \"1\"\n", "use xml::a;\n"),
        ("libz-sys = \"1\"\n", ""),
        ("home = \"=0.5.9\"\n", ""),
        ("home = { version = \">=0.5, <0.6\" }\n", ""),
        ("once_cell = \"1\"\n", "m::lazy!();\n"),
        (
            "new_debug_unreachable = \"1\"\n",
            "use debug_unreachable::a;\n",
        ),
        (
            "log = \"1\"\n",
            "#![doc = include_str!(\"../../README.md\")]\n",
        ),
        ("log = \"1\"\n", "tonic::include_proto!(\"pb\");\n"),
        ("log = \"1\"\n", "#[path = \"../../m.rs\"]\nmod m;\n"),
        (
            "log = \"1\"\n",
            "include!(concat!(env!(\"OUT_DIR\"), \"/a.rs\"));\n",
        ),
    ] {
        let manifest = format!("{package}[dependencies]\n{tail}");
        let project = Project::new(&[
            ("Cargo.toml", workspace.as_bytes()),
            ("b/Cargo.toml", manifest.as_bytes()),
            ("b/src/lib.rs", code.as_bytes()),
            ("README.md", b"```\nuse log::info;\n```\n"),
            (
                "m/src/lib.rs",
                b"macro_rules! lazy { () => { ::once_cell::sync::Lazy::new() } }\n",
            ),
        ]);
        let (_, out, err) = project.deadcode(&["--fix"]);
        let now = std::fs::read_to_string(project.0.path().join("b/Cargo.toml")).unwrap();
        assert_eq!(now, manifest, "{code}: {out}{err}");
        assert!(err.contains("kept 1 Rust dependency"), "{code}: {out}{err}");
    }
    let manifest = format!("{package}[dependencies]\nlog = \"1\"\n");
    let project = Project::new(&[
        ("Cargo.toml", workspace.as_bytes()),
        ("b/Cargo.toml", manifest.as_bytes()),
        ("b/src/lib.rs", b"include!(\"a.rs\");\n"),
        ("b/src/a.rs", b"\n"),
    ]);
    let (_, out, err) = project.deadcode(&["--fix"]);
    let now = std::fs::read_to_string(project.0.path().join("b/Cargo.toml")).unwrap();
    assert_eq!(now, format!("{package}[dependencies]\n"), "{out}{err}");
}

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

const NAMED: &[(&str, &str, &str)] = &[
    ("netlify/functions/a.js", "x.txt", "\n"),
    ("api/a.ts", "x.txt", "\n"),
    ("functions/_middleware.js", "x.txt", "\n"),
    ("supabase/functions/a/index.ts", "x.txt", "\n"),
    (
        "fns/a.js",
        "netlify.toml",
        "[build]\npublish = \"x\"\n\n[functions]\n  directory = \"fns\"\n",
    ),
    (
        "fns/a.js",
        "firebase.json",
        "{ \"functions\": [{ \"codebase\": \"a\", \"source\": \"fns\" }] }\n",
    ),
    (
        "worker.js",
        "Dockerfile",
        "CMD [\"node\", \"/app/worker.js\"]\n",
    ),
    (
        "src/worker.js",
        "Dockerfile",
        "CMD [\"node\", \"/app/worker.js\"]\n",
    ),
    ("src/used.js", "src/b/a.js", "import \"@/used.js\";\n"),
    ("src/used.js", "src/b/a.js", "import \"#used\";\n"),
    (
        "used.js",
        "src/a.js",
        "run(path.join(ROOT, \"used.js\"));\n",
    ),
    ("s/my tool.js", "Makefile", "x:\n\tnode \"s/my tool.js\"\n"),
    ("s/[id].js", "Makefile", "x:\n\tnode \"s/[id].js\"\n"),
    ("s/Up.js", "Makefile", "x:\n\tnode s/up.js\n"),
    (
        "t/run.js",
        "rasp.toml",
        "[hooks.pre-commit]\ncommands = [{ run = \"node t/run.js\" }]\n",
    ),
    (
        "t/run.js",
        ".eslintrc.json",
        "{ \"extends\": \"./t/run.js\" }\n",
    ),
    (
        "t/run.js",
        ".prettierrc",
        "{ \"plugins\": [\"./t/run.js\"] }\n",
    ),
    (
        "t/run.js",
        "eslint.config.js",
        "load(join(dir, \"t\", \"run.js\"));\n",
    ),
    (
        "t/run.js",
        "tools/package.json",
        "{ \"scripts\": { \"x\": \"node ../t/run.js\" }, }\n",
    ),
    (
        "src/rules/a.js",
        "src/a.js",
        "const load = (n) => require(`./rules/${n}`);\nload(1);\n",
    ),
    ("t/run.js", "x.sh", "eslint --rulesdir t src\n"),
    ("src/w/index.js", "Procfile", "x: node src/w\n"),
    ("app/javascript/channels/index.js", "x.txt", "\n"),
    ("app/assets/javascripts/orders.js", "x.txt", "\n"),
    (
        "src/helpers.js",
        "src/a.test.js",
        "import { x } from \"helpers\";\n",
    ),
    (
        "src/thing/index.js",
        "src/a.test.js",
        "require(\"thing\");\n",
    ),
    (
        "lib/js/users.js",
        "lib/js/b.erb",
        "<%= javascript_include_tag 'users' %>\n",
    ),
    (
        "lib/js/users.js",
        "lib/js/main.css",
        "/*\n *= require users\n */\n",
    ),
    (
        "web/app.ts",
        "web/index.html",
        "<script src=\"app.js\"></script>\n",
    ),
    (
        "src/background.ts",
        "manifest.json",
        "{ \"service_worker\": \"background.js\" }\n",
    ),
    (
        "src/stores/a.js",
        "vite.config.js",
        "export default { plugins: [auto({ dirs: [\"src/stores\"] })] };\n",
    ),
    ("src/App.test.js", "x.txt", "\n"),
    ("src/setupTests.js", "x.txt", "\n"),
    ("e2e/a.js", "x.txt", "\n"),
    ("webpack.mix.js", "x.txt", "\n"),
    ("config-overrides.js", "x.txt", "\n"),
    ("truffle-config.js", "x.txt", "\n"),
    ("config/webpack/production.js", "x.txt", "\n"),
    ("app/javascript/packs/application.js", "x.txt", "\n"),
    ("api/a.js", "vercel.json", "{}\n"),
    ("fns/a.js", "netlify.toml", "functions = \"fns\"\n"),
    ("hook/index.js", "hook/function.json", "{}\n"),
    (
        "assets/controllers/a.js",
        "src/a.js",
        "start(require.context(\"@x/lazy!../assets/controllers\", true));\n",
    ),
    (
        "src/build.js",
        "src/a.js",
        "load(require(\"./\" + name));\n",
    ),
    (
        "src/x/msg-de.js",
        "src/a.js",
        "import(`./x/msg-${lang}.js`);\n",
    ),
    (
        "src/commands/ping.js",
        "src/a.js",
        "glob(`${__dirname}/commands/*.js`);\n",
    ),
    (
        "src/commands/ping.js",
        "src/a.js",
        "glob.sync(`${process.cwd()}/src/commands/**/*.js`);\n",
    ),
    (
        "lambda/hello.js",
        "src/a.js",
        "make({ code: at(\"lambda\"), handler: \"hello.run\" });\n",
    ),
    (
        "src/worker.ts",
        "Dockerfile",
        "CMD [\"node\", \"dist/worker\"]\n",
    ),
    ("src/worker.ts", "Procfile", "x: node dist/worker\n"),
    (
        "src/b/MyButton.vue",
        "src/App.vue",
        "<template><my-button /></template>\n",
    ),
    (
        "src/entity/u.ts",
        "src/a.js",
        "source({ entities: [\"src/entity/*.ts\"] });\n",
    ),
    (
        "db/migrations/a.js",
        "knexfile.js",
        "module.exports = { directory: \"./db/migrations\" };\n",
    ),
    (
        "db/x/a.js",
        ".sequelizerc",
        "module.exports = { a: path.resolve(\"db\", \"x\") };\n",
    ),
    ("migrations/a.js", "x.txt", "\n"),
    (
        "src/plugins/a.js",
        "src/a.js",
        "app.register(load, { dir: path.join(__dirname, \"plugins\") });\n",
    ),
    (
        "src/c/a.js",
        "src/a.js",
        "require(\"require-all\")(__dirname + \"/c\");\n",
    ),
    ("commands/a.js", "src/a.js", "loadAll(\"commands\");\n"),
    (
        "src/pages/a.js",
        "webpack.config.js",
        "module.exports = (n) => path.join(__dirname, \"src\", \"pages\", n + \".js\");\n",
    ),
    ("tests/a.js", "Makefile", "x:\n\tuvu tests\n"),
    ("tests/a.js", "Makefile", "x:\n\ttestcafe chrome tests/\n"),
    ("test/a.js", "Makefile", "x:\n\tnpx qunit\n"),
    (
        "handler.js",
        "serverless.yml",
        "functions:\n  a:\n    handler: handler.hello\n",
    ),
    ("lambda/main.js", "main.tf", "handler = \"main.run\"\n"),
    (
        "jobs/a.js",
        "x.sh",
        "find jobs -name \"*.js\" -exec node {} +\n",
    ),
    ("extra/go.js", "x.sh", "cd extra\nnode go\n"),
    (
        "src/w3.js",
        "src/a.js",
        "fork(path.join(__dirname, \"w3\"));\n",
    ),
    (
        "src/jobs/w4.js",
        "src/a.js",
        "fork(path.join(__dirname, \"jobs\", \"w4\"));\n",
    ),
    (
        "js/site.js",
        "a.php",
        "<?= $this->Html->script('site') ?>\n",
    ),
    (".vuepress/a.js", "x.txt", "\n"),
    ("newrelic.js", "x.txt", "\n"),
    ("src/_data/a.js", "x.txt", "\n"),
    (
        "src/r/a.js",
        "src/a.js",
        "glob.sync(\"./src/r/*.js\").forEach(load);\n",
    ),
    (
        "src/r/a.js",
        "src/a.js",
        "glob.sync(path.join(__dirname, \"r/**/*.js\")).map(load);\n",
    ),
    (
        "src/r/a.js",
        "src/a.js",
        "app.register(autoload, { dir: join(here, \"r\") });\n",
    ),
    (
        "jobs/a.js",
        "Dockerfile",
        "RUN for f in jobs/*.js; do node $f; done\n",
    ),
    ("src/worker.ts", "Procfile", "x: node dist/worker.js\n"),
    (
        "t/gen.js",
        "CMakeLists.txt",
        "add_custom_command(COMMAND node gen.js)\n",
    ),
    (
        "src/p/a.js",
        "src/a.js",
        "import(path.join(dir, \"p\", name + \".js\"));\n",
    ),
    (
        "src/i18n/de.js",
        "x.py",
        "url = \"src/i18n/%s.js\" % name\n",
    ),
    (
        "src/h.js",
        "serverless.yml",
        "functions:\n  a:\n    handler: src/h.handler\n",
    ),
];

#[test]
fn every_way_to_name_a_file_keeps_it() {
    for &(file, name, text) in NAMED {
        let main = if name == "src/b/a.js" {
            "import \"./b/a.js\";\n"
        } else {
            "\n"
        };
        let mut files = vec![PLAIN, (file, "export {};\n"), (name, text)];
        if name != "src/a.js" {
            files.push(("src/a.js", main));
        }
        let (project, said) = fixed(&files, FIX);
        assert!(project.has(file), "{file} in {name}: {said}");
    }
    for script in [
        "npx tsx t/run.js --tool eslint",
        "node $OPTS t/run.js prettier",
        "eslint --format ./t/run.js",
        "prettier --plugin=./t/run.js",
    ] {
        for key in ["scripts", "lint-staged"] {
            let manifest = format!(
                "{{ \"name\": \"a\", \"main\": \"src/a.js\", \"{key}\": {{ \"x\": \"{script}\" }} }}\n"
            );
            let files = [
                ("package.json", manifest.as_str()),
                ("src/a.js", "\n"),
                ("t/run.js", "export {};\n"),
            ];
            let (project, said) = fixed(&files, FIX);
            assert!(project.has("t/run.js"), "{manifest}: {said}");
        }
    }
}

#[test]
fn the_whole_repository_is_searched_for_names() {
    let project = Project::new(&[
        ("web/package.json", PLAIN.1.as_bytes()),
        ("web/src/a.js", b"\n"),
        ("web/s/one.js", b"export {};\n"),
        ("web/s/two.js", b"export {};\n"),
        ("web/s/dead.js", b"export {};\n"),
        ("Makefile", b"x:\n\tcd web && node s/two.js\n"),
        (
            ".github/workflows/ci.yml",
            b"on: push\njobs:\n  x:\n    runs-on: u\n    steps:\n      - run: node $DIR/web/s/one.js\n",
        ),
    ]);
    std::fs::create_dir_all(project.0.path().join(".git")).unwrap();
    let (_, out, err) = project.deadcode(FIX);
    assert!(project.has("web/s/one.js"), "{out}{err}");
    assert!(project.has("web/s/two.js"), "{out}{err}");
    assert!(!project.has("web/s/dead.js"), "{out}{err}");
}

#[test]
fn an_unused_file_that_stays_keeps_what_it_uses() {
    let manifest =
        "{ \"name\": \"a\", \"main\": \"src/a.js\", \"dependencies\": { \"left-pad\": \"1\" } }\n";
    let user = "import pad from \"left-pad\";\nimport { b } from \"./src/b.js\";\n\npad(b);\n";
    let exports = "export const a = 1;\nexport const b = 2;\n";
    for (name, args) in [
        ("tool.js", &["--fix", "--exports"][..]),
        ("tool.js", &["--fix", "--dependencies"]),
        ("tool.js", &["--fix"]),
        ("acme.config.js", FIX),
        ("gulpfile.js", FIX),
        ("skip.js", FIX),
        (
            "tool.js",
            &["--fix", "--allow-remove-files", "--fix-type", "exports"],
        ),
    ] {
        let files = [
            ("package.json", manifest),
            ("rasp.toml", "[files]\nexclude = [\"skip.js\"]\n"),
            ("src/a.js", "import { a } from \"./b.js\";\n\na;\n"),
            ("src/b.js", exports),
            (
                "node_modules/left-pad/package.json",
                "{ \"name\": \"left-pad\" }\n",
            ),
            (name, user),
        ];
        let (project, said) = fixed(&files, args);
        let read = |name: &str| std::fs::read_to_string(project.0.path().join(name)).unwrap();
        assert!(project.has(name), "{name} {args:?}: {said}");
        assert_eq!(read("src/b.js"), exports, "{name} {args:?}: {said}");
        assert_eq!(read("package.json"), manifest, "{name} {args:?}: {said}");
    }
}

#[test]
fn an_export_that_a_barrel_passes_on_stays() {
    let source = "export const y = 1;\nexport const a = 2;\n";
    for barrel in [
        "export { a, y } from \"./c.js\";\n",
        "export * from \"./c.js\";\n",
    ] {
        let (project, said) = fixed(
            &[
                (
                    "package.json",
                    "{ \"name\": \"a\", \"main\": \"src/a.js\", \"scripts\": { \"x\": \"npx tsx t/run.js\" } }\n",
                ),
                ("src/a.js", "import { a } from \"./b.js\";\n\na;\n"),
                ("src/b.js", barrel),
                ("src/c.js", source),
                ("t/run.js", "import { y } from \"../src/b.js\";\n\ny;\n"),
            ],
            &["--fix"],
        );
        let now = std::fs::read_to_string(project.0.path().join("src/c.js")).unwrap();
        assert_eq!(now, source, "{barrel}{said}");
    }
}

#[test]
fn a_long_line_of_words_does_not_slow_the_search() {
    let mut files = vec![
        (PLAIN.0.to_owned(), PLAIN.1.to_owned()),
        ("src/a.js".to_owned(), "\n".to_owned()),
        (
            "data.json".to_owned(),
            format!("[\"jest\"{}]\n", ", \"some/word\"".repeat(100_000)),
        ),
    ];
    files.extend((0..2000).map(|at| (format!("s/f{at}.js"), "export {};\n".to_owned())));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    let started = std::time::Instant::now();
    let (project, said) = fixed(&files, FIX);
    assert!(!project.has("s/f1.js"), "{said}");
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

#[test]
fn a_dependency_that_something_names_stays() {
    for (name, extra, file, text) in [
        (
            "eslint",
            "\"scripts\": { \"eslint\": \"eslint src\" }",
            "x",
            "",
        ),
        (
            "typedoc",
            "\"x\": 1",
            "Makefile",
            "x:\n\t./node_modules/.bin/typedoc\n",
        ),
        (
            "pino-pretty",
            "\"x\": 1",
            "src/a.js",
            "log({ target: \"pino-pretty\" });\n",
        ),
        ("prettier", "\"x\": 1", ".prettierrc", "{}\n"),
        (
            "karma-jasmine",
            "\"x\": 1",
            "karma.conf.cjs",
            "module.exports = {};\n",
        ),
        (
            "@org/log",
            "\"tool\": { \"plugins\": { \"@org/log\": {} } }",
            "x",
            "",
        ),
        (
            "@commitlint/cli",
            "\"scripts\": { \"x\": \"npx commitlint\" }",
            "x",
            "",
        ),
    ] {
        let manifest = format!(
            "{{ \"name\": \"a\", \"main\": \"src/a.js\", \"devDependencies\": {{ \"{name}\": \"1\" }}, {extra} }}\n"
        );
        let installed = format!("node_modules/{name}/package.json");
        let mut files = vec![
            ("package.json", manifest.as_str()),
            (installed.as_str(), "{}\n"),
            (file, text),
        ];
        if file != "src/a.js" {
            files.push(("src/a.js", "\n"));
        }
        for args in [&["--fix"][..], FIX] {
            let (project, said) = fixed(&files, args);
            let now = std::fs::read_to_string(project.0.path().join("package.json")).unwrap();
            assert_eq!(now, manifest, "{said}");
        }
    }
}

#[test]
fn removing_an_export_never_breaks_typescript() {
    for text in [
        "export function b(x: string): string;\nexport function b(x: number): number;\nexport function b(x: any): any {\n  return x;\n}\n",
        "export interface b {\n  x: 1;\n}\nexport const b = 1;\n",
    ] {
        let source = format!("export const a = 1;\n{text}");
        let (project, said) = fixed(
            &[
                (
                    "package.json",
                    "{ \"name\": \"a\", \"main\": \"src/a.ts\" }\n",
                ),
                ("src/a.ts", "import { a } from \"./b\";\n\na;\n"),
                ("src/b.ts", &source),
            ],
            &["--fix"],
        );
        let now = std::fs::read_to_string(project.0.path().join("src/b.ts")).unwrap();
        assert_eq!(now, source, "{said}");
    }
    let (project, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import \"./b.js\";\n"),
            ("src/b.js", "export const b = 1;\n"),
        ],
        &["--fix"],
    );
    let now = std::fs::read_to_string(project.0.path().join("src/b.js")).unwrap();
    assert_eq!(now, "const b = 1;\nexport {};\n", "{said}");
}

#[test]
fn an_export_that_a_page_or_a_makefile_names_stays() {
    for (name, text) in [
        (
            "app/index.html",
            "<script type=\"module\">import { b } from \"../src/b.js\";</script>\n",
        ),
        (
            "Makefile",
            "x:\n\tnode -e \"import {b} from './src/b.js'\"\n",
        ),
        ("template.yaml", "Handler: src/b.b\n"),
    ] {
        let source = "export const a = 1;\nexport const b = 2;\n";
        let (project, said) = fixed(
            &[
                PLAIN,
                ("src/a.js", "import { a } from \"./b.js\";\n\na;\n"),
                ("src/b.js", source),
                (name, text),
            ],
            &["--fix"],
        );
        let now = std::fs::read_to_string(project.0.path().join("src/b.js")).unwrap();
        assert_eq!(now, source, "{name}: {said}");
    }
}

#[test]
fn a_test_runner_keeps_only_tests_and_a_missing_base_fails_the_fix() {
    let manifest = "{ \"name\": \"a\", \"main\": \"src/a.js\", \"scripts\": { \"x\": \"jest src --coverage\", \"y\": \"tslint 'src/**/*.js'\" } }\n";
    let files = [
        ("package.json", manifest),
        ("src/a.js", "\n"),
        ("src/dead.js", "export {};\n"),
    ];
    let (project, said) = fixed(&files, FIX);
    assert!(!project.has("src/dead.js"), "{said}");
    let project = Project::new(&[
        ("package.json", manifest.as_bytes()),
        (
            "tsconfig.json",
            b"{ \"extends\": \"@tsconfig/node18/tsconfig.json\" }\n",
        ),
        ("src/a.js", b"\n"),
    ]);
    let (code, out, err) = project.deadcode(FIX);
    assert_eq!(code, Some(2), "{out}{err}");
}

#[test]
fn the_same_path_in_another_package_stays() {
    let project = Project::new(&[
        ("package.json", PLAIN.1.as_bytes()),
        ("src/a.js", b"\n"),
        ("s/build.js", b"export {};\n"),
        ("app/package.json", PLAIN.1.as_bytes()),
        ("app/src/a.js", b"\n"),
        ("app/s/build.js", b"export {};\n"),
        ("Makefile", b"x:\n\tcd app && node s/build.js\n"),
    ]);
    std::fs::create_dir_all(project.0.path().join(".git")).unwrap();
    let (_, out, err) = project.deadcode(FIX);
    assert!(project.has("app/s/build.js"), "{out}{err}");
}

#[test]
fn a_component_never_gets_an_export_in_its_markup() {
    for (name, text, expected) in [
        (
            "src/B.astro",
            "---\nexport const unused = 1;\n---\n<p>hi</p>\n",
            "---\nconst unused = 1;\n---\n<p>hi</p>\n",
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
fn many_exports_in_one_file_stay_fast() {
    let plain: String = (0..40_000)
        .flat_map(|at| {
            [
                "export const a".to_owned(),
                at.to_string(),
                " = 1;\n".to_owned(),
            ]
        })
        .collect();
    let names: Vec<String> = (0..20_000).map(|at| format!("b{at}")).collect();
    let all = names.join(", ");
    let listed = format!("let {all};\nexport {{ {all} }};\n");
    let started = std::time::Instant::now();
    let (project, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import \"./b.js\";\nimport \"./c.js\";\n"),
            ("src/b.js", &plain),
            ("src/c.js", &listed),
        ],
        &["--fix"],
    );
    let now = std::fs::read_to_string(project.0.path().join("src/c.js")).unwrap();
    assert_eq!(now, format!("let {all};\nexport {{}};\n"), "{}", said.len());
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn whatever_a_loader_finds_in_its_own_folder_stays() {
    let models = "fs.readdirSync(__dirname).forEach((f) => require(path.join(__dirname, f)));\n";
    let (project, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import \"./models/index.js\";\n"),
            ("src/models/index.js", models),
            ("src/models/user.js", "\n"),
            ("src/dead.js", "\n"),
        ],
        FIX,
    );
    assert!(project.has("src/models/user.js"), "{said}");
    assert!(!project.has("src/dead.js"), "{said}");
}

#[test]
fn a_framework_that_loads_by_convention_keeps_its_files() {
    let manifest = "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\", \"dependencies\": { \"egg\": \"1\" } }\n";
    let (project, said) = fixed(
        &[
            ("package.json", manifest),
            ("src/a.js", "\n"),
            ("app/controller/home.js", "\n"),
        ],
        FIX,
    );
    assert!(project.has("app/controller/home.js"), "{said}");
}

#[test]
fn a_peer_of_a_dependency_that_stays_is_kept() {
    let manifest = "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\", \"devDependencies\": { \"karma-jasmine\": \"1\", \"jasmine-core\": \"1\", \"left-pad\": \"1\" } }\n";
    let (project, said) = fixed(
        &[
            ("package.json", manifest),
            ("src/a.js", "\n"),
            ("x.yml", "plugins: [karma-jasmine]\n"),
            (
                "node_modules/karma-jasmine/package.json",
                "{ \"name\": \"karma-jasmine\", \"peerDependencies\": { \"jasmine-core\": \"1\" } }\n",
            ),
            (
                "node_modules/jasmine-core/package.json",
                "{ \"name\": \"jasmine-core\" }\n",
            ),
            (
                "node_modules/left-pad/package.json",
                "{ \"name\": \"left-pad\" }\n",
            ),
        ],
        FIX,
    );
    let now = std::fs::read_to_string(project.0.path().join("package.json")).unwrap();
    assert!(
        now.contains("jasmine-core") && now.contains("karma-jasmine"),
        "{now}{said}"
    );
    assert!(!now.contains("left-pad"), "{now}{said}");
}

#[test]
fn a_dead_folder_next_to_ordinary_code_is_still_removed() {
    let (project, said) = fixed(
        &[
            PLAIN,
            (
                "src/a.js",
                "import \"./b/used.js\";\nconst kind = \"old\";\n",
            ),
            ("src/b/used.js", "\n"),
            ("src/old/a.js", "\n"),
            ("build.js", "const src = path.join(__dirname, \"src\");\n"),
        ],
        FIX,
    );
    assert!(!project.has("src/old/a.js"), "{said}");
}

#[test]
fn a_script_that_is_called_test_names_no_folder() {
    let manifest = "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\", \"scripts\": { \"x\": \"npm run test\" } }\n";
    let (project, said) = fixed(
        &[
            ("package.json", manifest),
            (".prettierrc", "overrides:\n  - files: [\"*.js\"]\n"),
            ("src/a.js", "\n"),
            ("dead/x.js", "\n"),
        ],
        FIX,
    );
    assert!(!project.has("dead/x.js"), "{said}");
}

#[test]
fn an_export_that_unread_code_imports_stays() {
    let config = "{ \"entry\": [\"src/a.js\"], \"project\": [\"src/**\"] }\n";
    let code = "export const make = 1;\nexport const remove = 2;\nexport const dead = 3;\n";
    let main = "import { make } from \"./h\";\n\nmake;\n";
    for (name, text, keeps_all) in [
        (
            "tools/x.js",
            "import { remove } from \"../src/h\";\n\nremove;\n",
            false,
        ),
        (
            "tools/x.mdx",
            "import { remove } from \"../src/h\";\n\n{remove}\n",
            false,
        ),
        ("tools/x.js", "export * from \"../src/h\";\n", true),
        (
            "tools/x.js",
            "const h = require(\"../src/h\");\n\nh[name]();\n",
            true,
        ),
        (
            "tools/x.js",
            "import(\"../src/h\").then((h) => h[name]());\n",
            true,
        ),
    ] {
        let (project, said) = fixed(
            &[
                PLAIN,
                ("knip.json", config),
                ("src/a.js", main),
                ("src/h.js", code),
                (name, text),
            ],
            &["--fix"],
        );
        let now = std::fs::read_to_string(project.0.path().join("src/h.js")).unwrap();
        assert!(now.contains("export const remove"), "{text}: {now}{said}");
        assert_eq!(
            now.contains("export const dead"),
            keeps_all,
            "{text}: {now}{said}"
        );
    }
}

#[test]
fn an_export_that_another_package_imports_stays() {
    let project = Project::new(&[
        (".git/HEAD", b""),
        (
            "shared/package.json",
            b"{ \"name\": \"@x/shared\", \"private\": true, \"main\": \"a.js\" }\n",
        ),
        (
            "shared/a.js",
            b"import { make } from \"./h.js\";\n\nmake;\n",
        ),
        (
            "shared/h.js",
            b"export const make = 1;\nexport const remove = 2;\nexport const dead = 3;\n",
        ),
        (
            "web/b.js",
            b"import { remove } from \"@x/shared/h.js\";\n\nremove;\n",
        ),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--fix"])
        .current_dir(project.0.path().join("shared"))
        .output()
        .unwrap();
    let now = std::fs::read_to_string(project.0.path().join("shared/h.js")).unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(now.contains("export const remove"), "{now}{said}");
    assert!(now.contains("\nconst dead"), "{now}{said}");
}

#[test]
fn an_optional_peer_of_a_used_package_stays() {
    let manifest = "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\", \"dependencies\": { \"sequelize\": \"1\", \"pg\": \"1\", \"left-pad\": \"1\" } }\n";
    let (project, said) = fixed(
        &[
            ("package.json", manifest),
            ("src/a.js", "import \"sequelize\";\n"),
            (
                "node_modules/sequelize/package.json",
                "{ \"name\": \"sequelize\", \"peerDependenciesMeta\": { \"pg\": { \"optional\": true } } }\n",
            ),
            ("node_modules/pg/package.json", "{ \"name\": \"pg\" }\n"),
            (
                "node_modules/left-pad/package.json",
                "{ \"name\": \"left-pad\" }\n",
            ),
        ],
        FIX,
    );
    let now = std::fs::read_to_string(project.0.path().join("package.json")).unwrap();
    assert!(
        now.contains("\"pg\"") && !now.contains("left-pad"),
        "{now}{said}"
    );
}

#[test]
fn a_crate_that_a_derive_needs_stays() {
    let manifest = "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nserde = \"1\"\nserde_derive = \"1\"\nlog = \"1\"\n";
    let project = Project::new(&[
        ("Cargo.toml", manifest.as_bytes()),
        ("src/lib.rs", b"use serde_derive::Deserialize;\n"),
    ]);
    let (_, out, err) = project.deadcode(&["--fix"]);
    let now = std::fs::read_to_string(project.0.path().join("Cargo.toml")).unwrap();
    assert!(
        now.contains("serde = ") && !now.contains("log = "),
        "{now}{out}{err}"
    );
}

#[test]
fn a_glob_that_only_covers_or_checks_code_keeps_nothing() {
    for (name, text) in [
        (
            "vite.config.ts",
            "export default { test: { coverage: { include: [\"src/**/*.js\"] } } };\n",
        ),
        (
            "lint-staged.config.js",
            "export default { \"src/**/*.{js,ts}\": \"x\" };\n",
        ),
        ("sonar-project.properties", "sonar.exclusions=src/**/*.js\n"),
    ] {
        let (project, said) = fixed(
            &[
                PLAIN,
                ("src/a.js", "\n"),
                ("src/dead.js", "\n"),
                (name, text),
            ],
            FIX,
        );
        assert!(!project.has("src/dead.js"), "{name}: {said}");
    }
}

#[test]
fn an_unused_export_that_stays_is_told() {
    let (_, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import \"./h.js\";\n"),
            ("src/h.js", "export default function foo() {}\n"),
        ],
        &["--fix"],
    );
    assert!(
        said.contains("kept 1 unused export, because the declaration"),
        "{said}"
    );
}

#[test]
fn an_export_that_a_star_passes_on_stays() {
    let (project, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import { make } from \"./all.js\";\n\nmake;\n"),
            ("src/all.js", "export * from \"./h.js\";\n"),
            (
                "src/h.js",
                "export const make = 1;\nexport const other = 2;\n",
            ),
        ],
        &["--fix"],
    );
    let now = std::fs::read_to_string(project.0.path().join("src/h.js")).unwrap();
    assert!(now.contains("export const other"), "{now}{said}");
    assert!(
        said.contains("kept 1 unused export, because the declaration"),
        "{said}"
    );
}

#[test]
fn exports_of_a_file_with_its_types_beside_it_stay() {
    let (project, said) = fixed(
        &[
            PLAIN,
            (
                "src/a.js",
                "import \"./b.mjs\";\nimport { make } from \"./h.js\";\n\nmake;\n",
            ),
            ("src/b.mjs", "import { make } from \"./h\";\n\nmake;\n"),
            (
                "src/h.js",
                "export const make = 1;\nexport const other = 2;\n",
            ),
            (
                "src/h.d.ts",
                "export const make: number;\nexport const other: number;\n",
            ),
        ],
        &["--fix"],
    );
    for name in ["src/h.js", "src/h.d.ts"] {
        let now = std::fs::read_to_string(project.0.path().join(name)).unwrap();
        assert!(now.contains("export const other"), "{now}{said}");
    }
}

#[test]
fn exports_of_every_package_that_others_import_stay() {
    let project = Project::new(&[
        (".git/HEAD", b""),
        (
            "js/package.json",
            b"{ \"name\": \"r\", \"private\": true, \"workspaces\": [\"p/*\"] }\n",
        ),
        (
            "js/p/a/package.json",
            b"{ \"name\": \"@x/aaa\", \"private\": true, \"main\": \"i.js\" }\n",
        ),
        (
            "js/p/a/i.js",
            b"import { make } from \"./h.js\";\n\nmake;\n",
        ),
        (
            "js/p/a/h.js",
            b"export const make = 1;\nexport const extra = 2;\n",
        ),
        (
            "js/p/b/package.json",
            b"{ \"name\": \"@x/bbb\", \"private\": true, \"main\": \"i.js\" }\n",
        ),
        (
            "js/p/b/i.js",
            b"import { make } from \"./h.js\";\n\nmake;\n",
        ),
        (
            "js/p/b/h.js",
            b"export const make = 1;\nexport const other = 2;\n",
        ),
        ("out/a.js", b"import { extra } from \"@x/aaa\";\n\nextra;\n"),
        ("out/b.js", b"import { other } from \"@x/bbb\";\n\nother;\n"),
    ]);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["deadcode", "--fix"])
        .current_dir(project.0.path().join("js"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    for (name, export) in [("js/p/a/h.js", "extra"), ("js/p/b/h.js", "other")] {
        let now = std::fs::read_to_string(project.0.path().join(name)).unwrap();
        assert!(
            now.contains(&format!("export const {export}")),
            "{now}{said}"
        );
    }
}

#[test]
fn a_config_that_only_names_the_folder_of_code_keeps_nothing() {
    for (name, text) in [
        (
            ".github/dependabot.yml",
            "updates:\n  - directory: \"/src\"\n",
        ),
        (
            ".github/workflows/a.yml",
            "on: push\njobs:\n  a:\n    working-directory: src\n",
        ),
        (
            "tsconfig.json",
            "{ \"compilerOptions\": { \"rootDir\": \"src\" } }\n",
        ),
        ("vercel.json", "{ \"outputDirectory\": \"src\" }\n"),
        (
            ".github/workflows/b.yml",
            "on:\n  push:\n    paths: ['src/**/*.js']\n",
        ),
        (
            "codegen.ts",
            "export default { documents: [\"src/**/*.js\"] };\n",
        ),
        ("Makefile", "x:\n\tnodemon --watch 'src/**/*.js' lib/b.js\n"),
        (
            ".github/workflows/c.yml",
            "on:\n  push:\n    paths: ['src/**', 'package.json']\n",
        ),
        (
            ".github/workflows/d.yml",
            "key: v1-${{ hashFiles('src/**/*.js') }}\n",
        ),
        (
            "codecov.yml",
            "# run on src/** changes\nignore: ['src/**/*.js', test]\n",
        ),
    ] {
        let (project, said) = fixed(
            &[
                PLAIN,
                ("src/a.js", "\n"),
                ("src/dead.js", "\n"),
                (name, text),
            ],
            FIX,
        );
        assert!(!project.has("src/dead.js"), "{name}: {said}");
    }
}

#[test]
fn only_what_was_asked_for_is_told() {
    let (_, said) = fixed(
        &[
            PLAIN,
            ("src/a.js", "import \"./h.js\";\n"),
            ("src/h.js", "export default function foo() {}\n"),
        ],
        &["--fix", "--include", "dependencies"],
    );
    assert!(!said.contains("unused export"), "{said}");
}

#[test]
fn packages_that_tools_need_without_an_import_stay() {
    let manifest = "{ \"name\": \"a\", \"private\": true, \"main\": \"src/a.js\", \"devDependencies\": { \"core-js\": \"1\", \"@types/chrome\": \"1\", \"@types/left-pad\": \"1\", \"left-pad\": \"1\" } }\n";
    let names = ["core-js", "@types/chrome", "@types/left-pad", "left-pad"];
    let installed = names.map(|name| {
        (
            format!("node_modules/{name}/package.json"),
            format!("{{ \"name\": \"{name}\" }}\n"),
        )
    });
    let mut files = vec![("package.json", manifest), ("src/a.js", "\n")];
    files.extend(
        installed
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str())),
    );
    let (project, said) = fixed(&files, FIX);
    let now = std::fs::read_to_string(project.0.path().join("package.json")).unwrap();
    assert!(
        now.contains("core-js") && now.contains("@types/chrome"),
        "{now}{said}"
    );
    assert!(!now.contains("left-pad"), "{now}{said}");
}

#[test]
fn a_file_that_an_ignored_but_tracked_script_runs_stays() {
    let (project, said) = {
        let project = Project::new(&[
            ("package.json", PLAIN.1.as_bytes()),
            ("src/a.js", b"\n"),
            ("src/tool.js", b"\n"),
            ("src/dead.js", b"\n"),
            (".gitignore", b"own/\n"),
            ("own/run.sh", b"node ../src/tool.js\n"),
        ]);
        for args in [&["init", "-q"][..], &["add", "-f", "own/run.sh"]] {
            let done = Command::new("git")
                .args(args)
                .current_dir(project.0.path())
                .status();
            assert!(done.unwrap().success(), "git");
        }
        let (_, out, err) = project.deadcode(FIX);
        (project, format!("{out}{err}"))
    };
    assert!(project.has("src/tool.js"), "{said}");
    assert!(!project.has("src/dead.js"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_file_that_a_link_leads_to_stays() {
    let project = Project::new(&[
        (".git/HEAD", b""),
        ("package.json", PLAIN.1.as_bytes()),
        ("src/a.js", b"\n"),
        ("src/main-app.js", b"\n"),
        ("src/dead.js", b"\n"),
        ("public/index.html", b"<script src=\"./app.js\"></script>\n"),
    ]);
    std::os::unix::fs::symlink("../src/main-app.js", project.0.path().join("public/app.js"))
        .unwrap();
    let (_, out, err) = project.deadcode(FIX);
    assert!(project.has("src/main-app.js"), "{out}{err}");
    assert!(!project.has("src/dead.js"), "{out}{err}");
}
