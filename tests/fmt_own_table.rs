use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let repo = Self { _dir: dir, root };
        for (path, text) in files {
            repo.write(path, text);
        }
        repo
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        self.pipe(args, "")
    }

    fn pipe(&self, args: &[&str], text: impl AsRef<[u8]>) -> (i32, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_ref()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        let out = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(out).unwrap(),
        )
    }
}

fn formatted(files: &[(&str, &str)], shown: &str) -> String {
    let repo = Repo::new(files);
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    repo.read(shown)
}

const CODE: &str = "const total = { 'a': 1, b: [1,2] };\nif (total) {\n  console.log(\"x\");\n}\n";

#[test]
fn the_style_of_biome_needs_no_biome_json() {
    for (json, own) in [
        ("{}", "[fmt]\nstyle = \"biome\"\n"),
        (
            "{ \"formatter\": { \"indentStyle\": \"space\", \"lineWidth\": 40 }, \"javascript\": { \"formatter\": { \"quoteStyle\": \"single\", \"semicolons\": \"asNeeded\" } } }",
            "[fmt]\nstyle = \"biome\"\nuse_tabs = false\nprint_width = 40\n\n[fmt.javascript]\nsingle_quote = true\nsemi = false\n",
        ),
        (
            "{ \"json\": { \"formatter\": { \"expand\": \"always\" } }, \"css\": { \"formatter\": { \"enabled\": false } } }",
            "[fmt]\nstyle = \"biome\"\n\n[fmt.json]\nexpand = \"always\"\n\n[fmt.css]\nenabled = false\n",
        ),
    ] {
        for (file, text) in [
            ("a.js", CODE),
            ("a.json", "{\"a\":[1,2],\"b\":{\"c\":true}}\n"),
            ("a.css", "a{color:red}\n"),
            ("a.md", "*  one\n*  two\n"),
        ] {
            let before = formatted(&[("biome.json", json), (file, text)], file);
            let after = formatted(&[("rasp.toml", own), (file, text)], file);
            assert_eq!(after, before, "{file} with {json}");
        }
    }
}

#[test]
fn turning_on_a_language_that_biome_leaves_alone_keeps_the_prettier_config() {
    let text = format!("-  {}\n", "word ".repeat(30));
    let after = |config: &str| {
        let files = [
            ("rasp.toml", config),
            (".prettierrc", "proseWrap: always\n"),
            ("a.md", &text),
        ];
        formatted(&files, "a.md")
    };
    let alone = after("[fmt]\nstyle = \"biome\"\n");
    assert!(alone.lines().count() > 1, "{alone}");
    let config = "[fmt]\nstyle = \"biome\"\n\n[fmt.markdown]\nenabled = true\n";
    assert_eq!(after(config), alone);
}

const BY_BIOME: [(&str, &str, &str); 3] = [
    (".github/workflows/ci.yml", "on: push   \n", "yaml"),
    ("notes.md", "*  one\n", "markdown"),
    ("tool.toml", "a=1\n", "toml"),
];

#[test]
fn a_table_or_strict_wins_over_a_biome_json_for_what_biome_does_not_format() {
    for json in ["{}", "{ \"formatter\": { \"enabled\": false } }"] {
        for (file, text, table) in BY_BIOME {
            let run = |config: &str, args: &[&str]| {
                let repo = Repo::new(&[("biome.json", json), ("rasp.toml", config), (file, text)]);
                let (code, out) = repo.run(&[&["fmt"], args].concat());
                (code, out, repo.read(file) != text)
            };
            for config in [
                format!("[fmt.{table}]\n"),
                format!("[fmt.{table}]\nprint_width = 90\n"),
                "[fmt]\nstrict = true\n".to_owned(),
                format!("[fmt]\nstyle = \"biome\"\n\n[fmt.{table}]\n"),
                "[fmt]\nstyle = \"biome\"\nstrict = true\n".to_owned(),
            ] {
                let (code, out, _) = run(&config, &["--check", file]);
                assert_eq!(code, 1, "{json} {config} {file}: {out}");
                assert!(run(&config, &[file]).2, "{json} {config} {file}");
            }
            let (code, out, _) = run("", &["--check", "--strict", file]);
            assert_eq!(code, 1, "{json} {file}: {out}");
            let (code, out, _) = run("", &["--check", "--config", "biome.json", file]);
            assert_eq!(code, 0, "{json} {file}: {out}");
            let off = format!("[fmt]\nstrict = true\n\n[fmt.{table}]\nenabled = false\n");
            let (code, out, _) = run(&off, &["--check", file]);
            assert_eq!(code, 0, "{json} {file}: {out}");
            let said = format!("`enabled = false` under [fmt.{table}]");
            assert!(out.contains(&said), "{json} {file}: {out}");
        }
    }
}

#[test]
fn a_table_or_strict_leaves_alone_what_a_biome_json_leaves_out() {
    let configs = [
        "[fmt]\nstrict = true\n",
        "[fmt.markdown]\n\n[fmt.yaml]\n\n[fmt.toml]\n",
    ];
    let files = [
        ("gen/a.js", "a( )\n"),
        ("gen/a.md", "*  one\n"),
        ("gen/a.toml", "a=1\n"),
        ("gen/a.yaml", "a:   1\n"),
    ];
    for json in [
        r#"{ "files": { "includes": ["**", "!gen"] } }"#,
        r#"{ "files": { "includes": ["**/*.js", "!gen/**"] } }"#,
        r#"{ "files": { "includes": ["src/**/*.js", "biome.json"] } }"#,
        r#"{ "files": { "ignore": ["gen"] } }"#,
        r#"{ "formatter": { "includes": ["**", "!gen/**"] } }"#,
        r#"{ "overrides": [{ "includes": ["gen/**"], "formatter": { "enabled": false } }] }"#,
    ] {
        for config in configs {
            let own = [("biome.json", json), ("rasp.toml", config)];
            let repo = Repo::new(&[&own[..], &files].concat());
            for args in [&["fmt", "--check", "gen"][..], &["fmt", "gen"]] {
                let (code, out) = repo.run(args);
                assert_eq!(code, 0, "{json} {config}: {out}");
                let said = "4 files skipped (4 left out by biome.json)";
                assert!(out.contains(said), "{json} {config}: {out}");
            }
            for (file, text) in files {
                assert_eq!(repo.read(file), text, "{json} {config} {file}");
            }
        }
    }
    let only_scripts = r#"{ "files": { "includes": ["**/*.js"] } }"#;
    for config in configs {
        let after = formatted(
            &[
                ("biome.json", only_scripts),
                ("rasp.toml", config),
                files[3],
            ],
            files[3].0,
        );
        assert_eq!(after, "a: 1\n", "{config}");
    }
    let on = "[fmt.yaml]\nenabled = true\n";
    let left_out = r#"{ "files": { "includes": ["**", "!gen"] } }"#;
    let after = formatted(
        &[("biome.json", left_out), ("rasp.toml", on), files[3]],
        files[3].0,
    );
    assert_eq!(after, "a: 1\n");
}

#[test]
fn the_summary_says_why_biome_left_files_out() {
    let files = BY_BIOME.map(|(file, text, _)| (file, text));
    let style = ("rasp.toml", "[fmt]\nstyle = \"biome\"\n");
    let by_json = "left out because biome.json does not format";
    let by_style = "left out because `style = \"biome\"` does not format";
    for (files, config, said) in [
        (
            &files[..1],
            ("biome.json", "{}\n"),
            format!("1 file skipped (1 {by_json} it)"),
        ),
        (
            &files,
            ("biome.json", "{}\n"),
            format!("3 files skipped (3 {by_json} them)"),
        ),
        (
            &files,
            style,
            format!("4 files skipped (4 {by_style} them)"),
        ),
    ] {
        let (code, out) = Repo::new(&[files, &[config]].concat()).run(&["fmt", "--check"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&said), "{said}\n{out}");
    }
}

#[test]
fn the_summary_names_a_reason_only_when_no_warning_does() {
    let config =
        "{ \"overrides\": [{ \"files\": \"lwc/**\", \"options\": { \"parser\": \"lwc\" } }] }\n";
    let files = [
        (".prettierrc", config),
        ("lwc/card.html", "<p   >x</p>\n"),
        ("Cargo.lock", "version   = 4\n"),
    ];
    for (files, said) in [
        (&files[..2], "1 file skipped\n"),
        (
            &files,
            "2 files skipped (1 left out by its name, 1 named in a warning)\n",
        ),
    ] {
        let (code, out) = Repo::new(files).run(&["fmt", "--check"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(said), "{said}\n{out}");
        assert_eq!(out.matches("prettier's `lwc` parser").count(), 1, "{out}");
    }
}

#[test]
fn a_file_can_be_left_out_by_language_by_glob_and_by_size() {
    let config = "[fmt]\nexclude = [\"dist/\", \"*.gen.js\", \"!kept.gen.js\"]\n\n[fmt.css]\nenabled = false\n\n[[fmt.overrides]]\nfiles = [\"legacy/**\"]\noptions = { enabled = false }\n\n[[fmt.overrides]]\nfiles = [\"big.js\"]\noptions = { max_size = 10 }\n";
    let ugly = "const  a = 1\n";
    for (file, is_formatted) in [
        ("a.js", true),
        ("dist/a.js", false),
        ("a.gen.js", false),
        ("kept.gen.js", true),
        ("legacy/a.js", false),
        ("big.js", false),
    ] {
        let after = formatted(&[("rasp.toml", config), (file, ugly)], file);
        assert_eq!(after != ugly, is_formatted, "{file}: {after}");
    }
    for (file, is_formatted) in [("a.rs", true), ("dist/a.rs", false)] {
        let ugly = "fn  main( ) { }\n";
        let after = formatted(&[("rasp.toml", config), (file, ugly)], file);
        assert_eq!(after != ugly, is_formatted, "{file}: {after}");
    }
    let after = formatted(&[("rasp.toml", config), ("a.css", "a{ b:c }\n")], "a.css");
    assert_eq!(after, "a{ b:c }\n");
}

#[test]
fn a_file_can_be_left_out_of_one_tool_alone() {
    let word = format!("rec{}ve", "ie");
    let script = format!("var {word}  = 1;\nexport default {word};\n");
    let data = format!("{{\"{word}\":   1}}\n");
    let rules = "[lint.javascript.rules]\nno-var = \"error\"\n";
    let all = [["fmt", "--check"], ["lint", "."], ["spell", "."]];
    for (table, file, text, left_out) in [
        ("", "old/a.js", &script, None),
        (
            "[fmt]\nexclude = [\"old/\"]",
            "old/a.js",
            &script,
            Some("fmt"),
        ),
        (
            "[lint.javascript]\nexclude = [\"old/\"]",
            "old/a.js",
            &script,
            Some("lint"),
        ),
        (
            "[spell]\nexclude = [\"old/\"]",
            "old/a.js",
            &script,
            Some("spell"),
        ),
        ("[fmt.json]\nenabled = false", "a.json", &data, Some("fmt")),
    ] {
        let config = format!("{table}\n\n{rules}");
        let repo = Repo::new(&[("rasp.toml", &config), (file, text)]);
        for args in all {
            if file == "a.json" && args[0] == "lint" {
                continue;
            }
            let (code, out) = repo.run(&args);
            let said = match args[0] {
                "fmt" => format!("would reformat {file}"),
                "lint" => "no-var".to_owned(),
                _ => word.clone(),
            };
            let is_left_out = left_out == Some(args[0]);
            assert_eq!(
                out.contains(&said),
                !is_left_out,
                "{table} {args:?}:\n{out}"
            );
            assert!(code < 2, "{table} {args:?}:\n{out}");
        }
    }
}

#[test]
fn a_file_left_out_by_a_table_is_named_with_the_table() {
    let css = "a{ b:c }\n";
    for (config, file, text, reason) in [
        (
            "[fmt.css]\nenabled = false\n",
            "a.css",
            css,
            "is left out by `enabled = false` under [fmt.css] in rasp.toml",
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n",
            "old/a.css",
            css,
            "is left out by `enabled = false` under [[fmt.overrides]] in rasp.toml",
        ),
        (
            "[fmt]\nexclude = [\"old/\"]\n",
            "old/a.css",
            css,
            "is left out by `exclude` under [fmt] in rasp.toml",
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n",
            "old/a.sh",
            "if true; then\n      echo\nfi\n",
            "is left out by `enabled = false` under [[fmt.overrides]] in rasp.toml",
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n",
            "old/a.swift",
            "let  a = 1\n",
            "is left out by `enabled = false` under [[fmt.overrides]] in rasp.toml",
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { max_size = 5 }\n",
            "old/a.swift",
            "let  a = 1\n",
            "is left out by `max_size` in rasp.toml",
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { max_size = 5 }\n",
            "old/a.py",
            "a  =  1\n",
            "is left out by `max_size` in rasp.toml",
        ),
        (
            "[fmt]\nexclude = [\"old/\"]\n",
            "old/hook",
            "#!/bin/sh\nif true; then\n      echo\nfi\n",
            "is left out by `exclude` under [fmt] in rasp.toml",
        ),
        (
            "[fmt]\noff = [\"shfmt\"]\n",
            "a.sh",
            "echo   'a\0b'\n",
            "is left out by `off` under [fmt] in rasp.toml",
        ),
        (
            "[fmt]\noff = [\"shfmt\"]\n",
            "a.sh",
            "if true; then\n      echo\nfi\n",
            "is left out by `off` under [fmt] in rasp.toml",
        ),
    ] {
        let repo = Repo::new(&[("rasp.toml", config), (file, text)]);
        for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "--check", file]] {
            let (code, out) = repo.run(args);
            assert_eq!(code, 0, "{config}: {out}");
            assert!(out.contains(&format!("{file} {reason}")), "{out}");
            assert!(out.contains("1 file skipped"), "{out}");
        }
        assert_eq!(repo.read(file), text);
        let (code, out) = repo.pipe(&["fmt", "--check", "--stdin-filepath", file], text);
        assert_eq!((code, out), (0, format!("{file} {reason}\n")));
        let (code, out) = repo.pipe(&["fmt", "--stdin-filepath", file], text);
        assert_eq!((code, out.as_str()), (0, text));
    }
}

#[test]
fn piped_text_over_the_size_limit_stays_as_it_is() {
    let config = "[fmt]\nmax_size = 10\n";
    let text = "const  a = 1\n";
    let repo = Repo::new(&[("rasp.toml", config), ("a.js", text)]);
    let (code, out) = repo.pipe(&["fmt", "--stdin-filepath", "a.js"], text);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with(text), "{out}");
    let (code, out) = repo.pipe(&["fmt", "--check", "--stdin-filepath", "a.js"], text);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn the_size_of_piped_text_counts_and_not_the_size_of_the_file() {
    let config = "[fmt]\nmax_size = 14\n";
    let (short, long) = ("a  =  1\n", "a  =  1\nbb  =  22\n");
    for (name, short, long, formatted) in [
        ("a.py", short, long, "a = 1\n"),
        ("a.rb", short, long, "a = 1\n"),
        (
            "a.swift",
            "let  a = 1\n",
            "let  a = 1\nlet  b = 2\n",
            "let a = 1\n",
        ),
        ("a.js", "a  =  1;\n", "a  =  1;\nbb  =  2;\n", "a = 1;\n"),
    ] {
        for on_disk in [short, long] {
            let repo = Repo::new(&[("rasp.toml", config), (name, on_disk)]);
            let args = ["fmt", "--stdin-filepath", name];
            let (code, out) = repo.pipe(&args, short);
            assert_eq!((code, out.as_str()), (0, formatted), "{name}");
            let (code, out) = repo.pipe(&args, long);
            assert_eq!(code, 0, "{out}");
            assert!(out.starts_with(long), "{name}: {out}");
            let args = ["fmt", "--check", "--stdin-filepath", name];
            let (code, out) = repo.pipe(&args, short);
            assert_eq!(code, 1, "{name}: {out}");
            assert!(!out.contains("max_size"), "{name}: {out}");
            let (code, out) = repo.pipe(&args, long);
            assert_eq!(code, 0, "{name}: {out}");
            assert!(out.contains("is left out by `max_size`"), "{name}: {out}");
            let damaged = |text: &str| [b"\xff".as_slice(), text.as_bytes()].concat();
            let (code, out) = repo.pipe(&args, damaged(short));
            assert_eq!(code, 2, "{name}: {out}");
            let (code, out) = repo.pipe(&args, damaged(long));
            assert_eq!(code, 0, "{name}: {out}");
        }
    }
}

#[test]
fn several_files_left_out_by_one_table_share_a_line() {
    let repo = Repo::new(&[
        ("rasp.toml", "[fmt.css]\nenabled = false\n"),
        ("a.css", "a{ b:c }\n"),
        ("b.css", "a{ b:c }\n"),
        ("c.css", "a{ b:c }\n"),
    ]);
    let (code, out) = repo.run(&["fmt", "--check"]);
    assert_eq!(code, 0, "{out}");
    let line =
        "a.css is left out by `enabled = false` under [fmt.css] in rasp.toml, and so are 2 more\n";
    assert!(out.contains(line), "{out}");
}

#[test]
fn python_can_be_left_out_like_every_other_language() {
    let ugly = "x = { 'a':1 }\n";
    let section = "is left out by `enabled = false` under [fmt.python] in rasp.toml";
    let in_override = "is left out by `enabled = false` under [[fmt.overrides]] in rasp.toml";
    for (config, file, reason) in [
        ("[fmt.python]\nenabled = false\n", "a.py", Some(section)),
        ("[fmt.python]\nenabled = false\n", "a.pyi", Some(section)),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n",
            "old/a.py",
            Some(in_override),
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n",
            "a.py",
            None,
        ),
        (
            "[fmt.python]\nenabled = false\n\n[[fmt.overrides]]\nfiles = [\"new/**\"]\noptions = { enabled = true }\n",
            "new/a.py",
            None,
        ),
        (
            "[[fmt.overrides]]\nfiles = [\"old/**\"]\noptions = { enabled = false }\n\n[[fmt.overrides]]\nfiles = [\"old/new/**\"]\noptions = { enabled = true }\n",
            "old/new/a.py",
            None,
        ),
    ] {
        let repo = Repo::new(&[("rasp.toml", config), (file, ugly)]);
        let expected = i32::from(reason.is_none());
        for args in [&["fmt", "--check"][..], &["fmt", "--check", file]] {
            let (code, out) = repo.run(args);
            assert_eq!(code, expected, "{config} {file}: {out}");
            if let Some(reason) = reason {
                assert!(out.contains(&format!("{file} {reason}")), "{out}");
            }
        }
        let (code, out) = repo.pipe(&["fmt", "--check", "--stdin-filepath", file], ugly);
        assert_eq!(code, expected, "{config} {file}: {out}");
        let (code, out) = repo.pipe(&["fmt", "--stdin-filepath", file], ugly);
        assert_eq!(code, 0, "{config} {file}: {out}");
        assert_eq!(out == ugly, reason.is_some(), "{config} {file}: {out}");
        let (code, out) = repo.run(&["fmt"]);
        assert_eq!(code, 0, "{config} {file}: {out}");
        assert_eq!(repo.read(file) == ugly, reason.is_some(), "{config} {file}");
    }
}

#[test]
fn a_nested_rasp_toml_leaves_out_its_own_python_files() {
    let ugly = "x = { 'a':1 }\n";
    let repo = Repo::new(&[
        ("rasp.toml", "[fmt]\nprint_width = 100\n"),
        ("api/rasp.toml", "[fmt.python]\nenabled = false\n"),
        ("api/a.py", ugly),
        ("web/a.py", ugly),
    ]);
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.read("api/a.py"), ugly, "{out}");
    assert_ne!(repo.read("web/a.py"), ugly, "{out}");
}

#[test]
fn a_language_in_off_points_to_its_table() {
    let config = "[fmt]\noff = [\"css\"]\n";
    let repo = Repo::new(&[("rasp.toml", config), ("a.css", "a{ b:c }\n")]);
    let (code, out) = repo.run(&["fmt", "--check"]);
    assert_eq!(code, 2, "{out}");
    let hint = "`off` takes names of formatters; set `enabled = false` under [fmt.css] instead";
    assert!(out.contains(hint), "{out}");
}

#[test]
fn the_folders_biome_leaves_out_keep_their_python_files() {
    let biome = "{\n  \"files\": { \"includes\": [\"**\", \"!engine\"] },\n  \"linter\": { \"enabled\": false }\n}\n";
    let ugly = "x = { 'a':1 }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", CODE),
        ("engine/a.js", CODE),
        ("engine/a.py", ugly),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists("biome.json"), "{out}");
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.read("engine/a.js"), CODE);
    assert_ne!(repo.read("engine/a.py"), ugly);
}

#[test]
fn a_parser_in_an_override_picks_the_formatter() {
    let text = "{\"a\":1,\"b\":[1,2]}\n";
    let prettier = "{ \"overrides\": [{ \"files\": \"a.json\", \"options\": { \"parser\": \"json-stringify\" } }] }\n";
    let own =
        "[[fmt.overrides]]\nfiles = [\"a.json\"]\noptions = { parser = \"json-stringify\" }\n";
    let before = formatted(&[(".prettierrc", prettier), ("a.json", text)], "a.json");
    let after = formatted(&[("rasp.toml", own), ("a.json", text)], "a.json");
    assert_eq!(after, before);
}

#[test]
fn an_unknown_style_or_option_is_an_error() {
    for (config, word) in [
        ("[fmt]\nstyle = \"biom\"\n", "biome"),
        ("[fmt.json]\nexpanded = \"always\"\n", "expand"),
    ] {
        let repo = Repo::new(&[("rasp.toml", config), ("a.js", CODE)]);
        let (code, out) = repo.run(&["fmt"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains(word), "{out}");
    }
}

#[test]
fn a_prettier_config_and_its_ignore_file_move_into_rasp_toml() {
    let prettier = "{\n  \"singleQuote\": true,\n  \"printWidth\": 100,\n  \"plugins\": [\"some-plugin\"],\n  \"overrides\": [\n    { \"files\": [\"*.test.js\"], \"excludeFiles\": [\"old.test.js\", \"old/**\"], \"options\": { \"semi\": false } }\n  ]\n}\n";
    let repo = Repo::new(&[
        (".prettierrc", prettier),
        (".prettierignore", "# built\ndist/\n"),
        ("a.js", CODE),
        ("a.test.js", CODE),
        ("old/b.test.js", CODE),
        ("old.test.js", CODE),
        ("dist/c.js", CODE),
    ]);
    let (_, before) = repo.run(&["fmt", "--diff"]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("`rasp fmt` finds the same before and after [fmt]: 4 findings"),
        "{out}"
    );
    assert!(out.contains("left out plugins"), "{out}");
    assert!(
        out.contains("left out overrides[0].excludeFiles with a folder"),
        "{out}"
    );
    assert!(!repo.exists(".prettierrc"), "{out}");
    assert!(!repo.exists(".prettierignore"), "{out}");
    let written: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let expected: toml::Table = toml::from_str(
        "[fmt]\nsingle_quote = true\nprint_width = 100\nexclude = [\"dist/\"]\n\n[[fmt.overrides]]\nfiles = [\"*.test.js\"]\nexclude_files = [\"old.test.js\"]\noptions = { semi = false }\n",
    )
    .unwrap();
    assert_eq!(written, expected);
    let (_, after) = repo.run(&["fmt", "--diff"]);
    let changes = |text: &str| {
        let (_, scripts) = text.split_once("--- a/a.js").unwrap();
        scripts
            .lines()
            .filter(|line| line.starts_with(['+', '-']))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(changes(&after), changes(&before));
}

#[test]
fn the_settings_for_web_files_do_not_reach_python() {
    let repo = Repo::new(&[
        (".prettierrc", "printWidth: 40\nsingleQuote: true\n"),
        ("a.js", CODE),
        (
            "a.py",
            "name = \"a long line that has more than forty characters\"\n",
        ),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists(".prettierrc"), "{out}");
    let config = repo.read("rasp.toml");
    assert!(config.contains("[fmt.javascript]"), "{config}");
    let (code, out) = repo.run(&["fmt", "--check", "a.py"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_biome_json_without_lint_rules_goes_when_everything_moved() {
    let biome = "{\n  \"files\": { \"includes\": [\"**\", \"!dist\"] },\n  \"linter\": { \"enabled\": false },\n  \"formatter\": { \"indentStyle\": \"space\", \"lineWidth\": 60 },\n  \"javascript\": { \"formatter\": { \"quoteStyle\": \"single\" } },\n  \"overrides\": [{ \"includes\": [\"**/*.test.js\"], \"formatter\": { \"indentWidth\": 4 } }]\n}\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", CODE),
        ("a.test.js", CODE),
        ("dist/b.js", CODE),
        ("a.md", "*  one\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("removed biome.json"), "{out}");
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    let code = repo.read("a.js");
    assert!(code.contains("  console.log('x');"), "{code}");
    assert!(repo.read("a.test.js").contains("    console.log('x');"));
    assert_eq!(repo.read("dist/b.js"), CODE);
    assert_eq!(repo.read("a.md"), "*  one\n");
}

#[test]
fn a_biome_json_and_a_prettier_config_become_one_table() {
    let biome = "{\n  \"files\": { \"includes\": [\"**\", \"!old.ts\"] },\n  \"linter\": { \"enabled\": false },\n  \"formatter\": { \"indentStyle\": \"space\", \"lineWidth\": 100 },\n  \"javascript\": { \"formatter\": { \"quoteStyle\": \"single\", \"semicolons\": \"asNeeded\" } }\n}\n";
    let long = "word ".repeat(30);
    let repo = Repo::new(&[
        ("biome.json", biome),
        (
            ".prettierrc.json",
            "{ \"tabWidth\": 2, \"singleQuote\": true, \"proseWrap\": \"always\" }\n",
        ),
        (".prettierignore", "kept/\n"),
        ("a.ts", CODE),
        ("old.ts", CODE),
        ("kept/a.ts", CODE),
        ("kept/a.sh", "if true; then\n      echo\nfi\n"),
        ("a.py", "name = \"x\"\n"),
        ("a.md", &format!("*  {long}\n")),
        ("a.yml", "a:   \"b\"\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists("biome.json"), "{out}");
    assert!(!repo.exists(".prettierrc.json"), "{out}");
    let said = "left out .prettierrc.json for the files that Biome formats: biome.json decides there, and `rasp fmt` followed .prettierrc.json until now";
    assert!(out.contains(said), "{out}");
    let proven = "`rasp fmt` finds the same with [fmt] as with the Biome config, and with the Prettier config for the files that Biome leaves alone";
    assert!(out.contains(proven), "{out}");
    let config = repo.read("rasp.toml");
    assert!(config.contains("[fmt.markdown]"), "{config}");
    assert!(config.contains("[fmt.yaml]"), "{config}");
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    let text = repo.read("a.ts");
    assert!(text.contains("  console.log('x')\n"), "{text}");
    assert_eq!(repo.read("old.ts"), CODE);
    assert!(!repo.exists(".prettierignore"), "{out}");
    assert_eq!(repo.read("kept/a.ts"), CODE);
    let text = repo.read("kept/a.sh");
    assert_eq!(text, "if true; then\n      echo\nfi\n");
    let text = repo.read("a.md");
    assert!(
        text.starts_with("- word") && text.lines().count() > 1,
        "{text}"
    );
    assert_eq!(repo.read("a.yml"), "a: 'b'\n");
}

#[test]
fn the_includes_of_biome_reach_the_same_files_after_the_move() {
    let tidy = "export const a = \"x\";\n";
    let untidy = "export const a = \"x\"\n";
    for (includes, file, is_moved, is_formatted) in [
        ("\"**\", \"src/special.js\"", "a.js", true, true),
        (
            "\"**\", \"!libs/lib-3.6\"",
            "libs/lib-3.6/a.js",
            true,
            false,
        ),
        ("\"**\", \"!libs\", \"libs/keep.js\"", "a.js", false, true),
    ] {
        let biome = format!(
            "{{ \"files\": {{ \"includes\": [{includes}] }}, \"linter\": {{ \"enabled\": false }} }}\n"
        );
        let repo = Repo::new(&[("biome.json", &biome), (file, tidy)]);
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(repo.exists("biome.json"), !is_moved, "{out}");
        assert_eq!(out.contains("takes files back in"), !is_moved, "{out}");
        repo.write(file, untidy);
        let (code, out) = repo.run(&["fmt", "--check", file]);
        assert_eq!(code, i32::from(is_formatted), "{includes}:\n{out}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_a_config_is_still_a_link_when_the_move_is_taken_back() {
    let repo = Repo::new(&[
        ("conf/web.json", "{ \"semi\": false }\n"),
        ("packages/a/.prettierrc", "{ \"singleQuote\": true }\n"),
        ("packages/a/a.js", CODE),
    ]);
    let link = repo.root.join(".prettierrc");
    std::os::unix::fs::symlink("conf/web.json", &link).unwrap();
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("stays in use"), "{out}");
    assert_eq!(
        std::fs::read_link(&link).unwrap(),
        PathBuf::from("conf/web.json")
    );
}

#[test]
fn a_biome_json_that_cannot_be_read_in_full_is_kept() {
    let rest = "\"linter\": { \"enabled\": false }";
    let missing = format!("{{ \"extends\": [\"@shop/biome\"], {rest} }}\n");
    let repo = Repo::new(&[("biome.json", &missing), ("a.js", CODE)]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("not imported extends"), "{out}");
    assert!(repo.exists("biome.json"), "{out}");
    let repo = Repo::new(&[("biome.json", &format!("{{ {rest}")), ("a.js", CODE)]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("invalid") && out.contains("biome.json"),
        "{out}"
    );
    assert!(!repo.exists("rasp.toml"), "{out}");
}

#[test]
fn a_script_with_a_long_first_line_is_formatted() {
    let text = format!(
        "#!/nix/store/{}-bash-interactive-5.3/bin/bash\nif true; then\n      echo\nfi\n",
        "a".repeat(32)
    );
    let repo = Repo::new(&[("rasp.toml", "[fmt]\n"), ("hook", &text)]);
    let (code, out) = repo.run(&["fmt", "--check"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("hook"), "{out}");
}

#[test]
fn an_include_of_biome_without_a_folder_stays_in_the_top_folder() {
    let biome = "{ \"linter\": { \"enabled\": false }, \"overrides\": [{ \"includes\": [\"*.js\", \"main.ts\"], \"javascript\": { \"formatter\": { \"quoteStyle\": \"single\" } } }] }\n";
    let double = "export const b = \"x\";\n";
    let single = "export const b = 'x';\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", single),
        ("main.ts", single),
        ("src/b.js", double),
        ("src/main.ts", double),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists("biome.json"), "{out}");
    let (code, out) = repo.run(&["fmt", "--check", "a.js", "main.ts", "src"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn an_override_of_biome_for_one_language_leaves_the_others_alone() {
    let biome = "{ \"linter\": { \"enabled\": false }, \"overrides\": [{ \"includes\": [\"src/**\"], \"json\": { \"formatter\": { \"indentStyle\": \"space\", \"indentWidth\": 4 } }, \"css\": { \"formatter\": { \"indentStyle\": \"space\", \"indentWidth\": 2 } } }] }\n";
    let repo = Repo::new(&[("biome.json", biome), ("src/a.js", "export const a = 1;\n")]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists("biome.json"), "{out}");
    repo.write("src/a.js", "if (a) {\n\tb();\n}\n");
    repo.write("src/a.css", "a {\n  top: 0;\n}\n");
    repo.write("src/a.scss", "a {\n\ttop: 0;\n}\n");
    repo.write("src/a.json", "{\n    \"a\": [{ \"b\": 1 }]\n}\n");
    let (code, out) = repo.run(&["fmt", "--check", "src"]);
    assert_eq!(code, 0, "{out}\n{}", repo.read("rasp.toml"));
}

#[test]
fn a_biome_json_that_another_one_extends_is_kept() {
    for (extends, is_kept) in [
        ("[\"//\"]", true),
        ("\"//\"", true),
        ("[\"../biome.json\"]", true),
        ("[\"./own.json\"]", false),
    ] {
        let below = format!("{{ \"root\": false, \"extends\": {extends} }}\n");
        let repo = Repo::new(&[
            (
                "biome.json",
                "{ \"formatter\": { \"indentStyle\": \"space\" }, \"linter\": { \"enabled\": false } }\n",
            ),
            ("web/biome.json", &below),
            ("web/own.json", "{}\n"),
        ]);
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(repo.exists("biome.json"), is_kept, "{extends}:\n{out}");
        assert_eq!(
            out.contains("not imported what web/biome.json takes from biome.json"),
            is_kept,
            "{out}"
        );
    }
}

#[test]
fn every_setting_of_biome_is_named() {
    let biome = "{ \"javascript\": { \"parser\": { \"jsxEverywhere\": false }, \"jsxRuntime\": \"reactClassic\" }, \"linter\": { \"enabled\": false } }\n";
    let repo = Repo::new(&[("biome.json", biome)]);
    let (_, out) = repo.run(&["config", "migrate"]);
    for name in ["javascript.parser.jsxEverywhere", "javascript.jsxRuntime"] {
        assert!(out.contains(&format!("left out {name}: ")), "{out}");
    }
}

#[test]
fn a_prettier_config_in_javascript_is_named() {
    for name in ["prettier.config.js", ".prettierrc.mjs"] {
        let repo = Repo::new(&[(name, "export default { semi: false };\n")]);
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("not imported the whole file: it is code"),
            "{out}"
        );
        assert!(repo.exists(name), "{out}");
    }
}

#[test]
fn globs_of_a_package_keep_their_folder_and_take_files_back() {
    let table = "[fmt]\nexclude = [\"*.ts\", \"!keep.ts\"]\n\n[[fmt.overrides]]\nfiles = [\"./*.js\"]\n\n[fmt.overrides.options]\nsemi = false\n";
    let repo = Repo::new(&[
        ("rasp.toml", ""),
        ("web/rasp.toml", table),
        ("web/a.js", "a( );\n"),
        ("web/deep/a.js", "a( );\n"),
        ("web/b.ts", "a( );\n"),
        ("web/keep.ts", "a( );\n"),
    ]);
    let (code, out) = repo.run(&["fmt"]);
    assert_eq!(code, 0, "{out}");
    for (path, text) in [
        ("web/a.js", "a()\n"),
        ("web/deep/a.js", "a();\n"),
        ("web/b.ts", "a( );\n"),
        ("web/keep.ts", "a();\n"),
    ] {
        assert_eq!(repo.read(path), text, "{path}\n{out}");
    }
}

#[test]
fn an_exclude_with_a_dot_holds_for_the_folder_of_its_table() {
    let table = "[fmt]\nexclude = [\"./*.js\", \"gen/*\", \"!./gen/keep.ts\"]\n";
    for root in ["", "web/"] {
        for with_a_table_above in [false, true] {
            let repo = Repo::new(&[(&format!("{root}rasp.toml"), table)]);
            if with_a_table_above && !root.is_empty() {
                repo.write("rasp.toml", "");
            }
            let files = [
                ("a.js", false),
                ("deep/a.js", true),
                ("gen/a.ts", false),
                ("gen/keep.ts", true),
            ];
            for (file, _) in files {
                repo.write(&format!("{root}{file}"), "a( );\n");
            }
            let (code, out) = repo.run(&["fmt"]);
            assert_eq!(code, 0, "{out}");
            for (file, is_formatted) in files {
                let text = if is_formatted { "a();\n" } else { "a( );\n" };
                let after = repo.read(&format!("{root}{file}"));
                assert_eq!(after, text, "{root}{file} {with_a_table_above}\n{out}");
            }
        }
    }
}

#[test]
fn a_line_that_prettierignore_never_matches_is_not_moved() {
    let repo = Repo::new(&[
        (".prettierignore", "./a.js\nb.js\n!./b.js\n"),
        ("a.js", "a( );\n"),
        ("b.js", "a( );\n"),
    ]);
    for step in ["before", "after"] {
        let (code, out) = repo.run(&["fmt", "--check"]);
        assert_eq!(code, 1, "{step}: {out}");
        assert!(out.contains("would reformat a.js"), "{step}: {out}");
        assert!(!out.contains("would reformat b.js"), "{step}: {out}");
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{step}: {out}");
        assert!(!repo.exists(".prettierignore"), "{step}: {out}");
    }
    let table = repo.read("rasp.toml");
    assert!(table.contains("exclude = [\"b.js\"]"), "{table}");
}
