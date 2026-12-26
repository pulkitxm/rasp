use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Case {
    args: &'static [&'static str],
    name: &'static str,
    twin: &'static str,
    text: &'static str,
}

const CASES: &[Case] = &[
    Case {
        args: &["fmt"],
        name: "a.js",
        twin: "b.mjs",
        text: "\u{feff}const  é = [1,2,  3]\r\nlet  b",
    },
    Case {
        args: &["fmt"],
        name: "a.py",
        twin: "b.py",
        text: "value=[1,2,  3]\n",
    },
    Case {
        args: &["fmt"],
        name: "a.ipynb",
        twin: "b.ipynb",
        text: NOTEBOOK,
    },
    Case {
        args: &["fmt"],
        name: "a.sh",
        twin: "b.sh",
        text: "if true; then\n echo   a\nfi\n",
    },
    Case {
        args: &["check", "--fix"],
        name: "a.txt",
        twin: "b.txt",
        text: "trailing space   \n",
    },
    Case {
        args: &["spell", "--fix"],
        name: "a.md",
        twin: "b.md",
        text: concat!("We recie", "ve the letters that you send to us.\n"),
    },
    Case {
        args: &["lint", "--fix"],
        name: "a.js",
        twin: "b.js",
        text: "\u{feff}export const value = 0XFF;\r\n",
    },
    Case {
        args: &["lint", "--fix"],
        name: "a.py",
        twin: "b.py",
        text: "value = f\"text\"\n",
    },
    Case {
        args: &["lint", "--fix"],
        name: "a.ipynb",
        twin: "b.ipynb",
        text: NOTEBOOK,
    },
    Case {
        args: &["lint", "--fix"],
        name: "pyproject.toml",
        twin: "pyproject.txt",
        text: "[tool.ruff]\npreview = true\nlint.select = [\"RUF\"]\nlint.ignore = [\"RUF100\", \"RUF200\"]\n",
    },
    Case {
        args: &["lint", "--add-noqa"],
        name: "a.py",
        twin: "b.py",
        text: "import os\n",
    },
    Case {
        args: &["lint", "--fix"],
        name: "a.sql",
        twin: "b.sql",
        text: "SELECT 1   ;\n",
    },
];

const NOTEBOOK: &str = r#"{
 "cells": [
  {
   "cell_type": "code",
   "execution_count": null,
   "id": "a",
   "metadata": {},
   "outputs": [],
   "source": [
    "value = f\"text\";  b=1"
   ]
  }
 ],
 "metadata": {
  "language_info": {
   "name": "python"
  }
 },
 "nbformat": 4,
 "nbformat_minor": 5
}
"#;

struct Project {
    dir: tempfile::TempDir,
}

struct Said {
    code: Option<i32>,
    text: String,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = Self { dir };
        fs::create_dir_all(project.root().join(".git")).unwrap();
        project.write(
            ".oxlintrc.json",
            "{ \"rules\": { \"unicorn/number-literal-case\": \"error\" } }\n",
        );
        for (name, text) in files {
            project.write(name, text);
        }
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("a project")
    }

    fn outside(&self) -> PathBuf {
        self.dir.path().join("other/link")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn link(&self, name: &str, to: &Path) {
        let to = self.root().join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::hard_link(self.root().join(name), to).unwrap();
    }

    fn read(&self, name: impl AsRef<Path>) -> String {
        fs::read_to_string(self.root().join(name)).unwrap()
    }

    fn rasp(&self, args: &[&str]) -> Said {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.root())
            .env("RASP_CACHE_DIR", self.dir.path().join("cache"))
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        Said {
            code: output.status.code(),
            text: format!(
                "{args:?}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        }
    }

    fn strays(&self) -> Vec<PathBuf> {
        [self.root(), self.root().join("sub")]
            .iter()
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains(".rasp-"))
            .collect()
    }
}

fn fixed_alone(case: &Case) -> String {
    let project = Project::new(&[(case.name, case.text)]);
    let said = project.rasp(&[case.args, &[case.name]].concat());
    let fixed = project.read(case.name);
    assert_ne!(fixed, case.text, "{}", said.text);
    fixed
}

#[test]
fn every_name_of_a_file_gets_the_fixed_text() {
    for case in CASES {
        let fixed = fixed_alone(case);
        let project = Project::new(&[(case.name, case.text)]);
        project.link(case.name, Path::new("sub/link"));
        project.link(case.name, &project.outside());
        let said = project.rasp(&[case.args, &[case.name]].concat());
        assert_ne!(said.code, Some(2), "{}", said.text);
        for name in [
            Path::new(case.name),
            Path::new("sub/link"),
            &project.outside(),
        ] {
            assert_eq!(project.read(name), fixed, "{}", said.text);
        }
        assert!(project.strays().is_empty(), "{}", said.text);
    }
}

#[test]
fn two_names_in_one_run_are_one_file() {
    for case in CASES {
        let fixed = fixed_alone(case);
        let project = Project::new(&[(case.name, case.text)]);
        project.link(case.name, Path::new(case.twin));
        project.link(case.name, &Path::new("sub").join(case.name));
        for run in ["first", "second"] {
            let said = project.rasp(&[case.args, &["."]].concat());
            assert_ne!(said.code, Some(2), "{run} {}", said.text);
            assert!(!said.text.contains("changed while"), "{run} {}", said.text);
            for name in [case.name, case.twin] {
                assert_eq!(project.read(name), fixed, "{run} {}", said.text);
            }
        }
        assert_eq!(project.strays().first(), None);
    }
}

#[test]
fn many_files_with_two_names_each_are_all_fixed() {
    for case in CASES.iter().filter(|case| case.name.starts_with("a.")) {
        let fixed = fixed_alone(case);
        let extension = case.name.rsplit_once('.').unwrap().1;
        let count = if extension == "sql" { 4 } else { 60 };
        let names: Vec<String> = (0..count).map(|n| format!("in{n}/f.{extension}")).collect();
        let project = Project::new(&[]);
        for name in &names {
            project.write(name, case.text);
            project.link(name, Path::new(&name.replacen("/f", "/twin", 1)));
        }
        let said = project.rasp(&[case.args, &["."]].concat());
        assert_ne!(said.code, Some(2), "{}", said.text);
        for name in &names {
            assert_eq!(project.read(name), fixed, "{name} {}", said.text);
        }
    }
}

#[test]
fn a_file_whose_names_ask_for_different_texts_is_left_alone_and_reported() {
    let wide = "[*]\nindent_style = space\nindent_size = 8\n";
    let single = "[format]\nquote-style = \"single\"\n";
    let quotes = "[lint]\nselect = [\"Q000\"]\n";
    let single_quotes = "[lint]\nselect = [\"Q000\"]\nflake8-quotes.inline-quotes = \"single\"\n";
    let imports = "[lint]\nselect = [\"F401\"]\n";
    let case_of_numbers = "{ \"rules\": { \"unicorn/number-literal-case\": \"off\" } }\n";
    let no_check =
        "[[overrides]]\nfiles = [\"sub/**\"]\nrules = { \"trailing-whitespace\" = \"off\" }\n";
    let own_format = "[fmt.python]\nsingle_quote = true\n";
    let own_rules = "[lint.python]\nselect = [\"E501\"]\n";
    let words = concat!("[type.txt.extend-words]\nrecie", "ve = \"recie", "ve\"\n");
    for (args, name, twin, text, settings) in [
        (
            &["fmt"][..],
            "a.js",
            "sub/a.js",
            "if (a) {\nb()\n}\n",
            &[("sub/.editorconfig", wide)][..],
        ),
        (
            &["fmt"],
            "a.py",
            "sub/a.py",
            "a = \"b\"\n",
            &[("sub/ruff.toml", single)],
        ),
        (
            &["fmt"],
            "a.py",
            "sub/a.py",
            "a = 'b'\n",
            &[("sub/ruff.toml", single)],
        ),
        (
            &["lint", "--fix"],
            "a.py",
            "sub/a.py",
            "x = 'a'\n",
            &[("ruff.toml", quotes), ("sub/ruff.toml", single_quotes)],
        ),
        (
            &["fmt"],
            "a.py",
            "sub/a.py",
            "a = \"b\"\n",
            &[
                ("rasp.toml", "root = true\n"),
                ("sub/rasp.toml", own_format),
            ],
        ),
        (
            &["fmt"],
            "a.py",
            "sub/a.py",
            "a = 'b'\n",
            &[
                ("rasp.toml", "root = true\n"),
                ("sub/rasp.toml", own_format),
            ],
        ),
        (
            &["lint", "--fix"],
            "a.py",
            "sub/a.py",
            "import os\n",
            &[("rasp.toml", "root = true\n"), ("sub/rasp.toml", own_rules)],
        ),
        (
            &["lint", "--fix"],
            "p/__init__.py",
            "p/a.py",
            "import os\nfrom .x import y\n",
            &[("ruff.toml", imports), ("p/x.py", "y = 1\n")],
        ),
        (
            &["lint", "--fix"],
            "a.js",
            "sub/a.js",
            "export const value = 0XFF;\n",
            &[("sub/.oxlintrc.json", case_of_numbers)],
        ),
        (
            &["check", "--fix"],
            "a.txt",
            "sub/a.txt",
            "a \n",
            &[("rasp.toml", no_check)],
        ),
        (
            &["spell", "--fix"],
            "a.md",
            "a.txt",
            concat!("We recie", "ve the letters that you send to us.\n"),
            &[("_typos.toml", words)],
        ),
    ] {
        let project = Project::new(settings);
        project.write(name, text);
        project.link(name, Path::new(twin));
        for run in ["first", "second"] {
            let said = project.rasp(args);
            assert!(
                matches!(said.code, Some(1 | 2)),
                "{run} {:?} {}",
                said.code,
                said.text
            );
            assert!(
                said.text.contains("it is the same file as "),
                "{run} {}",
                said.text
            );
            assert!(!said.text.contains("no problems"), "{run} {}", said.text);
            assert_eq!(project.read(name), text, "{run} {}", said.text);
            assert_eq!(project.read(twin), text, "{run} {}", said.text);
        }
    }
}

#[test]
fn names_in_folders_with_their_own_rasp_toml_agree() {
    for (args, text, fixed) in [
        (&["fmt"][..], "a  = 1\n", "a = 1\n"),
        (&["lint", "--fix"], "import os\n", ""),
    ] {
        let project = Project::new(&[
            ("rasp.toml", "root = true\n"),
            (
                "sub/rasp.toml",
                "[fmt.python]\nsingle_quote = true\n[lint.python]\nselect = [\"F401\"]\n",
            ),
            ("a.py", text),
        ]);
        project.link("a.py", Path::new("sub/a.py"));
        for run in ["first", "second"] {
            let said = project.rasp(args);
            assert_eq!(said.code, Some(0), "{run} {args:?} {}", said.text);
            assert_eq!(project.read("a.py"), fixed, "{run} {}", said.text);
            assert_eq!(project.read("sub/a.py"), fixed, "{run} {}", said.text);
        }
    }
}

#[test]
fn a_shared_python_file_is_told_about_once_and_stops_no_other_file() {
    let long = format!("x = \"{}\"\n", "a".repeat(100));
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("sub/rasp.toml", "[lint.python]\nselect = [\"E501\"]\n"),
        ("a.py", "import os\n"),
        ("sub/other.py", &long),
    ]);
    project.link("a.py", Path::new("sub/a.py"));
    let said = project.rasp(&["lint", "--add-noqa"]);
    assert_ne!(said.code, Some(0), "{}", said.text);
    assert_eq!(project.read("a.py"), "import os\n", "{}", said.text);
    let other = project.read("sub/other.py");
    assert!(other.contains("noqa: E501"), "{other}{}", said.text);
    let count = |text: &str| said.text.matches(text).count();
    assert_eq!(count("Added 1 noqa"), 1, "{}", said.text);
    assert_eq!(count("Failed to add suppression"), 1, "{}", said.text);
    assert_eq!(count("cannot write a.py"), 1, "{}", said.text);
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("sub/rasp.toml", "[fmt.python]\nsingle_quote = true\n"),
        ("a.py", "import (\n"),
    ]);
    project.link("a.py", Path::new("sub/a.py"));
    let said = project.rasp(&["fmt"]);
    let count = said.text.matches("Failed to parse a.py").count();
    assert_eq!(count, 1, "{}", said.text);
}

#[test]
fn a_warning_about_a_shared_python_file_or_its_settings_is_whole_and_told_once() {
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("sub/rasp.toml", "[lint.python]\nignore = [\"ANN101\"]\n"),
        ("a.py", "import os  # noqa: 123x\n"),
        ("b.py", "value = 1  # noqa: 123x\n"),
    ]);
    project.link("a.py", Path::new("sub/a.py"));
    project.link("b.py", Path::new("sub/b.py"));
    let said = project.rasp(&["lint"]);
    for text in [
        "ANN101",
        "directive on a.py",
        "directive on sub/a.py",
        "directive on b.py",
        "directive on sub/b.py",
    ] {
        let count = said.text.replace('\\', "/").matches(text).count();
        assert_eq!(count, 1, "{text}: {}", said.text);
    }
}

#[test]
fn a_shared_page_beside_python_files_brings_no_warning() {
    let project = Project::new(&[
        ("rasp.toml", "root = true\n[rules]\nlinks = \"off\"\n"),
        ("sub/rasp.toml", "[lint.python]\nignore = [\"E501\"]\n"),
        ("a.py", "a = 1\n"),
        ("sub/b.py", "b = 1\n"),
        ("README.md", "# Title\n"),
    ]);
    project.link("README.md", Path::new("sub/README.md"));
    for args in [&["lint"][..], &["lint", "--fix"], &["fmt"]] {
        let said = project.rasp(args);
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert!(!said.text.contains("No Python files"), "{}", said.text);
    }
}

#[test]
fn a_fix_that_only_a_config_file_asks_for_still_reaches_both_names() {
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("ruff.toml", "fix = true\n"),
        ("sub/rasp.toml", "[lint.python]\nignore = [\"F401\"]\n"),
        ("a.py", "import os\n"),
    ]);
    project.link("a.py", Path::new("sub/a.py"));
    let said = project.rasp(&["lint"]);
    assert_eq!(project.read("a.py"), "import os\n", "{}", said.text);
    assert!(
        said.text.contains("it is the same file as "),
        "{}",
        said.text
    );
}

#[test]
fn a_folder_that_forbids_fixes_keeps_a_file_that_another_folder_shares() {
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("ruff.toml", "fix = true\n"),
        ("p/rasp.toml", "[lint.python]\nfix = false\n"),
        ("q/rasp.toml", "[lint.python]\nignore = [\"E501\"]\n"),
        ("p/a.py", "import os\n"),
    ]);
    project.link("p/a.py", Path::new("q/a.py"));
    let said = project.rasp(&["lint", "p", "q"]);
    assert_eq!(project.read("p/a.py"), "import os\n", "{}", said.text);
    assert_eq!(said.code, Some(2), "{}", said.text);
    assert!(
        said.text.contains("it is the same file as "),
        "{}",
        said.text
    );
}

#[test]
fn a_folder_that_fails_keeps_the_report_of_the_others() {
    let project = Project::new(&[
        ("rasp.toml", "root = true\n"),
        ("a/rasp.toml", "[lint.python]\nselect = [\"NO999\"]\n"),
        ("a/x.py", "import os\n"),
        ("b.py", "import os\n"),
    ]);
    for format in ["concise", "rdjson", "sarif"] {
        let said = project.rasp(&["lint", "--output-format", format]);
        assert_eq!(said.code, Some(2), "{}", said.text);
        assert!(said.text.contains("b.py"), "{format}: {}", said.text);
        assert!(said.text.contains("NO999"), "{format}: {}", said.text);
    }
    let said = project.rasp(&["fmt"]);
    assert_eq!(said.code, Some(2), "{}", said.text);
    assert!(
        said.text.contains("could not be formatted"),
        "{}",
        said.text
    );
}

#[test]
fn a_finding_of_a_file_that_is_left_alone_is_still_reported() {
    let off = "{ \"rules\": { \"unicorn/number-literal-case\": \"off\" } }\n";
    let project = Project::new(&[
        ("a.js", "export const value = 0XFF;\n"),
        ("sub/.oxlintrc.json", off),
    ]);
    project.link("a.js", Path::new("sub/a.js"));
    let said = project.rasp(&["lint", "--fix"]);
    assert!(said.text.contains("number-literal-case"), "{}", said.text);
}

#[test]
fn a_name_that_the_command_never_looks_at_has_no_say() {
    let excluded =
        "[lint]\nselect = [\"F401\"]\nexclude = [\"b.py\"]\n[format]\nexclude = [\"b.py\"]\n";
    for (args, name, twin, text, fixed) in [
        (
            &["check", "--fix"][..],
            "a.txt",
            "node_modules/a.txt",
            "a \n",
            "a\n",
        ),
        (&["fmt"], "a.js", "a.min.js", "a( )\n", "a();\n"),
        (&["fmt"], "a.js", "sub/a.js", "a( )\n", "a();\n"),
        (&["fmt"], "a.py", "b.py", "a  = 1\n", "a = 1\n"),
        (
            &["spell", "--fix"],
            "a.md",
            "b.md",
            concat!("We recie", "ve the letters that you send to us.\n"),
            "We receive the letters that you send to us.\n",
        ),
        (&["lint", "--fix"], "a.py", "b.py", "import os\n", ""),
    ] {
        let project = Project::new(&[
            ("ruff.toml", excluded),
            (".oxfmtrc.json", "{ \"ignorePatterns\": [\"sub/**\"] }\n"),
            ("_typos.toml", "[files]\nextend-exclude = [\"b.md\"]\n"),
            (name, text),
        ]);
        project.link(name, Path::new(twin));
        let said = project.rasp(args);
        assert_eq!(said.code, Some(0), "{args:?} {}", said.text);
        assert_eq!(project.read(name), fixed, "{args:?} {}", said.text);
        assert_eq!(project.read(twin), fixed, "{args:?} {}", said.text);
    }
}

#[test]
fn an_export_used_through_one_name_of_a_file_is_kept() {
    let source = "export const used = 1;\nexport const other = 2;\nconsole.log(other);\n";
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"index.js\" }\n",
        ),
        (
            "index.js",
            "import { used } from './a.js';\nimport { other } from './b.js';\nimport { own } from './own.js';\nconsole.log(used, other, own);\n",
        ),
        ("a.js", source),
        (
            "own.js",
            "export const own = 1;\nexport const unused = 2;\n",
        ),
    ]);
    project.link("a.js", Path::new("b.js"));
    let found = project.rasp(&["deadcode"]);
    assert!(found.text.contains("used"), "{}", found.text);
    for run in ["first", "second"] {
        let said = project.rasp(&["deadcode", "--fix"]);
        assert_eq!(said.code, Some(2), "{run} {}", said.text);
        assert!(
            said.text.contains("it is the same file as "),
            "{run} {}",
            said.text
        );
        for name in ["a.js", "b.js"] {
            assert!(said.text.contains(name), "{run} {}", said.text);
            assert_eq!(project.read(name), source, "{run} {}", said.text);
        }
        assert!(!project.read("own.js").contains("export const unused"));
    }
}

#[test]
fn a_dependency_used_through_one_name_of_a_manifest_is_kept() {
    let manifest = "{\n  \"name\": \"x\",\n  \"main\": \"i.js\",\n  \"dependencies\": { \"left-pad\": \"1\", \"lodash\": \"1\" }\n}\n";
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"r\", \"private\": true, \"workspaces\": [\"packages/*\"] }\n",
        ),
        ("packages/a/package.json", manifest),
        ("packages/a/i.js", "import 'lodash';\n"),
        ("packages/b/i.js", "import 'left-pad';\n"),
        (
            "node_modules/lodash/package.json",
            "{ \"name\": \"lodash\" }\n",
        ),
        (
            "node_modules/left-pad/package.json",
            "{ \"name\": \"left-pad\" }\n",
        ),
    ]);
    project.link(
        "packages/a/package.json",
        Path::new("packages/b/package.json"),
    );
    for run in ["first", "second"] {
        let said = project.rasp(&["deadcode", "--fix"]);
        assert_eq!(said.code, Some(2), "{run} {}", said.text);
        assert_eq!(
            project.read("packages/a/package.json"),
            manifest,
            "{run} {}",
            said.text
        );
    }
}

#[test]
fn projects_of_one_run_that_share_a_file_keep_what_each_uses() {
    let manifest = "{\n  \"name\": \"x\",\n  \"main\": \"i.js\",\n  \"dependencies\": { \"left-pad\": \"1\", \"lodash\": \"1\" }\n}\n";
    let exports = "export const one = 1;\nexport const two = 2;\nconsole.log(one, two);\n";
    let cargo = "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nlog = \"0.4\"\nserde = \"1\"\n";
    let main = "{ \"name\": \"x\", \"main\": \"i.js\" }\n";
    for (shared, text, files) in [
        (
            "package.json",
            manifest,
            &[
                ("p1/i.js", "import 'lodash';\n"),
                ("p2/i.js", "import 'left-pad';\n"),
                (
                    "p1/node_modules/left-pad/package.json",
                    "{ \"name\": \"left-pad\" }\n",
                ),
                (
                    "p2/node_modules/lodash/package.json",
                    "{ \"name\": \"lodash\" }\n",
                ),
            ][..],
        ),
        (
            "a.js",
            exports,
            &[
                ("p1/package.json", main),
                ("p2/package.json", main),
                (
                    "p1/i.js",
                    "import { one } from './a.js';\nconsole.log(one);\n",
                ),
                (
                    "p2/i.js",
                    "import { two } from './a.js';\nconsole.log(two);\n",
                ),
            ],
        ),
        (
            "Cargo.toml",
            cargo,
            &[
                ("p1/src/lib.rs", "pub fn a() { log::info!(\"a\"); }\n"),
                ("p2/src/lib.rs", "pub use serde::Serialize;\n"),
            ],
        ),
    ] {
        let project = Project::new(files);
        let (here, there) = (format!("p1/{shared}"), format!("p2/{shared}"));
        project.write(&here, text);
        project.link(&here, Path::new(&there));
        for run in ["first", "second"] {
            let said = project.rasp(&["deadcode", "--fix"]);
            assert_eq!(said.code, Some(2), "{shared} {run} {}", said.text);
            assert_eq!(project.read(&here), text, "{shared} {run} {}", said.text);
        }
    }
}

#[cfg(unix)]
#[test]
fn an_output_from_the_cache_is_not_written_into_the_file_it_was_linked_to() {
    let project = Project::new(&[
        ("store/one.js", "one\n"),
        ("store/two.js", "two\n"),
        ("version", "one"),
        (
            "rasp.toml",
            "[tasks.build]\nrun = \"mkdir -p dist && ln -f store/$(cat version).js dist/lib.js\"\ninputs = [\"version\"]\noutputs = [\"dist/**\"]\n[pipelines.ci]\ntasks = [\"build\"]\n",
        ),
    ]);
    for version in ["one", "two", "one"] {
        project.write("version", version);
        let said = project.rasp(&["run"]);
        assert_eq!(said.code, Some(0), "{}", said.text);
        assert_eq!(
            project.read("dist/lib.js"),
            format!("{version}\n"),
            "{}",
            said.text
        );
    }
    assert_eq!(project.read("store/one.js"), "one\n");
    assert_eq!(project.read("store/two.js"), "two\n");
}

#[test]
fn a_read_only_file_is_named_and_unchanged() {
    for (case, is_linked) in CASES.iter().flat_map(|case| [(case, false), (case, true)]) {
        let project = Project::new(&[(case.name, case.text)]);
        if case.name != "pyproject.toml" {
            project.write("ruff.toml", "lint.select = [\"F\"]\n");
        }
        if is_linked {
            project.link(case.name, Path::new("link"));
        }
        let path = project.root().join(case.name);
        let writable = fs::metadata(&path).unwrap().permissions();
        let mut permissions = writable.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        if fs::OpenOptions::new().write(true).open(&path).is_ok() {
            return;
        }
        let said = project.rasp(&[case.args, &[case.name]].concat());
        let after = project.read(case.name);
        fs::set_permissions(&path, writable).unwrap();
        assert_eq!(after, case.text, "{}", said.text);
        assert!(matches!(said.code, Some(1 | 2)), "{}", said.text);
        assert!(said.text.contains(case.name), "{}", said.text);
        assert!(!said.text.contains("no problems"), "{}", said.text);
    }
}

#[test]
fn ranges_found_in_the_old_text_are_not_applied_to_the_new_text_of_another_name() {
    let source = "export const used = 1;\nexport const unused = 2;\nexport const other = 3;\nconsole.log(unused, other);\n";
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"index.js\" }\n",
        ),
        (
            "index.js",
            "import { used } from './a.js';\nimport { used as b } from './b.js';\nconsole.log(used, b);\n",
        ),
        ("a.js", source),
    ]);
    project.link("a.js", Path::new("b.js"));
    let said = project.rasp(&["deadcode", "--fix"]);
    let expected = "export const used = 1;\nconst unused = 2;\nconst other = 3;\nconsole.log(unused, other);\n";
    assert_eq!(project.read("a.js"), expected, "{}", said.text);
    assert_eq!(project.read("b.js"), expected, "{}", said.text);
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink};

    use super::{CASES, Path, Project, fixed_alone, fs};

    #[test]
    fn the_inode_the_mode_and_symlinks_are_kept() {
        for case in CASES {
            let fixed = fixed_alone(case);
            let project = Project::new(&[(case.name, case.text)]);
            project.link(case.name, Path::new("link"));
            let path = project.root().join(case.name);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
            let real = project.root().join("sub").join(case.name);
            fs::create_dir_all(real.parent().unwrap()).unwrap();
            fs::rename(&path, &real).unwrap();
            symlink(&real, &path).unwrap();
            let before = fs::metadata(&path).unwrap();
            let said = project.rasp(&[case.args, &[case.name]].concat());
            let after = fs::metadata(&path).unwrap();
            assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
            assert_eq!(
                (after.ino(), after.nlink(), after.mode()),
                (before.ino(), 2, before.mode()),
                "{}",
                said.text
            );
            assert_eq!(project.read("link"), fixed, "{}", said.text);
        }
    }

    #[test]
    fn a_file_with_links_saved_while_it_was_being_formatted_is_left_alone() {
        let project = Project::new(&[("A.java", "class  A {}\n")]);
        project.link("A.java", Path::new("link"));
        let formatter = project.dir.path().join("google-java-format");
        fs::write(
            &formatter,
            format!(
                "#!/bin/sh\nprintf 'class  A {{}}\\nclass Saved {{}}\\n' > '{}'\nfor file; do :; done\necho 'class A {{}}' > \"$file\"\n",
                project.root().join("link").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&formatter, fs::Permissions::from_mode(0o755)).unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .current_dir(project.root())
            .env("RASP_GOOGLE_JAVA_FORMAT", formatter)
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let said =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains("A.java"), "{said}");
        assert!(
            said.contains("the file changed while rasp was running"),
            "{said}"
        );
        for name in ["A.java", "link"] {
            assert_eq!(project.read(name), "class  A {}\nclass Saved {}\n");
        }
    }
}

#[test]
fn a_deeply_nested_file_with_two_names_is_formatted() {
    let nested = format!("{}a{{b:c}}{}", "a{\n".repeat(900), "}\n".repeat(900));
    let project = Project::new(&[("a.css", &nested)]);
    project.link("a.css", Path::new("b.css"));
    let said = project.rasp(&["fmt"]);
    assert_eq!(said.code, Some(0), "{}", said.text);
    assert_ne!(project.read("a.css"), nested, "{}", said.text);
    assert_eq!(project.read("a.css"), project.read("b.css"));
}

#[test]
fn config_files_with_two_names_stay_one_file() {
    let project = Project::new(&[
        (
            "package.json",
            "\u{feff}{\n  \"name\": \"app\",\n  \"eslintConfig\": { \"rules\": { \"eqeqeq\": \"error\" } }\n}\n",
        ),
        (".gitignore", "\u{feff}node_modules"),
    ]);
    fs::remove_file(project.root().join(".oxlintrc.json")).unwrap();
    let created = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(project.root())
        .status()
        .unwrap();
    assert!(created.success());
    for name in ["package.json", ".gitignore"] {
        project.link(name, &project.outside().join(name));
    }
    for args in [
        &["config", "migrate", "--remove-sources"][..],
        &["init", "--ci", "github"],
    ] {
        let said = project.rasp(args);
        assert_eq!(said.code, Some(0), "{}", said.text);
    }
    assert!(!project.read("package.json").contains("eslintConfig"));
    assert_eq!(
        project.read(".gitignore"),
        "\u{feff}node_modules\n.rasp/cache/\n"
    );
    for name in ["package.json", ".gitignore"] {
        assert_eq!(
            project.read(name),
            project.read(project.outside().join(name))
        );
    }
}

#[test]
fn a_kept_copy_of_an_old_text_is_not_a_file_of_the_project() {
    let project = Project::new(&[("a.txt", "a\n"), (".rasp-x1y2z3.tmp", "old text   \n")]);
    let said = project.rasp(&["check", "--fix"]);
    assert_eq!(said.code, Some(0), "{}", said.text);
    assert_eq!(project.read(".rasp-x1y2z3.tmp"), "old text   \n");
}

#[test]
fn every_later_run_names_a_kept_copy_of_an_old_text() {
    let kept = "src/.rasp-gyIYoL-copy_of_b.css.old";
    for sources in [
        &[("src/a.py", "x = 1\n")][..],
        &[("src/a.js", "export const x = 1;\n")],
        &[("src/a.md", "text\n")],
    ] {
        let project = Project::new(&[]);
        for (path, text) in sources.iter().chain(&[(kept, "old\n")]) {
            let path = project.root().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        for command in ["lint", "check", "fmt", "lint"] {
            let said = project.rasp(&[command]);
            assert_eq!(said.code, Some(0), "{command}: {}", said.text);
            assert_eq!(
                said.text.matches("copy_of_b.css.old").count(),
                1,
                "{command}: {}",
                said.text
            );
        }
        assert_eq!(project.read(kept), "old\n");
    }
}

#[test]
fn a_gitignore_that_is_not_utf8_is_not_replaced() {
    let project = Project::new(&[]);
    let gitignore = project.root().join(".gitignore");
    fs::write(&gitignore, b"\xe9\n").unwrap();
    let said = project.rasp(&["init", "--ci", "github"]);
    assert_eq!(fs::read(&gitignore).unwrap(), b"\xe9\n", "{}", said.text);
    assert_ne!(said.code, Some(0), "{}", said.text);
    assert!(said.text.contains(".gitignore"), "{}", said.text);
}

#[test]
fn an_unused_directive_is_removed_once_from_a_file_with_two_names() {
    let project = Project::new(&[(
        "a.js",
        "// eslint-disable-next-line no-debugger\nexport const a = 1;\n",
    )]);
    project.link("a.js", &project.root().join("b.js"));
    let args = [
        "lint",
        "--fix-suggestions",
        "--report-unused-disable-directives",
    ];
    let said = project.rasp(&args);
    assert_eq!(said.code, Some(0), "{}", said.text);
    assert!(!said.text.contains("Unused"), "{}", said.text);
    assert!(!project.read("a.js").contains("eslint-disable"));
    assert_eq!(project.read("a.js"), project.read("b.js"));
}

#[test]
fn every_file_that_could_not_be_written_is_named() {
    let page = "<template><p>Hello there</p></template>\n";
    let project = Project::new(&[
        ("messages/en.json", "{}\n"),
        ("src/A.tsx", page),
        ("src/B.tsx", page),
        ("src/C.vue", page),
    ]);
    for name in ["A", "B"] {
        project.link(
            &format!("src/{name}.tsx"),
            Path::new(&format!("src/{name}.vue")),
        );
    }
    let said = project.rasp(&["i18n", "extract", "--write"]);
    assert_eq!(said.code, Some(2), "{}", said.text);
    for name in ["A.tsx", "A.vue", "B.tsx", "B.vue"] {
        assert!(
            said.text.lines().any(|line| {
                line.contains("cannot write ") && line.replace('\\', "/").contains(name)
            }),
            "{name}: {}",
            said.text
        );
        assert_eq!(project.read(format!("src/{name}")), page, "{}", said.text);
    }
    assert_ne!(project.read("src/C.vue"), page, "{}", said.text);
    assert!(
        said.text.contains("1 other file rewritten"),
        "{}",
        said.text
    );
}

#[test]
fn fix_only_names_the_file_it_could_not_write() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("sub/ruff.toml", "lint.ignore = [\"F401\"]\n"),
    ]);
    project.link("a.py", Path::new("sub/b.py"));
    let said = project.rasp(&["lint", "--fix-only"]);
    assert_eq!(said.code, Some(2), "{}", said.text);
    assert!(said.text.contains("a.py: it is the same"), "{}", said.text);
}

#[test]
fn a_name_that_deadcode_removes_has_no_say() {
    let project = Project::new(&[
        (
            "package.json",
            "{ \"name\": \"a\", \"main\": \"index.js\" }\n",
        ),
        ("index.js", "import { a } from './a.js';\nconsole.log(a);\n"),
        ("a.js", "export const a = 1;\nexport const b = 2;\n"),
    ]);
    project.link("a.js", Path::new("a2.js"));
    let said = project.rasp(&["deadcode", "--fix", "--allow-remove-files"]);
    assert_eq!(said.code, Some(0), "{}", said.text);
    assert!(!project.root().join("a2.js").exists(), "{}", said.text);
    assert!(
        !project.read("a.js").contains("export const b"),
        "{}",
        said.text
    );
}
