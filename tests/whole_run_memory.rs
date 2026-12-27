#![cfg(all(unix, feature = "python", feature = "js"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

const SETTLED: Duration = Duration::from_millis(2300);

const TREE: &[(&str, &str)] = &[
    ("work/rasp.toml", "root = true\n"),
    (
        "work/pyproject.toml",
        "[tool.ruff.lint]\nextend-select = [\"I\", \"INP\"]\n",
    ),
    ("work/.gitignore", "ignored/\n"),
    ("work/app/__init__.py", ""),
    ("work/app/clean.py", "x = 1\n"),
    ("work/app/unused.py", "import os\n"),
    ("work/app/ugly.py", "x  = 1\n"),
    (
        "work/app/order.py",
        "import aardvark\n\nimport helper\n\nprint(aardvark, helper)\n",
    ),
    ("work/ignored/notes.txt", "nothing\n"),
    ("work/bom.py", "\u{feff}import os\n"),
    ("work/crlf.py", "import os\r\nx  = 1\r\n"),
    ("work/empty.py", ""),
    ("work/no newline.py", "import os"),
    ("work/folder with space/emoji.py", "x = '\u{1f600}'\n"),
    ("work/nested/ruff.toml", "extend = \"../base.toml\"\n"),
    ("work/base.toml", "line-length = 100\n"),
    (
        "work/nested/long.py",
        "value = call(first_name, second_name, third)\n",
    ),
    ("work/vendor/lib.py", "import os\n"),
    ("work/page.md", "# Page\n\n```python\nx = 1\n```\n"),
    ("work/data.json", "{ \"a\": 1 }\n"),
    ("work/script.js", "export const a = 1;\n"),
    ("outside.py", "x = 1\n"),
    ("home/.gitconfig", ""),
    ("home/.config/git/ignore", ""),
];

struct Place {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let place = Self {
            dir: tempfile::tempdir().unwrap(),
            cache: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(place.at("work")).unwrap();
        git(&place, &["init", "-q"]);
        for (rel, body) in TREE {
            place.write(rel, body);
        }
        std::os::unix::fs::symlink(place.at("outside.py"), place.at("work/linked.py")).unwrap();
        place
    }

    fn at(&self, rel: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(rel)
    }

    fn write(&self, rel: &str, body: &str) {
        let path = self.at(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(self.at("work"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.at("home"))
            .env("TMPDIR", std::env::temp_dir())
            .env("RASP_CACHE_DIR", self.cache.path())
            .env("RASP_TOOLS_DIR", tools_dir())
            .env("NO_COLOR", "1");
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            _ = command.env("LLVM_PROFILE_FILE", profile);
        }
        command
    }

    fn records(&self) -> Vec<(PathBuf, SystemTime)> {
        let folders = std::fs::read_dir(self.cache.path().join("ruff")).into_iter();
        let mut records: Vec<_> = folders
            .flatten()
            .flatten()
            .filter_map(|project| std::fs::read_dir(project.path().join("memory")).ok())
            .flatten()
            .flatten()
            .map(|entry| (entry.path(), entry.metadata().unwrap().modified().unwrap()))
            .collect();
        records.sort();
        records
    }

    fn forget_findings(&self) {
        for project in std::fs::read_dir(self.cache.path().join("ruff"))
            .unwrap()
            .flatten()
        {
            for entry in std::fs::read_dir(project.path()).unwrap().flatten() {
                if entry.path().is_dir() && entry.file_name() != "memory" {
                    std::fs::remove_dir_all(entry.path()).unwrap();
                }
            }
        }
    }

    fn ruff_ran(&self) -> bool {
        std::fs::read_dir(self.cache.path().join("ruff"))
            .unwrap()
            .flatten()
            .flat_map(|project| std::fs::read_dir(project.path()).unwrap().flatten())
            .any(|entry| entry.path().is_dir() && entry.file_name() != "memory")
    }
}

const NEEDS_EVERY_TOOL: &[(&str, &str)] = &[
    ("rasp.toml", "root = true\n"),
    ("page.md", "# Page\n"),
    (
        "src/main/java/com/acme/B.java",
        "package com.acme;\n\nclass B {}\n",
    ),
    (
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo a\n",
    ),
];

fn tools_dir() -> &'static Path {
    static TOOLS: OnceLock<PathBuf> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let tools = std::env::var_os("RASP_TOOLS_DIR").map_or_else(
            || Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole-run-memory-tools"),
            PathBuf::from,
        );
        install(&tools);
        tools
    })
}

fn install(tools: &Path) {
    let project = tempfile::tempdir().unwrap();
    for (rel, body) in NEEDS_EVERY_TOOL {
        let path = project.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    for args in COMMANDS {
        let mut last = None;
        let done = (0..3).any(|_| {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(*args)
                .current_dir(project.path())
                .env("RASP_NO_CACHE", "1")
                .env("RASP_TOOLS_DIR", tools)
                .output()
                .unwrap();
            let done = output.status.success();
            last = Some(output);
            done
        });
        assert!(done, "{args:?}: {last:?}");
    }
}

fn said(output: &Output) -> String {
    let text = |bytes: &[u8]| -> String {
        String::from_utf8_lossy(bytes)
            .lines()
            .filter(|line| !line.contains("debug build"))
            .filter(|line| !line.starts_with("Linted") && !line.starts_with("Checked"))
            .map(|line| match line.rsplit_once(" files, ") {
                Some((counts, _)) if line.contains(" errors, ") => format!("{counts} files\n"),
                _ => format!("{line}\n"),
            })
            .collect()
    };
    format!(
        "{:?}\n{}{}",
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr)
    )
}

const COMMANDS: &[&[&str]] = &[
    &["lint", "--no-fix", "--output-format", "concise"],
    &["fmt", "--check", "-l"],
];

fn every_answer(place: &Place, cached: bool) -> Vec<String> {
    COMMANDS
        .iter()
        .map(|args| {
            let mut command = place.command(args);
            if !cached {
                _ = command.env("RASP_NO_CACHE", "1");
            }
            said(&command.output().unwrap())
        })
        .collect()
}

type Edit = (&'static str, fn(&Place));

fn after_each(edits: &[Edit], changes: bool) {
    std::thread::scope(|scope| {
        for (name, edit) in edits {
            drop(scope.spawn(move || {
                let place = Place::new();
                std::thread::sleep(SETTLED);
                let before = every_answer(&place, true);
                assert_eq!(place.records().len(), COMMANDS.len(), "{name}");
                assert_eq!(before, every_answer(&place, true), "{name}");
                edit(&place);
                let fresh = every_answer(&place, false);
                assert_eq!(before != fresh, changes, "{name}: {before:#?} {fresh:#?}");
                assert_eq!(every_answer(&place, true), fresh, "{name}");
                std::thread::sleep(SETTLED);
                assert_eq!(every_answer(&place, true), fresh, "{name}");
                assert_eq!(every_answer(&place, true), fresh, "{name}");
            }));
        }
    });
}

#[test]
fn a_repeated_run_answers_from_memory() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    let fresh = every_answer(&place, false);
    assert_eq!(place.records().len(), 0);
    let first = every_answer(&place, true);
    assert_eq!(first, fresh);
    let records = place.records();
    assert_eq!(records.len(), COMMANDS.len());
    place.forget_findings();
    assert_eq!(every_answer(&place, true), fresh);
    assert!(!place.ruff_ran());
    assert_eq!(place.records(), records);
}

#[cfg(target_os = "linux")]
#[test]
fn a_run_whose_output_was_lost_is_not_remembered() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    for args in COMMANDS {
        let full = std::fs::File::options()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let status = place.command(args).stdout(full).status().unwrap();
        assert!(!status.success(), "{args:?}");
        assert_eq!(place.records().len(), 0, "{args:?}");
    }
    let fresh = every_answer(&place, false);
    assert_eq!(every_answer(&place, true), fresh);
    assert_eq!(place.records().len(), COMMANDS.len());
}

fn remembers(change: fn(&Place), named: &str) {
    let place = Place::new();
    change(&place);
    std::thread::sleep(SETTLED);
    let fresh = every_answer(&place, false);
    assert!(fresh.concat().contains(named), "{fresh:#?}");
    assert_eq!(every_answer(&place, true), fresh);
    assert_eq!(place.records().len(), COMMANDS.len());
    place.forget_findings();
    assert_eq!(every_answer(&place, true), fresh);
    assert!(!place.ruff_ran());
}

#[test]
fn a_file_with_broken_syntax_fails_every_time() {
    remembers(
        |place| place.write("work/broken.py", "def f(:\n"),
        "broken.py",
    );
}

#[test]
fn a_warning_about_a_comment_is_repeated() {
    remembers(
        |place| place.write("work/noqa.py", "import os  # noqa: some words\n"),
        "Invalid `# noqa` directive on noqa.py:1",
    );
}

#[test]
fn a_warning_about_a_setting_is_repeated() {
    remembers(
        |place| place.write("work/pyproject.toml", "[tool.ruff]\nignore = [\"F401\"]\n"),
        "top-level linter settings are deprecated",
    );
}

#[test]
fn a_regular_expression_is_not_a_variable() {
    remembers(
        |place| {
            place.write(
                "work/pyproject.toml",
                "[tool.ruff.lint]\ndummy-variable-rgx = \"^$|_$x\"\n",
            );
        },
        "F401",
    );
}

#[test]
fn a_project_whose_excludes_let_ruff_into_git_is_remembered() {
    fn with_own_excludes(place: &Place) {
        place.write("work/pyproject.toml", "[tool.ruff]\nexclude = [\"none\"]\n");
    }
    remembers(with_own_excludes, "F401");
    let place = Place::new();
    with_own_excludes(&place);
    std::thread::sleep(SETTLED);
    let before = every_answer(&place, true);
    assert_eq!(every_answer(&place, true), before);
    place.write("work/.git/hooks/inside.py", "import os\nx  = 1\n");
    let after = every_answer(&place, true);
    assert_eq!(after, every_answer(&place, false));
    assert_ne!(after, before);
}

#[test]
fn a_changed_file_is_checked_again() {
    after_each(
        &[
            ("same size and time", |place| {
                let path = place.at("work/app/clean.py");
                let time = std::fs::metadata(&path).unwrap().modified().unwrap();
                std::fs::write(&path, "x =1 \n").unwrap();
                let file = std::fs::File::options().write(true).open(&path).unwrap();
                file.set_modified(time).unwrap();
            }),
            ("added", |place| {
                place.write("work/app/added.py", "import os\nx  = 1\n");
            }),
            ("deleted", |place| {
                std::fs::remove_file(place.at("work/app/unused.py")).unwrap();
            }),
            ("renamed", |place| {
                std::fs::rename(
                    place.at("work/app/unused.py"),
                    place.at("work/app/other name.py"),
                )
                .unwrap();
            }),
            ("behind a link", |place| {
                place.write("outside.py", "import os\nx  = 1\n");
            }),
            ("in a new folder", |place| {
                place.write("work/new/deep/er.py", "import os\nx  = 1\n");
            }),
            ("a page", |place| {
                place.write("work/page.md", "# Page\n\n```python\nx  = 1\n```\n");
            }),
            ("a data file", |place| {
                place.write("work/data.json", "{\"a\":   1}\n");
            }),
            ("a workflow", |place| {
                place.write(
                    "work/.github/workflows/ci.yml",
                    "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ nothing.here }}\n",
                );
            }),
            ("a script", |place| {
                place.write("work/script.js", "debugger\n");
            }),
            ("broken", |place| {
                place.write("work/app/clean.py", "def f(:\n");
            }),
        ],
        true,
    );
}

#[test]
fn a_changed_setting_is_noticed() {
    after_each(
        &[
            ("nested config added", |place| {
                place.write("work/app/ruff.toml", "lint.ignore = [\"F401\"]\n");
            }),
            ("extended config changed", |place| {
                place.write("work/base.toml", "line-length = 20\n");
            }),
            ("root config changed", |place| {
                place.write("work/pyproject.toml", "[tool.ruff]\nline-length = 20\n");
            }),
            ("config gone", |place| {
                std::fs::remove_file(place.at("work/pyproject.toml")).unwrap();
            }),
            ("rasp config changed", |place| {
                place.write(
                    "work/rasp.toml",
                    "root = true\n[files]\nexclude = [\"app/**\"]\n",
                );
            }),
            ("vendored folders checked", |place| {
                place.write("work/rasp.toml", "root = true\n[files]\nvendored = true\n");
            }),
            ("rasp ignore file added", |place| {
                place.write("work/.raspignore", "app/unused.py\napp/ugly.py\n");
            }),
            ("prettier config added", |place| {
                place.write("work/.prettierrc", "{ \"tabWidth\": 8, \"semi\": false }\n");
            }),
            ("prettier ignore file added", |place| {
                place.write("work/.prettierignore", "app\n");
                place.write("work/data.json", "{\"a\":   1}\n");
            }),
        ],
        true,
    );
}

#[test]
fn a_folder_that_is_no_longer_ignored_is_formatted_again() {
    let place = Place::new();
    place.write("work/.prettierignore", "held\n");
    place.write("work/held/deep/data.json", "{\"a\":   1}\n");
    std::thread::sleep(SETTLED);
    let before = every_answer(&place, true);
    assert_eq!(place.records().len(), COMMANDS.len());
    assert_eq!(before, every_answer(&place, true));
    place.write("work/.prettierignore", "else\n");
    let fresh = every_answer(&place, false);
    assert!(fresh.concat().contains("held/deep/data.json"), "{fresh:#?}");
    assert_eq!(every_answer(&place, true), fresh);
}

#[test]
fn a_changed_ignore_rule_is_noticed() {
    after_each(
        &[
            ("ignore file changed", |place| {
                place.write("work/.gitignore", "ignored/\nunused.py\nugly.py\n");
            }),
            ("nested ignore file added", |place| {
                place.write("work/app/.gitignore", "unused.py\nugly.py\n");
            }),
            ("exclude file of git changed", |place| {
                place.write("work/.git/info/exclude", "unused.py\nugly.py\n");
            }),
            ("global ignore file changed", |place| {
                place.write("home/.config/git/ignore", "unused.py\nugly.py\n");
            }),
            ("global ignore file named", |place| {
                place.write("home/names", "unused.py\nugly.py\n");
                let names = place.at("home/names");
                place.write(
                    "home/.gitconfig",
                    &format!("[core]\nexcludesFile = {}\n", names.display()),
                );
            }),
        ],
        true,
    );
}

#[test]
fn a_package_marker_that_is_gone_is_noticed() {
    after_each(
        &[("gone", |place| {
            std::fs::remove_file(place.at("work/app/__init__.py")).unwrap();
        })],
        true,
    );
}

#[test]
fn a_module_deep_in_an_ignored_folder_is_noticed() {
    let place = Place::new();
    place.write("work/.gitignore", "ignored/\n/helper/\n");
    place.write("work/helper/notes.txt", "");
    place.write(
        "work/app/order.py",
        "import aardvark\n\nimport helper.deep\n\nprint(aardvark, helper)\n",
    );
    std::thread::sleep(SETTLED);
    let absent = every_answer(&place, true);
    assert_eq!(place.records().len(), COMMANDS.len());
    assert_eq!(every_answer(&place, true), absent);
    place.write("work/helper/deep.py", "");
    let module = every_answer(&place, true);
    assert_eq!(module, every_answer(&place, false));
    assert_ne!(module, absent);
}

#[test]
fn an_ignored_module_that_appears_is_noticed() {
    let place = Place::new();
    place.write("work/.gitignore", "ignored/\n/helper/\n");
    std::thread::sleep(SETTLED);
    let absent = every_answer(&place, true);
    assert_eq!(every_answer(&place, true), absent);
    place.write("work/helper/notes.txt", "");
    std::thread::sleep(SETTLED);
    let folder = every_answer(&place, true);
    assert_eq!(folder, every_answer(&place, false));
    assert_eq!(folder, every_answer(&place, true));
    place.write("work/helper/__init__.py", "");
    let module = every_answer(&place, true);
    assert_eq!(module, every_answer(&place, false));
    assert_ne!(module, absent);
}

#[test]
fn a_workflow_that_git_ignores_is_noticed() {
    let place = Place::new();
    place.write("work/.gitignore", "ignored/\n.github/\n");
    place.write("work/.github/notes.txt", "");
    std::thread::sleep(SETTLED);
    let before = every_answer(&place, true);
    place.write(
        "work/.github/workflows/ci.yml",
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ nothing.here }}\n",
    );
    let after = every_answer(&place, true);
    assert_eq!(after, every_answer(&place, false));
    assert_ne!(after, before);
}

#[test]
fn what_does_not_matter_changes_nothing() {
    after_each(
        &[
            ("an ignored file", |place| {
                place.write("work/ignored/bad.py", "import os\nx  = 1\n");
            }),
            ("the record is damaged", |place| {
                for (record, _) in place.records() {
                    let mut bytes = std::fs::read(&record).unwrap();
                    let last = bytes.len() - 20;
                    bytes[last] ^= 1;
                    std::fs::write(&record, bytes).unwrap();
                }
            }),
            ("the record is cut short", |place| {
                for (record, _) in place.records() {
                    std::fs::write(&record, "short").unwrap();
                }
            }),
        ],
        false,
    );
}

#[test]
fn a_config_outside_the_project_is_never_trusted() {
    let place = Place::new();
    place.write("base.toml", "line-length = 100\n");
    place.write("work/nested/ruff.toml", "extend = \"../../base.toml\"\n");
    std::thread::sleep(SETTLED);
    let before = every_answer(&place, true);
    assert_eq!(place.records().len(), 0);
    place.write("base.toml", "line-length = 20\n");
    let after = every_answer(&place, true);
    assert_eq!(after, every_answer(&place, false));
    assert_ne!(after, before);
}

#[test]
fn a_file_that_could_not_be_checked_is_named_every_time() {
    let place = Place::new();
    place.write(
        "work/deep.py",
        &format!("x = {}{}\n", "[".repeat(1100), "]".repeat(1100)),
    );
    std::thread::sleep(SETTLED);
    for _ in 0..3 {
        let answers = every_answer(&place, true);
        let format = answers.last().unwrap();
        assert!(format.starts_with("Some(2)"), "{format}");
        assert!(format.contains("deep.py"), "{format}");
        assert_eq!(place.records().len(), 1);
    }
}

#[test]
fn a_variable_that_ruff_reads_is_part_of_the_question() {
    let place = Place::new();
    place.write("other/git/ignore", "unused.py\n");
    std::thread::sleep(SETTLED);
    let run = |moved: bool, cached: bool| {
        let mut command = place.command(COMMANDS[0]);
        if moved {
            _ = command.env("XDG_CONFIG_HOME", place.at("other"));
        }
        if !cached {
            _ = command.env("RASP_NO_CACHE", "1");
        }
        said(&command.output().unwrap())
    };
    let plain = run(false, true);
    assert_eq!(run(false, true), plain);
    assert_eq!(place.records().len(), 1);
    let moved = run(true, true);
    assert_eq!(moved, run(true, false));
    assert_ne!(moved, plain);
    assert_eq!(run(true, true), moved);
    assert_eq!(run(false, true), plain);
}

#[test]
fn a_build_number_is_not_part_of_the_question() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    for number in ["1", "2", "3"] {
        let mut command = place.command(COMMANDS[0]);
        _ = command.env("GITHUB_RUN_ID", number);
        assert_eq!(command.output().unwrap().status.code(), Some(1));
    }
    assert_eq!(place.records().len(), 1);
}

struct Late {
    name: &'static str,
    remembered: bool,
    before: fn(&Place),
    edit: fn(&Place),
}

fn git(place: &Place, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
        .args(args)
        .current_dir(place.at("work"))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", place.at("home"))
        .env("GIT_TEMPLATE_DIR", "")
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
}

fn config(place: &Place, ruff: &str) {
    place.write(
        "work/pyproject.toml",
        &format!("[tool.ruff]\n{ruff}\n[tool.ruff.lint]\nextend-select = [\"I\", \"INP\"]\n"),
    );
}

const LATE: &[Late] = &[
    Late {
        name: "a source folder outside the project that did not exist",
        remembered: true,
        before: |place| config(place, "src = [\"../shared\"]"),
        edit: |place| place.write("shared/helper.py", ""),
    },
    Late {
        name: "a source folder that git ignores and that did not exist",
        remembered: true,
        before: |place| config(place, "src = [\"ignored/lib\"]"),
        edit: |place| place.write("work/ignored/lib/helper.py", ""),
    },
    Late {
        name: "a source folder that a pattern finds",
        remembered: false,
        before: |place| {
            place.write("shared/notes.txt", "");
            config(place, "src = [\"../shared/*\"]");
        },
        edit: |place| place.write("shared/one/helper.py", ""),
    },
    Late {
        name: "a source folder named by the config of rasp",
        remembered: true,
        before: |place| {
            place.write(
                "work/rasp.toml",
                "root = true\n[lint.python]\nsrc = [\"../shared\"]\nlint = { extend-select = [\"I\"] }\n",
            );
            std::fs::remove_file(place.at("work/linked.py")).unwrap();
        },
        edit: |place| place.write("shared/helper.py", ""),
    },
    Late {
        name: "a config of rasp in a folder of the project",
        remembered: true,
        before: |place| place.write("work/app/more.py", "import os\n"),
        edit: |place| {
            place.write(
                "work/app/rasp.toml",
                "[lint.python]\nlint = { ignore = [\"F401\"] }\n",
            );
        },
    },
    Late {
        name: "a config of rasp that is already in a folder of the project",
        remembered: false,
        before: |place| place.write("work/app/rasp.toml", ""),
        edit: |place| {
            place.write(
                "work/app/rasp.toml",
                "[lint.python.lint]\nignore = [\"F401\"]\n",
            );
        },
    },
    Late {
        name: "a config of rasp beside a file that a link leads to",
        remembered: true,
        before: |place| place.write("outside.py", "import os\n"),
        edit: |place| {
            place.write(
                "rasp.toml",
                "[lint.python]\nlint = { ignore = [\"F401\"] }\n",
            );
        },
    },
    Late {
        name: "a build folder that a nested repository starts to track",
        remembered: true,
        before: |place| {
            place.write("work/sub/build/d.json", "{\"a\":1}\n");
            git(place, &["init", "-q", "sub"]);
        },
        edit: |place| git(place, &["-C", "sub", "add", "-f", "build/d.json"]),
    },
    Late {
        name: "a file in an empty folder that only the global ignore file hides",
        remembered: true,
        before: |place| {
            place.write("home/.config/git/ignore", "scratch/\n");
            std::fs::create_dir_all(place.at("work/scratch")).unwrap();
        },
        edit: |place| place.write("work/scratch/d.json", "{\"a\":1}\n"),
    },
    Late {
        name: "an ignore file behind a link that led nowhere",
        remembered: false,
        before: |place| {
            std::os::unix::fs::symlink(place.at("shared.gi"), place.at("work/app/.gitignore"))
                .unwrap();
        },
        edit: |place| place.write("shared.gi", "unused.py\nugly.py\n"),
    },
    Late {
        name: "a config behind a link that led nowhere",
        remembered: false,
        before: |place| {
            place.write("work/ruff.toml", "include = [\"*.py\"]\n");
            std::os::unix::fs::symlink(place.at("shared.toml"), place.at("work/app/ruff.toml"))
                .unwrap();
        },
        edit: |place| place.write("shared.toml", "lint.ignore = [\"F401\"]\n"),
    },
    Late {
        name: "a module behind a link that led nowhere and that git ignores",
        remembered: false,
        before: |place| {
            place.write("work/.gitignore", "ignored/\n/helper\n");
            std::os::unix::fs::symlink(place.at("later"), place.at("work/helper")).unwrap();
        },
        edit: |place| std::fs::create_dir_all(place.at("later")).unwrap(),
    },
    Late {
        name: "a module file behind a link that git ignores",
        remembered: false,
        before: |place| {
            place.write("work/.gitignore", "ignored/\n/helper.py\n");
            std::os::unix::fs::symlink(place.at("later.py"), place.at("work/helper.py")).unwrap();
        },
        edit: |place| place.write("later.py", ""),
    },
    Late {
        name: "a config extended by the settings of a script",
        remembered: false,
        before: |place| {
            place.write("work/pyproject.toml", "[tool.ruff]\npreview = true\n");
            place.write("work/.gitignore", "ignored/\nwide.toml\n");
            place.write("work/wide.toml", "line-length = 88\n");
            place.write(
                "work/tool.py",
                "# /// script\n# dependencies = []\n# [tool.ruff]\n# extend = \"wide.toml\"\n# ///\nx = foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaa\", 1, 2)\n",
            );
        },
        edit: |place| place.write("work/wide.toml", "line-length = 30\n"),
    },
    Late {
        name: "a config extended through links",
        remembered: false,
        before: |place| {
            place.write("work/.gitignore", "ignored/\nswitch\n/now\n");
            place.write("work/one/x.toml", "line-length = 88\n");
            place.write("work/two/x.toml", "lint.ignore = [\"F401\"]\n");
            place.write("work/ruff.toml", "extend = \"now/x.toml\"\n");
            std::fs::create_dir_all(place.at("work/switch")).unwrap();
            std::os::unix::fs::symlink("switch/now", place.at("work/now")).unwrap();
            std::os::unix::fs::symlink("../one", place.at("work/switch/now")).unwrap();
        },
        edit: |place| {
            std::fs::remove_file(place.at("work/switch/now")).unwrap();
            std::os::unix::fs::symlink("../two", place.at("work/switch/now")).unwrap();
        },
    },
    Late {
        name: "a manifest that git ignores next to a tracked build folder",
        remembered: true,
        before: |place| {
            place.write("work/.gitignore", "ignored/\npackage.json\n");
            place.write("work/build/d.json", "{\"a\":1}\n");
            git(place, &["add", "-f", "build/d.json"]);
            place.write("work/package.json", "{ \"main\": \"build/x.js\" }\n");
        },
        edit: |place| place.write("work/package.json", "{}\n"),
    },
    Late {
        name: "a config that extends with an escaped key",
        remembered: false,
        before: |place| {
            place.write("wide.toml", "line-length = 88\n");
            place.write("work/ruff.toml", "\"ext\\u0065nd\" = \"../wide.toml\"\n");
        },
        edit: |place| place.write("wide.toml", "lint.ignore = [\"F401\"]\n"),
    },
    Late {
        name: "a file in an empty folder that only rasp takes back from git",
        remembered: false,
        before: |place| {
            place.write("work/.raspignore", "!ignored/\n!scratch/\n");
            place.write("work/.gitignore", "scratch/\n");
            std::fs::create_dir_all(place.at("work/scratch")).unwrap();
        },
        edit: |place| place.write("work/scratch/d.json", "{\"a\":1}\n"),
    },
    Late {
        name: "a file in an empty folder that a nested repository hides",
        remembered: false,
        before: |place| {
            place.write("work/.gitignore", "ignored/\n!data/\n");
            git(place, &["init", "-q", "sub"]);
            place.write("work/sub/.git/info/exclude", "data/\n");
            std::fs::create_dir_all(place.at("work/sub/data")).unwrap();
        },
        edit: |place| place.write("work/sub/data/d.json", "{\"a\":1}\n"),
    },
    Late {
        name: "a broken config in a folder that only the global ignore file hides",
        remembered: false,
        before: |place| {
            place.write("home/.config/git/ignore", "scratch/\n");
            place.write("work/.raspignore", "nothing\n");
            std::fs::create_dir_all(place.at("work/scratch")).unwrap();
        },
        edit: |place| {
            place.write("work/scratch/a.py", "x = 1\n");
            place.write("work/scratch/ruff.toml", "line-length = \"wide\"\n");
        },
    },
    Late {
        name: "a file in a vendored folder that ruff enters because another is a package",
        remembered: false,
        before: |place| {
            place.write(
                "work/src/main/java/com/acme/external/B.java",
                "package com.acme.external;\n\nclass B {}\n",
            );
            place.write("work/target/external/x.txt", "hi\n");
        },
        edit: |place| place.write("work/target/external/x.py", "import os\nx  = 1\n"),
    },
    Late {
        name: "a module below a link that leads to a file",
        remembered: true,
        before: |place| {
            place.write("work/.gitignore", "ignored/\nhelper/*\n");
            place.write("work/helper/z.txt", "x");
            place.write("x/bar", "x");
            std::os::unix::fs::symlink(place.at("x/bar"), place.at("work/helper/bar")).unwrap();
            place.write("work/app/order.py", "import helper.bar.baz\nimport numpy\n");
        },
        edit: |place| {
            std::fs::remove_file(place.at("x/bar")).unwrap();
            place.write("x/bar/baz.py", "");
        },
    },
    Late {
        name: "a git index that is split in two",
        remembered: false,
        before: |place| {
            place.write("work/build/d.json", "{\"a\":1}\n");
            git(place, &["add", "-f", "build/d.json"]);
            git(place, &["update-index", "--split-index"]);
        },
        edit: |place| {
            for entry in std::fs::read_dir(place.at("work/.git")).unwrap().flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("sharedindex.")
                {
                    std::fs::remove_file(entry.path()).unwrap();
                }
            }
        },
    },
    Late {
        name: "a broken config that only the global ignore file hides in a project with excludes",
        remembered: true,
        before: |place| {
            place.write("home/.config/git/ignore", "scratch/\n");
            place.write(
                "work/rasp.toml",
                "root = true\nfiles.exclude = [\"docs/**\"]\n",
            );
            place.write("work/scratch/ruff.toml", "line-length = 88\n");
            place.write("work/scratch/a.py", "x = 1\n");
        },
        edit: |place| place.write("work/scratch/ruff.toml", "line-length = \"wide\"\n"),
    },
    Late {
        name: "a hook in a nested repository that the excludes do not name",
        remembered: true,
        before: |place| {
            config(place, "exclude = [\"./.git\"]");
            git(place, &["init", "-q", "sub"]);
        },
        edit: |place| place.write("work/sub/.git/hooks/new.py", "import os\n"),
    },
];

#[test]
fn what_appears_late_is_noticed() {
    std::thread::scope(|scope| {
        for late in LATE {
            drop(scope.spawn(move || {
                let place = Place::new();
                (late.before)(&place);
                std::thread::sleep(SETTLED);
                let before = every_answer(&place, true);
                assert_eq!(before, every_answer(&place, true), "{}", late.name);
                let all = place.records().len() == COMMANDS.len();
                assert_eq!(all, late.remembered, "{}", late.name);
                (late.edit)(&place);
                let fresh = every_answer(&place, false);
                assert_ne!(before, fresh, "{}", late.name);
                assert_eq!(every_answer(&place, true), fresh, "{}", late.name);
            }));
        }
    });
}

#[test]
fn a_namespace_package_that_names_a_variable_is_never_trusted() {
    let place = Place::new();
    config(
        &place,
        &["namespace-packages = [\"$", "{PLACE:-nested}\"]"].concat(),
    );
    std::thread::sleep(SETTLED);
    let run = |value: Option<&str>, cached: bool| {
        let mut command = place.command(COMMANDS[0]);
        if let Some(value) = value {
            _ = command.env("PLACE", value);
        }
        if !cached {
            _ = command.env("RASP_NO_CACHE", "1");
        }
        said(&command.output().unwrap())
    };
    let plain = run(None, true);
    assert_eq!(place.records().len(), 0);
    let other = run(Some("folder with space"), true);
    assert_eq!(other, run(Some("folder with space"), false));
    assert_ne!(plain, other);
}

#[test]
fn a_file_that_the_global_ignore_file_hides_does_not_stop_the_memory() {
    let place = Place::new();
    place.write("home/.config/git/ignore", ".DS_Store\n");
    place.write("work/app/.DS_Store", "x");
    std::thread::sleep(SETTLED);
    drop(every_answer(&place, true));
    assert_eq!(place.records().len(), COMMANDS.len());
}

#[test]
fn a_file_that_could_not_be_read_is_asked_again() {
    let place = Place::new();
    let late = place.at("work/app/late.py");
    std::fs::write(place.at("work/app/.late"), "import os\n").unwrap();
    std::os::unix::fs::symlink(place.at("work/app/late.py"), &late).unwrap();
    std::thread::sleep(SETTLED);
    let before = every_answer(&place, true);
    std::fs::remove_file(&late).unwrap();
    std::fs::rename(place.at("work/app/.late"), &late).unwrap();
    let fresh = every_answer(&place, false);
    assert_ne!(before, fresh);
    assert_eq!(every_answer(&place, true), fresh);
}

#[test]
fn quiet_and_forgiving_runs_repeat_their_exit_codes() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    for args in [
        &["lint", "-q"][..],
        &["lint", "--exit-zero"],
        &["lint", "--deny-warnings"],
        &["lint", "--output-format", "github"],
        &["fmt", "--check", "-q"],
        &["fmt", "--check"],
    ] {
        let run = |cached: bool| {
            let mut command = place.command(args);
            _ = command.env("CLICOLOR_FORCE", "1").env_remove("NO_COLOR");
            if !cached {
                _ = command.env("RASP_NO_CACHE", "1");
            }
            let output = command.output().unwrap();
            let text = said(&output);
            let timed = |line: &&str| {
                !["Linted", "Checked", "Scanned"]
                    .iter()
                    .any(|word| line.contains(word))
            };
            text.lines()
                .filter(timed)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let fresh = run(false);
        assert_eq!(run(true), fresh, "{args:?}");
        let count = place.records().len();
        assert_eq!(run(true), fresh, "{args:?}");
        assert_eq!(place.records().len(), count, "{args:?}");
    }
    assert_eq!(place.records().len(), 6);
}

#[test]
fn a_config_that_names_a_variable_is_never_trusted() {
    let place = Place::new();
    place.write(
        "work/pyproject.toml",
        &[
            "[tool.ruff]\nsrc = [\"$",
            "{PLACE:-app}\"]\nlint.extend-select = [\"I\"]\n",
        ]
        .concat(),
    );
    place.write("work/other/helper.py", "");
    std::thread::sleep(SETTLED);
    let run = |value: Option<&str>, cached: bool| {
        let mut command = place.command(COMMANDS[0]);
        if let Some(value) = value {
            _ = command.env("PLACE", value);
        }
        if !cached {
            _ = command.env("RASP_NO_CACHE", "1");
        }
        said(&command.output().unwrap())
    };
    let plain = run(None, true);
    assert_eq!(place.records().len(), 0);
    let other = run(Some("other"), true);
    assert_eq!(other, run(Some("other"), false));
    assert_ne!(plain, other);
}

#[test]
fn a_variable_nobody_reads_does_not_matter() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    for number in 0..3 {
        let mut command = place.command(COMMANDS[0]);
        drop(command.env("WINDOW", number.to_string()).output().unwrap());
    }
    assert_eq!(place.records().len(), 1);
}

#[test]
fn only_a_few_records_are_kept() {
    let place = Place::new();
    std::thread::sleep(SETTLED);
    for number in 0..12 {
        let mut command = place.command(COMMANDS[0]);
        drop(
            command
                .env("RASP_NUMBER", number.to_string())
                .output()
                .unwrap(),
        );
    }
    assert_eq!(place.records().len(), 8);
}

#[test]
fn a_project_reached_through_another_name_keeps_its_answers() {
    let place = Place::new();
    let other = place.at("other name");
    std::os::unix::fs::symlink(place.at("work"), &other).unwrap();
    std::thread::sleep(SETTLED);
    let through = |folder: &Path| {
        let mut command = place.command(COMMANDS[0]);
        said(&command.current_dir(folder).output().unwrap())
    };
    let plain = through(&place.at("work"));
    assert_eq!(through(&other), plain);
    assert_eq!(through(&other), plain);
}

#[test]
fn what_a_run_left_out_is_named_again_from_memory() {
    let place = Place::new();
    place.write("work/a.dart", "void main( ){}\n");
    place.write("work/package-lock.json", "{}\n");
    let programs = place.at("programs");
    std::fs::create_dir_all(&programs).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|path| path.is_file())
        .unwrap();
    std::os::unix::fs::symlink(git, programs.join("git")).unwrap();
    std::thread::sleep(SETTLED);
    let run = |args: &[&str]| {
        let mut command = place.command(args);
        let output = command.env("PATH", &programs).output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        let lines = String::from_utf8(text).unwrap();
        lines
            .lines()
            .filter(|line| !line.contains("debug build"))
            .map(|line| line.rsplit_once(" in ").map_or(line, |(line, _)| line))
            .fold(format!("{:?}\n", output.status.code()), |all, line| {
                all + line + "\n"
            })
    };
    let commands: [&[&str]; 2] = [&["lint", "--no-fix"], &["fmt", "--check"]];
    let first = commands.map(run);
    let [linted, formatted] = &first;
    assert!(linted.starts_with("Some(2)\n"), "{linted}");
    assert!(linted.contains("the Dart SDK is not installed"), "{linted}");
    assert!(formatted.starts_with("Some(1)\n"), "{formatted}");
    assert!(formatted.contains("would reformat a.dart"), "{formatted}");
    assert!(first.concat().contains("1 file skipped"), "{first:#?}");
    assert_eq!(place.records().len(), commands.len());
    place.forget_findings();
    assert_eq!(commands.map(run), first);
    assert!(!place.ruff_ran());
}
