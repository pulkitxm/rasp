use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const OTHER: &str = "team.toml";

const SETTINGS: &str = r#"[lint]
strict = true

[lint.python]
select = ["T201"]

[lint.javascript]
plugins = []

[lint.javascript.categories]
correctness = "off"

[lint.javascript.rules]
no-console = "error"

[lint.actions]
runner_labels = ["big-box"]

[sql]
dialect = "postgres"
"#;

const WORKFLOW: &str = "on: push\njobs:\n  a:\n    runs-on: big-box\n    steps:\n      - run: echo ${{ nothing.here }}\n";

const LINTED: [(&str, &str); 19] = [
    ("a.py", "import os\nprint(1)\n"),
    ("a.js", "const unused = 1;\nconsole.log(2);\n"),
    ("a.tsx", "export const a = () => { console.log(2); };\n"),
    (".github/workflows/a.yml", WORKFLOW),
    ("a.sh", "#!/bin/sh\necho $1\n"),
    ("Dockerfile", "FROM debian\n"),
    (
        "a.sql",
        "SELECT a,b from shop where c::text = '1' AND d ILIKE 'x'\n",
    ),
    ("a.rb", "a = { :b => 1 }\n"),
    (
        "main.tf",
        "variable \"a\" {}\n\noutput \"b\" {\n  value = \"${var.a}\"\n}\n",
    ),
    (
        "a.proto",
        "syntax = \"proto3\";\n\nmessage shop_item {\n  string Name = 1;\n}\n",
    ),
    ("a.php", "<?php\n$a = array(1);\n"),
    ("a.kt", "fun main() {\n    val a = 1;\n}\n"),
    ("a.swift", "let a = 1;\n"),
    ("a.c", "int main(void) {\n  int a;\n  return a;\n}\n"),
    ("main.go", "package main\n\nfunc main() {}\n"),
    ("A.java", "class A {\n  int a=1;\n}\n"),
    ("a.dart", "void main() {\n  print(\"a\");\n}\n"),
    ("a.css", "a { color: red; color: red; }\n"),
    ("a.md", "[a](missing.md)\n"),
];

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
            let path = repo.root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        repo
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.root.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn run(&self, below: &str, args: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.root.join(below))
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn linted(&self, below: &str, args: &[&str]) -> (Option<i32>, Value, String) {
        let args = [&["lint", "--format", "json"], args].concat();
        let (code, out, err) = self.run(below, &args);
        let report: Value =
            serde_json::from_str(&out).unwrap_or_else(|error| panic!("{error}: {out}{err}"));
        (code, report["diagnostics"].clone(), err)
    }
}

fn rules(found: &Value) -> Vec<&str> {
    let found = found.as_array().unwrap();
    found
        .iter()
        .map(|item| item["rule"].as_str().unwrap())
        .collect()
}

#[test]
fn every_linter_reads_a_rasp_file_under_another_name_as_it_reads_rasp_toml() {
    for (file, text) in LINTED {
        let own = Repo::new(&[("rasp.toml", SETTINGS), (file, text)]);
        let other = Repo::new(&[(OTHER, SETTINGS), (file, text)]);
        let (code, found, said) = own.linted("", &[]);
        for args in [
            &["--config", OTHER][..],
            &["--config=team.toml"],
            &["-c", OTHER],
            &["-c=team.toml"],
            &["-cteam.toml"],
        ] {
            let (other_code, other_found, other_said) = other.linted("", args);
            assert_eq!(other_found, found, "{file} {args:?}\n{other_said}");
            assert_eq!(other_code, code, "{file} {args:?}\n{other_said}\n{said}");
            assert!(
                !other_said.contains("unknown field"),
                "{file}\n{other_said}"
            );
        }
    }
}

#[test]
fn a_named_rasp_file_takes_the_place_of_rasp_toml_for_all_linters_at_once() {
    let on_disk =
        "[lint.python]\nselect = [\"F401\"]\n\n[lint.javascript.rules]\nno-var = \"error\"\n";
    let repo = Repo::new(&[
        ("rasp.toml", on_disk),
        (OTHER, SETTINGS),
        ("src/a.py", "import os\nprint(1)\n"),
        ("src/a.js", "var unused = 1;\nconsole.log(2);\n"),
        (".github/workflows/a.yml", WORKFLOW),
    ]);
    let (code, found, said) = repo.linted("", &["--config", OTHER]);
    assert_eq!(code, Some(1), "{said}");
    let rules = rules(&found);
    let has = |name: &str| rules.iter().any(|rule| rule.ends_with(name));
    assert!(has("T201") && has("no-console"), "{rules:?}\n{said}");
    assert!(!has("F401") && !has("no-var"), "{rules:?}\n{said}");
    assert!(!found.to_string().contains("big-box"), "{found}");
    let (_, below, said) = repo.linted("src", &["--config", "../team.toml"]);
    let below = below.to_string();
    assert!(
        below.contains("T201") && below.contains("no-console"),
        "{below}\n{said}"
    );
    assert!(
        !below.contains("F401") && !below.contains("no-var"),
        "{below}\n{said}"
    );
}

#[test]
fn the_globs_for_python_in_a_named_rasp_file_start_in_its_folder() {
    let settings = "[lint.python.lint]\nselect = [\"F401\"]\n\n[lint.python.lint.per-file-ignores]\n\"src/*.py\" = [\"F401\"]\n";
    for (name, args) in [
        ("rasp.toml", &[][..]),
        (OTHER, &["--config", "../team.toml"]),
    ] {
        let repo = Repo::new(&[
            (name, settings),
            ("src/a.py", "import os\n"),
            ("lib/a.py", "import os\n"),
        ]);
        for (below, found) in [("src", &[][..]), ("lib", &["ruff/F401"])] {
            let (_, diagnostics, said) = repo.linted(below, args);
            assert_eq!(rules(&diagnostics), found, "{name} {below}: {said}");
        }
    }
}

#[test]
fn a_mistake_in_a_named_rasp_file_is_told_by_rasp() {
    let repo = Repo::new(&[
        (OTHER, "[lint]\nstrict = true\n\n[filez]\nexclude = []\n"),
        ("a.py", "print(1)\n"),
        ("a.js", "console.log(2);\n"),
    ]);
    for command in ["lint", "fmt"] {
        let (code, out, err) = repo.run("", &[command, "--config", OTHER]);
        assert_eq!(code, Some(2), "{out}{err}");
        assert!(err.contains("unknown field `filez`"), "{out}{err}");
        assert!(err.contains("invalid config"), "{out}{err}");
    }
    repo.write(OTHER, "[lint.javascript]\nrule = {}\n");
    let (code, out, err) = repo.run("", &["lint", "--config", OTHER]);
    assert_eq!(code, Some(2), "{out}{err}");
    assert!(err.contains("(did you mean `rules`?)"), "{out}{err}");
    repo.write(
        OTHER,
        "[lint]\nselect = [\"T201\"]\n\n[format]\nquote-style = \"single\"\n",
    );
    let (_, found, said) = repo.linted("", &["--config", OTHER]);
    assert!(rules(&found).contains(&"ruff/T201"), "{found} {said}");
}

#[test]
fn a_config_of_ruff_or_oxlint_reaches_only_its_own_linter() {
    let repo = Repo::new(&[
        ("strict-ruff.toml", "[lint]\nselect = [\"T201\"]\n"),
        ("ox.json", "{ \"rules\": { \"no-console\": \"error\" } }\n"),
        ("a.py", "import os\nprint(1)\n"),
        ("a.js", "console.log(2);\n"),
    ]);
    for flag in ["--config", "-c"] {
        let (_, found, said) = repo.linted("", &[flag, "strict-ruff.toml"]);
        assert_eq!(rules(&found), ["ruff/T201"], "{flag}: {said}");
    }
    let (_, found, said) = repo.linted("", &["--config", "lint.select=['T201']"]);
    assert_eq!(rules(&found), ["ruff/T201"], "{said}");
    let (_, found, said) = repo.linted("", &["--config", "ox.json"]);
    let text = found.to_string();
    assert!(
        text.contains("F401") && text.contains("no-console"),
        "{text}\n{said}"
    );
}

#[test]
fn a_config_of_oxlint_wins_beside_a_named_rasp_file() {
    let repo = Repo::new(&[
        (OTHER, SETTINGS),
        ("ox.json", "{ \"rules\": { \"no-debugger\": \"error\" } }\n"),
        ("a.js", "console.log(2);\ndebugger;\n"),
    ]);
    for args in [
        &["--config", OTHER, "--config", "ox.json"][..],
        &["--config", OTHER, "--config=ox.json"],
    ] {
        let (code, found, said) = repo.linted("", args);
        assert_eq!(code, Some(1), "{args:?}: {said}");
        assert_eq!(rules(&found), ["oxlint/eslint/no-debugger"], "{args:?}");
    }
}

#[test]
fn the_formatter_reads_a_rasp_file_under_another_name() {
    let settings = "[fmt]\nexclude = [\"kept.js\"]\n\n[fmt.javascript]\nsingle_quote = true\n\n[lint.python]\nline-length = 20\n";
    let files = [
        ("a.js", "const  a = \"b\";\n"),
        ("kept.js", "const  a = \"b\";\n"),
        ("a.py", "total = add(first, second)\n"),
        ("a.css", "a{color:red}\n"),
    ];
    let formatted = |name: &str, args: &[&str]| {
        let repo = Repo::new(&[&[(name, settings)], &files[..]].concat());
        let (code, out, err) = repo.run("", &[&["fmt"], args].concat());
        assert_eq!(code, Some(0), "{out}{err}");
        files.map(|(file, _)| repo.read(file))
    };
    let own = formatted("rasp.toml", &[]);
    assert_eq!(own[0], "const a = 'b';\n");
    assert_eq!(own[1], files[1].1);
    assert_ne!(own[2], files[2].1);
    assert_eq!(formatted(OTHER, &["--config", OTHER]), own);
    assert_eq!(formatted(OTHER, &["--config=team.toml"]), own);
}

#[test]
fn deadcode_reads_a_rasp_file_under_another_name() {
    let repo = Repo::new(&[
        (OTHER, "[deadcode]\nentry = [\"main.js\"]\n"),
        (
            "package.json",
            "{ \"name\": \"shop\", \"type\": \"module\" }\n",
        ),
        ("main.js", "import { used } from './a.js';\nused();\n"),
        ("a.js", "export const used = () => 1;\n"),
        ("left.js", "export const left = 1;\n"),
    ]);
    let (code, out, err) = repo.run("", &["deadcode", "--config", OTHER]);
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(out.contains("left.js"), "{out}{err}");
    assert!(!out.contains("main.js"), "{out}{err}");
    let repo = Repo::new(&[
        (OTHER, "[lint]\nstrict = true\n"),
        ("knip.json", "{ \"ignore\": [\"left.js\"] }\n"),
        (
            "package.json",
            "{ \"name\": \"shop\", \"main\": \"main.js\" }\n",
        ),
        ("main.js", "console.log(1);\n"),
        ("left.js", "export const left = 1;\n"),
    ]);
    let (code, out, err) = repo.run("", &["deadcode", "--config", OTHER]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!err.contains("plain object"), "{out}{err}");
}

#[test]
fn a_named_rasp_file_without_a_table_hides_the_one_of_rasp_toml() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[lint.javascript.rules]\nno-console = \"error\"\n",
        ),
        (OTHER, "[rules]\nno-em-dash = \"error\"\n"),
        ("a.js", "console.log(2);\n"),
    ]);
    let (_, found, said) = repo.linted("", &[]);
    assert_eq!(rules(&found), ["oxlint/eslint/no-console"], "{said}");
    let (_, found, said) = repo.linted("", &["--config", OTHER]);
    assert!(rules(&found).is_empty(), "{said}");
}

#[test]
fn a_config_of_ruff_counts_in_each_spelling_of_the_flag() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.py"), "import os\nprint(1)\n").unwrap();
    std::fs::write(
        folder.path().join("prints.toml"),
        "[lint]\nselect = [\"T201\"]\n",
    )
    .unwrap();
    let lint = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .args(args)
            .current_dir(folder.path())
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        (output.status.code(), said)
    };
    for args in [
        &["--config", "prints.toml"][..],
        &["--config=prints.toml"],
        &["-c", "prints.toml"],
        &["-c=prints.toml"],
        &["-cprints.toml"],
    ] {
        let (_, said) = lint(args);
        assert!(
            said.contains("T201") && !said.contains("F401"),
            "{args:?}\n{said}"
        );
    }
    for args in [
        &["--config=gone.toml"][..],
        &["-c", "gone.toml"],
        &["-cgone.toml"],
    ] {
        let (code, said) = lint(args);
        assert_eq!(code, Some(2), "{args:?}\n{said}");
    }
}

#[test]
fn a_named_rasp_file_without_a_dialect_leaves_sql_files_readable() {
    let sql = ("a.sql", "select  1\n");
    let repo = Repo::new(&[(OTHER, "[lint]\nstrict = true\n"), sql]);
    let (code, found, said) = repo.linted("", &["--config", OTHER]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(rules(&found), ["sqruff/LT01"], "{said}");
    let (code, out, err) = repo.run("", &["fmt", "--config", OTHER]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(repo.read("a.sql"), "select 1\n");
}

#[test]
fn a_named_file_in_another_folder_keeps_the_places_of_all_findings() {
    let repo = Repo::new(&[
        ("shared/team.toml", SETTINGS),
        ("a.js", "console.log(2);\n"),
        ("a.py", "print(1)\n"),
    ]);
    let args = ["lint", "--format", "json", "--config", "shared/team.toml"];
    let (code, out, err) = repo.run("", &args);
    assert_eq!(code, Some(1), "{out}{err}");
    let report: Value = serde_json::from_str(&out).unwrap();
    let root = PathBuf::from(report["root"].as_str().unwrap());
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{out}");
    for item in found {
        let path = root.join(item["path"].as_str().unwrap());
        assert!(path.is_file(), "{} is not a file: {out}", path.display());
    }
}
