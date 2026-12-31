use std::path::PathBuf;
use std::process::Command;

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
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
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
    let prettier = "{\n  \"singleQuote\": true,\n  \"printWidth\": 100,\n  \"plugins\": [\"some-plugin\"],\n  \"overrides\": [\n    { \"files\": [\"*.test.js\"], \"excludeFiles\": \"old/**\", \"options\": { \"semi\": false } }\n  ]\n}\n";
    let repo = Repo::new(&[
        (".prettierrc", prettier),
        (".prettierignore", "# built\ndist/\n"),
        ("a.js", CODE),
        ("a.test.js", CODE),
        ("old/b.test.js", CODE),
        ("dist/c.js", CODE),
    ]);
    let (_, before) = repo.run(&["fmt", "--diff"]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("`rasp fmt` finds the same before and after [fmt]"),
        "{out}"
    );
    assert!(out.contains("left out plugins"), "{out}");
    assert!(!repo.exists(".prettierrc"), "{out}");
    assert!(!repo.exists(".prettierignore"), "{out}");
    let written: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let expected: toml::Table = toml::from_str(
        "[fmt]\nsingle_quote = true\nprint_width = 100\nexclude = [\"dist/\"]\n\n[[fmt.overrides]]\nfiles = [\"*.test.js\"]\nexclude_files = [\"old/**\"]\noptions = { semi = false }\n",
    )
    .unwrap();
    assert_eq!(written, expected);
    let (_, after) = repo.run(&["fmt", "--diff"]);
    let changes = |text: &str| {
        text.lines()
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
    assert!(text.starts_with("- word") && text.lines().count() > 1, "{text}");
    assert_eq!(repo.read("a.yml"), "a: 'b'\n");
}
