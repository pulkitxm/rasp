#![cfg(all(feature = "js", feature = "sql"))]

use std::path::Path;
use std::process::{Command, Output, Stdio};

const DIALECTS: [&str; 28] = [
    "ansi",
    "athena",
    "bigquery",
    "clickhouse",
    "databricks",
    "db2",
    "doris",
    "duckdb",
    "exasol",
    "flink",
    "greenplum",
    "hive",
    "impala",
    "mariadb",
    "materialize",
    "mysql",
    "oracle",
    "postgres",
    "redshift",
    "snowflake",
    "sparksql",
    "sqlite",
    "starrocks",
    "teradata",
    "trino",
    "tsql",
    "vertica",
    "",
];

const BROKEN_SQL: &str = "SELECT   a FROM b;\nselect from where ((;\n";

const OTHERS: &[(&str, &str)] = &[
    ("a.py", "def  f(:\n"),
    ("a.pyi", "def  f(:\n"),
    ("a.js", "const  b = ;\n"),
    ("a.mjs", "const  b = ;\n"),
    ("a.cjs", "const  b = ;\n"),
    ("a.jsx", "const  b = <c>;\n"),
    ("a.ts", "const  b: = 1;\n"),
    ("a.mts", "const  b: = 1;\n"),
    ("a.cts", "const  b: = 1;\n"),
    ("a.tsx", "const  b = <c>;\n"),
    ("a.json", "{\"a\":  }\n"),
    ("a.jsonc", "{\"a\":  }\n"),
    ("a.json5", "{\"a\":  }\n"),
    ("a.yaml", "a:  [1, 2\nb: 3\n"),
    ("a.toml", "a  = \n"),
    ("a.css", "a{b:c;\n"),
    ("a.scss", "a{b:c;\n"),
    ("a.less", "a{b:c;\n"),
    ("a.graphql", "type  A {\n"),
    ("a.html", "<div><span></div>\n"),
    ("a.vue", "<template><div></template>\n"),
    ("a.svelte", "{#if a}\n"),
    ("b.svelte", "<script>\n  let  a = ;\n</script>\n"),
    ("c.svelte", "<p>{a  +}</p>\n"),
    ("a.astro", "<div>{</div>\n"),
    ("a.mdx", "*  a\n\n<A>\n"),
    ("b.mdx", "*  a\n\n{\n"),
    ("a.go", "package  a\nfunc (\n"),
    ("a.tf", "resource  \"a\" {\n"),
    ("a.tfvars", "a  = [\n"),
    ("a.java", "class  A {\n"),
    ("a.proto", "syntax = \"proto3\";\nmessage  A {\n"),
    ("a.php", "<?php\nfunction  (\n"),
    ("a.rb", "def  a(\n"),
    ("a.dart", "class  A {\n"),
    ("a.kt", "fun  a( {\n"),
    ("a.kts", "fun  a( {\n"),
    ("a.swift", "func  a( {\n"),
    ("a.sh", "if  true; then\n"),
    ("a.sql", BROKEN_SQL),
];

const NAMES_EACH: &str = "more files; `rasp fmt --check --output-format json` names each";

struct Project {
    root: tempfile::TempDir,
    home: tempfile::TempDir,
    files: Vec<(String, String)>,
}

impl Project {
    fn new(files: Vec<(String, String)>, configs: &[(String, String)]) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join(".git")).unwrap();
        for (name, text) in files.iter().chain(configs) {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self {
            root,
            home: tempfile::tempdir().unwrap(),
            files,
        }
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    fn run(&self, args: &[&str], text: Option<&str>) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.home.path())
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        if let Some(text) = text {
            std::io::Write::write_all(&mut stdin, text.as_bytes()).unwrap();
        }
        drop(stdin);
        child.wait_with_output().unwrap()
    }

    fn assert_told(&self, args: &[&str]) {
        let output = self.run(args, None);
        let shown = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {shown}");
        for (name, text) in &self.files {
            assert!(
                shown.contains(name.as_str())
                    || shown.contains(NAMES_EACH) && !args.contains(&"--check"),
                "{args:?} {name}: {shown}"
            );
            let now = std::fs::read_to_string(self.root().join(name)).unwrap();
            assert_eq!(now, *text, "{args:?} {name}");
        }
    }

    fn assert_told_alone(&self) {
        std::thread::scope(|scope| {
            for files in self.files.chunks(self.files.len().div_ceil(4)) {
                drop(scope.spawn(move || {
                    for (name, text) in files {
                        self.assert_one_told(name, text);
                    }
                }));
            }
        });
    }

    fn assert_one_told(&self, name: &str, text: &str) {
        for args in [
            &[name][..],
            &["--stdin-filepath", name],
            &["--check", "--stdin-filepath", name],
        ] {
            let is_stdin = args.contains(&"--stdin-filepath");
            let output = self.run(args, is_stdin.then_some(text));
            let shown = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {shown}");
            assert!(shown.contains(name), "{args:?}: {shown}");
            let printed = String::from_utf8_lossy(&output.stdout);
            assert!(
                !is_stdin || args.contains(&"--check") || printed.is_empty() || printed == text,
                "{args:?}: {printed}"
            );
            let now = std::fs::read_to_string(self.root().join(name)).unwrap();
            assert_eq!(now, text, "{args:?}");
        }
    }
}

fn shown(output: &Output) -> String {
    let text = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .replace("\\\\", "/")
            .replace('\\', "/")
    };
    format!("{}{}", text(&output.stdout), text(&output.stderr))
}

fn is_told_by_every_run(project: &Project) {
    project.assert_told(&["--check", "."]);
    project.assert_told(&["--check", "."]);
    project.assert_told(&["."]);
    project.assert_told(&["."]);
    project.assert_told(&["--no-cache", "."]);
    project.assert_told(&["--check", "--output-format", "json", "."]);
    project.assert_told_alone();
}

#[test]
fn sql_that_cannot_be_parsed_is_told_in_every_dialect() {
    let folder = |dialect: &str| {
        if dialect.is_empty() {
            "none".to_owned()
        } else {
            dialect.to_owned()
        }
    };
    let files = DIALECTS
        .iter()
        .map(|dialect| (format!("{}/a.sql", folder(dialect)), BROKEN_SQL.to_owned()))
        .collect();
    let configs: Vec<_> = DIALECTS
        .iter()
        .filter(|dialect| !dialect.is_empty())
        .map(|dialect| {
            (
                format!("{dialect}/.sqruff"),
                format!("[sqruff]\ndialect = {dialect}\n"),
            )
        })
        .collect();
    is_told_by_every_run(&Project::new(files, &configs));
}

#[test]
fn a_file_that_cannot_be_parsed_is_told_in_every_language() {
    let files = OTHERS
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    is_told_by_every_run(&Project::new(files, &[]));
}
