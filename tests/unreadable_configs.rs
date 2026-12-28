#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

type Files = &'static [(&'static str, &'static str)];

struct Case {
    config: &'static str,
    files: Files,
    args: &'static [&'static str],
}

const fn case(config: &'static str, args: &'static [&'static str], files: Files) -> Case {
    Case {
        config,
        files,
        args,
    }
}

const FMT: &[&str] = &["fmt", "--check"];
const LINT: &[&str] = &["lint"];
const DEADCODE: &[&str] = &["deadcode"];

const RUST: (&str, &str) = (
    "Cargo.toml",
    "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
);
const WORKFLOW: (&str, &str) = (
    ".github/workflows/a.yml",
    "on: push\njobs:\n  a:\n    uses: ./.github/workflows/b.yml\n",
);
const STEP: (&str, &str) = (
    ".github/workflows/a.yml",
    "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./act\n        with:\n          b: 1\n",
);
const RUBY: (&str, &str) = ("a.rb", "# frozen_string_literal: true\n\nputs({ a: a })\n");
const NEW_COPS: (&str, &str) = (".rubocop.yml", "AllCops:\n  NewCops: enable\n");
const PACKAGE: (&str, &str) = (
    "package.json",
    "{\"name\":\"a\",\"main\":\"a.js\",\"devDependencies\":{\"x\":\"1\"}}\n",
);

const CASES: &[Case] = &[
    case(
        ".clang-format",
        FMT,
        &[
            (".clang-format", "IndentWidth: 8\n"),
            ("a.c", "int main() {\n        return 0;\n}\n"),
        ],
    ),
    case(
        ".clang-format-ignore",
        FMT,
        &[
            (".clang-format-ignore", "a.c\n"),
            ("a.c", "int   main(){return 0;}\n"),
        ],
    ),
    case(
        ".swift-format",
        FMT,
        &[
            (
                ".swift-format",
                "{\"version\":1,\"indentation\":{\"spaces\":4}}\n",
            ),
            ("a.swift", "func a() {\n    print(1)\n}\n"),
        ],
    ),
    case(
        ".swift-format-ignore",
        FMT,
        &[
            (".swift-format-ignore", "a.swift\n"),
            ("a.swift", "func   a(){print(1)}\n"),
        ],
    ),
    case(
        ".swiftlint.yml",
        LINT,
        &[
            (".swiftlint.yml", "disabled_rules:\n  - force_cast\n"),
            ("a.swift", "let number = text as! String\n"),
        ],
    ),
    case(
        ".swift-version",
        LINT,
        &[
            (".swift-version", "5.9\n"),
            (
                ".swiftlint.yml",
                "only_rules:\n  - shorthand_optional_binding\n",
            ),
            ("a.swift", "if let text = text {\n    print(text)\n}\n"),
        ],
    ),
    case(
        ".rubocop.yml",
        LINT,
        &[
            (".rubocop.yml", "AllCops:\n  DisabledByDefault: true\n"),
            RUBY,
        ],
    ),
    case(
        ".ruby-version",
        LINT,
        &[NEW_COPS, (".ruby-version", "2.7.0\n"), RUBY],
    ),
    case(
        "Gemfile.lock",
        LINT,
        &[
            NEW_COPS,
            ("Gemfile", "source 'https://rubygems.org'\n"),
            ("Gemfile.lock", "GEM\n  specs:\n    rake (13.0.0)\n"),
            RUBY,
        ],
    ),
    case(
        "analysis_options.yaml",
        FMT,
        &[
            ("pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.5.0\n"),
            ("analysis_options.yaml", "formatter:\n  page_width: 40\n"),
            ("a.dart", "void main() {\n  print('a');\n}\n"),
        ],
    ),
    case(
        "Cargo.toml",
        &["fmt", "--check", "src"],
        &[RUST, ("src/main.rs", "fn main() {}\n")],
    ),
    case(
        "rust-toolchain",
        &["fmt", "--check", "src"],
        &[
            RUST,
            ("rust-toolchain", "nightly\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
    ),
    case(
        "rustfmt.toml",
        &["fmt", "--check", "src"],
        &[
            RUST,
            ("rustfmt.toml", "max_width = 60\n"),
            ("src/main.rs", "fn main() {}\n"),
        ],
    ),
    case(
        ".tflint.hcl",
        LINT,
        &[
            (
                ".tflint.hcl",
                "rule \"terraform_unused_declarations\" {\n  enabled = false\n}\n",
            ),
            ("main.tf", "variable \"a\" {\n  type = string\n}\n"),
        ],
    ),
    case(
        ".github/workflows/b.yml",
        &["lint", ".github/workflows/a.yml"],
        &[
            WORKFLOW,
            (
                ".github/workflows/b.yml",
                "on:\n  workflow_call:\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo\n",
            ),
        ],
    ),
    case(
        "act/action.yml",
        &["lint", ".github/workflows/a.yml"],
        &[
            STEP,
            ("act/a.js", "export {};\n"),
            (
                "act/action.yml",
                "name: a\ndescription: a\nruns:\n  using: node20\n  main: a.js\n",
            ),
        ],
    ),
    case(
        ".hadolint.yaml",
        LINT,
        &[
            ("Dockerfile", "FROM debian\nRUN cd /tmp\n"),
            (".hadolint.yaml", "ignored:\n  - DL3003\n  - DL3006\n"),
        ],
    ),
    case(
        "buf.yaml",
        LINT,
        &[
            (
                "buf.yaml",
                "version: v2\nlint:\n  except:\n    - PACKAGE_DEFINED\n",
            ),
            ("a.proto", "syntax = \"proto3\";\nmessage A {}\n"),
        ],
    ),
    case(
        ".sqruff",
        LINT,
        &[
            (".sqruff", "[sqruff]\ndialect = postgres\n"),
            ("a.sql", "SELECT a FROM b;\n"),
        ],
    ),
    case(
        ".oxlintrc.json",
        LINT,
        &[
            (".oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n"),
            ("a.js", "var a = 1;\nconsole.log(a);\n"),
        ],
    ),
    case(
        "oxlint-suppressions.json",
        LINT,
        &[
            (".oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n"),
            (
                "oxlint-suppressions.json",
                "{\"a.js\":{\"eslint(no-var)\":{\"count\":1}}}\n",
            ),
            ("a.js", "var a = 1;\nconsole.log(a);\n"),
        ],
    ),
    case(
        "b/.oxlintrc.json",
        LINT,
        &[
            (".oxlintrc.json", "{}\n"),
            ("b/.oxlintrc.json", "{\"rules\":{\"no-var\":\"error\"}}\n"),
            ("b/a.js", "var a = 1;\nconsole.log(a);\n"),
        ],
    ),
    case(
        "pyproject.toml",
        LINT,
        &[
            ("pyproject.toml", "[tool.ruff.lint]\nignore = [\"F401\"]\n"),
            ("a.py", "import os\n"),
        ],
    ),
    case(
        ".gitignore",
        LINT,
        &[
            (".gitignore", "b.py\n"),
            ("a.py", "print(1)\n"),
            ("b.py", "import os\n"),
        ],
    ),
    case(
        "a/.gitignore",
        &["lint", "a", "b"],
        &[
            ("a/.gitignore", "b.py\nb.js\n"),
            ("a/a.py", "print(1)\n"),
            ("a/b.js", "debugger;\n"),
            ("a/b.py", "import os\n"),
            ("b/a.py", "print(1)\n"),
        ],
    ),
    case(
        "a/.gitignore",
        &["deadcode"],
        &[
            ("package.json", "{\"name\":\"p\",\"main\":\"index.js\"}\n"),
            ("index.js", "console.log(1);\n"),
            ("a/.gitignore", "unused.js\n"),
            ("a/unused.js", "console.log(2);\n"),
        ],
    ),
    case(
        ".raspignore",
        LINT,
        &[
            (".raspignore", "b.py\n"),
            ("a.py", "print(1)\n"),
            ("b.py", "import os\n"),
        ],
    ),
    case(
        "rasp.toml",
        LINT,
        &[
            ("rasp.toml", "[files]\nexclude = [\"b.py\"]\n"),
            ("a.py", "print(1)\n"),
            ("b.py", "import os\n"),
        ],
    ),
    case(
        ".editorconfig",
        FMT,
        &[
            (
                ".editorconfig",
                "[*.js]\nindent_style = space\nindent_size = 4\n",
            ),
            ("a.js", "if (a) {\n    b();\n}\n"),
        ],
    ),
    case(
        ".editorconfig",
        FMT,
        &[
            (".editorconfig", "[*.sh]\nindent_style = space\n"),
            ("a.sh", "if a; then\n        b\nfi\n"),
        ],
    ),
    case(
        "Makefile",
        LINT,
        &[("a.py", "print(1)\n"), ("Makefile", "a:\n\techo $$(b)\n")],
    ),
    case(
        "variables.tf",
        LINT,
        &[
            ("main.tf", "locals {\n  a = 1\n}\n"),
            ("variables.tf", "output \"a\" {\n  value = local.a\n}\n"),
        ],
    ),
    case(
        ".prettierrc",
        FMT,
        &[
            (".prettierrc", "{ \"tabWidth\": 4 }\n"),
            ("a.js", "if (a) {\n    b();\n}\n"),
        ],
    ),
    case(
        ".prettierignore",
        FMT,
        &[(".prettierignore", "a.js\n"), ("a.js", "if (a)  b()\n")],
    ),
    case(
        "mkdocs.yml",
        FMT,
        &[
            ("mkdocs.yml", "docs_dir: pages\n"),
            ("pages/a.md", "!!! note\n\n    text\n"),
        ],
    ),
    case(
        "package.json",
        FMT,
        &[
            (
                "package.json",
                "{ \"dependencies\": { \"astro\": \"^2.0.0\" } }\n",
            ),
            ("a.astro", "<p>a</p>\n"),
        ],
    ),
    case(
        "package.json",
        DEADCODE,
        &[PACKAGE, ("a.js", "export {};\n"), ("b.js", "export {};\n")],
    ),
    case(
        "index.html",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            ("b.js", "export {};\n"),
            ("c.php", "<?php\n"),
            ("index.html", "<script src=\"b.js\"></script>\n"),
        ],
    ),
    case(
        "tsconfig.json",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            ("tsconfig.json", "{\"extends\":\"x\"}\n"),
        ],
    ),
    case(
        "base.json",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            ("tsconfig.json", "{\"extends\":\"./base.json\"}\n"),
            ("base.json", "{}\n"),
        ],
    ),
    case(
        ".github/actions/a/action.yml",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            (
                ".github/actions/a/action.yml",
                "runs:\n  using: composite\n  steps:\n    - run: npx x\n      shell: sh\n",
            ),
        ],
    ),
    case(
        ".github/workflows/a.yml",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            (
                ".github/workflows/a.yml",
                "on: push\njobs:\n  a:\n    runs-on: x\n    steps:\n      - run: npx x\n",
            ),
        ],
    ),
    case(
        ".husky",
        DEADCODE,
        &[
            PACKAGE,
            ("a.js", "export {};\n"),
            (".husky/pre-commit", "npx x\n"),
        ],
    ),
    case(
        "src/main.rs",
        DEADCODE,
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nserde = \"1\"\n",
            ),
            ("src/main.rs", "use serde as _;\n\nfn main() {}\n"),
        ],
    ),
    case(
        "pyproject.toml",
        DEADCODE,
        &[
            (
                "pyproject.toml",
                "[project]\nname = \"a\"\nversion = \"1\"\ndependencies = [\"requests\"]\n",
            ),
            ("a.py", "print(1)\n"),
        ],
    ),
    case(
        "typos.toml",
        &["spell"],
        &[
            ("typos.toml", "[default.extend-words]\nteh = \"teh\"\n"),
            ("a.txt", "teh\n"),
        ],
    ),
    case(
        "package.json",
        LINT,
        &[
            ("package.json", "{\"dependencies\": {\"mysql2\": \"1\"}}\n"),
            ("x/a.sql", "SELECT a DIV 2 AS c FROM t;\n"),
        ],
    ),
    case(
        "a.json",
        LINT,
        &[
            (
                "main.tf",
                "module \"b\" {\n  source = \"./b\"\n  y      = jsondecode(file(\"a.json\"))\n}\n",
            ),
            (
                "b/main.tf",
                "variable \"y\" {\n  type = string\n}\noutput \"y\" {\n  value = var.y\n}\n",
            ),
            ("a.json", "{}\n"),
        ],
    ),
];

struct Project {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Project {
    fn new(files: Files) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let home = tempfile::tempdir().unwrap();
        Self { dir, home }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().canonicalize().unwrap()
    }

    fn run(&self, under: &[String], args: &[&str]) -> Ran {
        Ran::of(&self.command(under, args).output().unwrap())
    }

    fn command(&self, under: &[String], args: &[&str]) -> Command {
        let mut words = under
            .iter()
            .map(String::as_str)
            .chain([env!("CARGO_BIN_EXE_rasp")]);
        let mut command = Command::new(words.next().unwrap());
        _ = command
            .args(words)
            .args(args)
            .current_dir(self.root())
            .env("HOME", self.home.path())
            .env("RUSTUP_HOME", self.home.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("RUSTUP_TOOLCHAIN")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI");
        command
    }
}

#[derive(Debug)]
struct Ran {
    code: Option<i32>,
    text: String,
}

impl Ran {
    fn of(output: &Output) -> Self {
        let text = [&*output.stdout, &*output.stderr]
            .map(String::from_utf8_lossy)
            .concat();
        Self {
            code: output.status.code(),
            text,
        }
    }

    fn lines(&self) -> Vec<&str> {
        let is_timed = |line: &str| line.contains("file") && line.contains(" in ");
        let mut lines: Vec<_> = self
            .text
            .lines()
            .filter(|line| !is_timed(line))
            .filter(|line| !line.starts_with("strace: "))
            .collect();
        lines.sort_unstable();
        lines
    }

    fn assert_names(&self, case: &Case, why: &str) {
        let Case { config, args, .. } = case;
        assert_eq!(
            self.code,
            Some(2),
            "{why}: {config} {args:?}: {}",
            self.text
        );
        let last = config.rsplit('/').next().unwrap();
        assert!(self.text.contains(last), "{why}: {config}: {}", self.text);
    }
}

fn each(check: impl Fn(&Case) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            drop(scope.spawn(|| {
                while let Some(case) = CASES.get(next.fetch_add(1, Ordering::Relaxed)) {
                    check(case);
                }
            }));
        }
    });
}

fn close(path: &Path) -> bool {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::File::open(path).is_err()
}

fn open(path: &Path) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_config_without_read_permission_is_named() {
    each(|case| {
        let project = Project::new(case.files);
        let config = project.root().join(case.config);
        if close(&config) {
            let ran = project.run(&[], case.args);
            open(&config);
            ran.assert_names(case, "no permission");
        }
    });
}

fn failing(config: &Path, error: &str) -> Vec<String> {
    let words = ["strace", "-f", "-qq", "-o", "/dev/null", "-P"];
    let rest = ["-e", "trace=openat", "-e"];
    words
        .map(str::to_owned)
        .into_iter()
        .chain([config.display().to_string()])
        .chain(rest.map(str::to_owned))
        .chain([format!("inject=openat:error={error}")])
        .collect()
}

fn can_inject() -> bool {
    let seen = failing(Path::new("/dev/null"), "EIO");
    cfg!(target_os = "linux")
        && Command::new("strace")
            .args(&seen[1..])
            .args(["cat", "/dev/null"])
            .output()
            .is_ok_and(|output| output.status.code() == Some(1))
}

#[test]
fn a_config_that_fails_to_open_is_named() {
    if !can_inject() {
        return;
    }
    each(|case| {
        let project = Project::new(case.files);
        let under = failing(&project.root().join(case.config), "EIO");
        project
            .run(&under, case.args)
            .assert_names(case, "an I/O error");
    });
}

#[test]
fn a_config_is_waited_for_until_a_file_is_free() {
    if !can_inject() {
        return;
    }
    each(|case| {
        let project = Project::new(case.files);
        let expected = project.run(&[], case.args);
        let under = failing(&project.root().join(case.config), "EMFILE:when=1..2");
        let ran = project.run(&under, case.args);
        assert_eq!(ran.code, expected.code, "{}: {}", case.config, ran.text);
        assert_eq!(ran.lines(), expected.lines(), "{}", case.config);
    });
}

#[test]
fn a_config_that_does_not_exist_is_an_answer() {
    each(|case| {
        let project = Project::new(case.files);
        let config = project.root().join(case.config);
        if config.is_dir() {
            std::fs::remove_dir_all(config).unwrap();
        } else {
            std::fs::remove_file(config).unwrap();
        }
        let ran = project.run(&[], case.args);
        assert!(!ran.text.contains("make it readable"), "{}", ran.text);
    });
}

#[test]
fn a_file_is_not_rewritten_while_its_config_cannot_be_read() {
    for config in [
        ".clang-format",
        ".clang-format-ignore",
        ".swift-format",
        ".swift-format-ignore",
        "analysis_options.yaml",
        "rust-toolchain",
        "rustfmt.toml",
        ".editorconfig",
        ".prettierrc",
    ] {
        let case = CASES.iter().find(|case| case.config == config).unwrap();
        let project = Project::new(case.files);
        let path = project.root().join(config);
        if !close(&path) {
            return;
        }
        let ran = project.run(&[], &["fmt"]);
        open(&path);
        ran.assert_names(case, "no permission");
        for (name, text) in case.files {
            let left = std::fs::read_to_string(project.root().join(name)).unwrap();
            assert_eq!(left, *text, "{config}: {name}: {}", ran.text);
        }
    }
}

#[test]
fn a_file_is_not_changed_while_a_list_that_may_name_it_cannot_be_read() {
    let files = [
        ("b.py", "import os\nx   =  1\n"),
        ("b.js", "debugger;\nvar x   =  1\n"),
        ("b.yaml", "a:   1\n"),
        ("b.md", "*  teh\n"),
        ("b.rb", "x=1\n"),
        ("b.sh", "echo   $1\n"),
        ("b.go", "package a\nfunc  a(){}\n"),
    ];
    let commands: [&[&str]; 4] = [
        &["fmt"],
        &["lint", "--fix"],
        &["check", "--fix"],
        &["spell", "--fix"],
    ];
    for list in [
        ".gitignore",
        ".ignore",
        ".raspignore",
        "a/.gitignore",
        ".git/info/exclude",
    ] {
        for args in commands {
            let project = Project::new(&[PACKAGE]);
            let folder = project.root().join("a");
            for inside in [&folder, &project.root().join(".git/info")] {
                std::fs::create_dir_all(inside).unwrap();
            }
            let path = project.root().join(list);
            std::fs::write(&path, "b.*\n").unwrap();
            for (name, text) in files {
                std::fs::write(folder.join(name), text).unwrap();
            }
            let other = project.root().join("other");
            std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("c.py"), "x   =  1\n").unwrap();
            if !close(&path) {
                return;
            }
            let ran = project.run(&[], args);
            open(&path);
            assert_eq!(ran.code, Some(2), "{list} {args:?}: {}", ran.text);
            for (name, text) in files {
                let left = std::fs::read_to_string(folder.join(name)).unwrap();
                assert_eq!(left, text, "{list} {args:?}: {name}: {}", ran.text);
            }
            if list == "a/.gitignore" && args == ["fmt"] {
                let formatted = std::fs::read_to_string(other.join("c.py")).unwrap();
                assert_eq!(formatted, "x = 1\n", "{}", ran.text);
            }
        }
    }
}

#[test]
fn a_kept_result_does_not_promise_a_change_while_a_list_cannot_be_read() {
    let project = Project::new(&[("a.js", "let  a = 1\n"), (".gitignore", "\n")]);
    let list = project.root().join(".gitignore");
    let check = || {
        let mut command = project.command(&[], FMT);
        Ran::of(&command.env_remove("RASP_NO_CACHE").output().unwrap())
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    let opened = [check(), check()];
    if !close(&list) {
        return;
    }
    let closed = check();
    open(&list);
    for ran in opened.iter().chain([&check()]) {
        assert_eq!(ran.code, Some(1), "{}", ran.text);
        assert!(ran.text.contains("would reformat a.js"), "{}", ran.text);
    }
    assert_eq!(closed.code, Some(2), "{}", closed.text);
    assert!(
        !closed.text.contains("would reformat a.js"),
        "{}",
        closed.text
    );
    assert!(closed.text.contains("not fixed"), "{}", closed.text);
}

#[test]
fn a_query_is_not_changed_while_a_list_that_may_name_it_cannot_be_read() {
    let query = "select a,b from t where a=1 ;\n";
    for list in [".sqruffignore", ".sqlfluffignore"] {
        for args in [&["fmt"][..], &["lint", "--fix"], &["check", "--fix"]] {
            let project = Project::new(&[]);
            let path = project.root().join(list);
            std::fs::write(&path, "a.sql\n").unwrap();
            std::fs::write(project.root().join("a.sql"), query).unwrap();
            std::fs::write(project.root().join("a.py"), "x   =  1\n").unwrap();
            if !close(&path) {
                return;
            }
            let ran = project.run(&[], args);
            open(&path);
            assert_eq!(ran.code, Some(2), "{list} {args:?}: {}", ran.text);
            assert!(ran.text.contains(list), "{list} {args:?}: {}", ran.text);
            let left = std::fs::read_to_string(project.root().join("a.sql")).unwrap();
            assert_eq!(left, query, "{list} {args:?}: {}", ran.text);
            if args == ["fmt"] {
                let formatted = std::fs::read_to_string(project.root().join("a.py")).unwrap();
                assert_eq!(formatted, "x = 1\n", "{}", ran.text);
            }
        }
    }
}

#[test]
fn nothing_is_changed_while_the_config_of_git_cannot_be_read() {
    let project = Project::new(&[("a.py", "x   =  1\n")]);
    let config = project.home.path().join("own");
    std::fs::write(&config, "[core]\nexcludesFile = /nowhere\n").unwrap();
    if !close(&config) {
        return;
    }
    let mut command = project.command(&[], &["fmt"]);
    let ran = Ran::of(&command.env("GIT_CONFIG_GLOBAL", &config).output().unwrap());
    open(&config);
    assert_eq!(ran.code, Some(2), "{}", ran.text);
    let left = std::fs::read_to_string(project.root().join("a.py")).unwrap();
    assert_eq!(left, "x   =  1\n", "{}", ran.text);
}

#[test]
fn a_workflow_outside_of_the_project_is_not_asked_to_be_readable() {
    let away = tempfile::tempdir().unwrap();
    let outside = away.path().canonicalize().unwrap().join("out.yml");
    std::fs::write(&outside, "on: workflow_call\n").unwrap();
    if !close(&outside) {
        return;
    }
    let project = Project::new(&[(".github/workflows/x", "")]);
    let folder = outside.parent().unwrap().file_name().unwrap();
    let text = format!(
        "on: push\njobs:\n  a:\n    uses: ./../{}/out.yml\n",
        folder.to_str().unwrap()
    );
    std::fs::write(project.root().join(".github/workflows/a.yml"), text).unwrap();
    let ran = project.run(&[], LINT);
    open(&outside);
    assert_eq!(ran.code, Some(1), "{}", ran.text);
    assert!(!ran.text.contains("make it readable"), "{}", ran.text);
}

#[test]
fn a_closed_config_behind_a_nearer_one_changes_nothing() {
    for (config, text, file, args) in [
        (
            ".clang-format",
            "BasedOnStyle: LLVM\n",
            ("a.c", "int a;\n"),
            FMT,
        ),
        (
            ".swift-format",
            "{ \"version\": 1 }\n",
            ("a.swift", "let a = 1\n"),
            FMT,
        ),
        (
            ".shellcheckrc",
            "disable=SC1000\n",
            ("a.sh", "#!/bin/sh\necho 1\n"),
            LINT,
        ),
    ] {
        let project = Project::new(&[]);
        let folder = project.root().join("in");
        std::fs::create_dir_all(&folder).unwrap();
        for path in [project.root().join(config), folder.join(config)] {
            std::fs::write(path, text).unwrap();
        }
        std::fs::write(folder.join(file.0), file.1).unwrap();
        let outer = project.root().join(config);
        if !close(&outer) {
            return;
        }
        for cache in ["1", ""] {
            let mut command = project.command(&[], args);
            let command = command.arg("in").env("RASP_NO_CACHE", cache);
            let ran = Ran::of(&command.output().unwrap());
            assert_eq!(ran.code, Some(0), "{config} {cache:?}: {}", ran.text);
        }
        open(&outer);
    }
}

#[test]
fn a_closed_folder_on_the_path_holds_no_program() {
    let project = Project::new(&[
        ("go.mod", "module a\n\ngo 1.21\n"),
        ("a.go", "package a\n"),
        ("a.dart", "void main() {}\n"),
        (
            "Cargo.toml",
            "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", ""),
        (".rubocop.yml", "AllCops:\n  DisabledByDefault: true\n"),
        ("a.rb", "a = 1\n"),
    ]);
    let [open_one, closed] = [(); 2].map(|()| tempfile::tempdir().unwrap());
    if close(closed.path()) {
        let [with, without] = [&closed, &open_one].map(|folder| {
            let mut command = project.command(&[], LINT);
            Ran::of(&command.env("PATH", folder.path()).output().unwrap())
        });
        assert_eq!(with.code, without.code, "{}", with.text);
        assert_eq!(with.lines(), without.lines());
    }
    open(closed.path());
}

#[test]
fn a_closed_folder_that_git_ignores_changes_nothing() {
    let project = Project::new(&[
        (".gitignore", "data/\n"),
        ("data/a.py", "import os\n"),
        PACKAGE,
        ("a.js", "if (a) {\n  b();\n}\n"),
        ("a.py", "import os\n"),
        ("a.c", "int main() { return 0; }\n"),
        ("a.swift", "let number = text as! String\n"),
        ("a.md", "* a\n"),
        ("main.tf", "variable \"a\" {\n  type = string\n}\n"),
        NEW_COPS,
        RUBY,
        RUST,
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let data = project.root().join("data");
    let commands: [&[&str]; 4] = [
        &["lint", "a.js", "a.py", "a.swift", "main.tf", "a.rb"],
        FMT,
        DEADCODE,
        &["spell"],
    ];
    let expected = commands.map(|args| project.run(&[], args));
    if close(&data) {
        for (args, expected) in commands.iter().zip(&expected) {
            let ran = project.run(&[], args);
            assert_eq!(ran.code, expected.code, "{args:?}: {}", ran.text);
            assert_eq!(ran.lines(), expected.lines(), "{args:?}");
        }
    }
    open(&data);
}

#[test]
fn a_home_that_is_closed_holds_no_config() {
    let case = CASES
        .iter()
        .find(|case| case.config == "rasp.toml")
        .unwrap();
    let project = Project::new(case.files);
    if close(project.home.path()) {
        for args in [&["lint"][..], &["fmt", "--check"], &["spell"]] {
            let ran = project.run(&[], args);
            assert_ne!(ran.code, Some(2), "{args:?}: {}", ran.text);
        }
    }
    open(project.home.path());
}
