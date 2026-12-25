#![cfg(debug_assertions)]

use std::fs;
use std::path::Path;
use std::process::Command;

use pause::said;

#[path = "support/pause.rs"]
mod pause;

struct Case {
    args: &'static [&'static str],
    files: &'static [(&'static str, &'static str)],
    target: &'static str,
}

const UNUSED: &[(&str, &str)] = &[
    (
        "package.json",
        "{ \"name\": \"shop\", \"version\": \"1.0.0\", \"main\": \"index.js\" }\n",
    ),
    ("index.js", "import { a } from './b.js';\nconsole.log(a);\n"),
    (
        "b.js",
        "export const a = 1;\nexport const unused = 2;\nconsole.log(unused);\n",
    ),
];

const CASES: [Case; 9] = [
    Case {
        args: &["deadcode", "--fix"],
        files: UNUSED,
        target: "b.js",
    },
    Case {
        args: &["deadcode", "--fix"],
        files: &[
            (
                "package.json",
                "{ \"name\": \"shop\", \"version\": \"1.0.0\", \"main\": \"index.js\", \"dependencies\": { \"left-pad\": \"1.0.0\" } }\n",
            ),
            ("index.js", "console.log(1);\n"),
            (
                "node_modules/left-pad/package.json",
                "{ \"name\": \"left-pad\", \"version\": \"1.0.0\" }\n",
            ),
        ],
        target: "package.json",
    },
    Case {
        args: &["i18n", "extract", "--write"],
        files: &[
            ("messages/en.json", "{\n  \"save\": \"Save\"\n}\n"),
            ("messages/de.json", "{\n  \"save\": \"Speichern\"\n}\n"),
            (
                "src/Form.tsx",
                "export function Form() {\n  return <h1>Welcome back!</h1>;\n}\n",
            ),
        ],
        target: "messages/en.json",
    },
    Case {
        args: &["hooks", "migrate"],
        files: &[
            ("rasp.toml", "preset = \"strict\"\n"),
            (
                "lefthook.yml",
                "pre-push:\n  jobs:\n    - name: test\n      run: cargo test\n",
            ),
        ],
        target: "rasp.toml",
    },
    Case {
        args: &["config", "migrate", "--remove-sources"],
        files: &[(
            "pyproject.toml",
            "[project]\nname = \"a\"\nversion = \"1\"\n\n[tool.black]\nline-length = 100\n",
        )],
        target: "pyproject.toml",
    },
    Case {
        args: &["init", "--agents"],
        files: &[(".mcp.json", "{ \"mcpServers\": {} }\n")],
        target: ".mcp.json",
    },
    Case {
        args: &["new", "package", "docs", "--dir", "tools/docs"],
        files: &[
            ("package.json", "{ \"name\": \"root\" }\n"),
            ("pnpm-workspace.yaml", "packages:\n  - \"apps/*\"\n"),
            ("apps/web/package.json", "{ \"name\": \"web\" }\n"),
        ],
        target: "pnpm-workspace.yaml",
    },
    Case {
        args: &["i18n", "merge", "messages/en"],
        files: &[
            (
                "messages/en.json",
                "{\n  \"a\": {\n    \"b\": \"old\"\n  }\n}\n",
            ),
            ("messages/en/a.json", "{\n  \"b\": \"new\"\n}\n"),
        ],
        target: "messages/en.json",
    },
    Case {
        args: &["i18n", "split", "messages/en.json"],
        files: &[
            (
                "messages/en.json",
                "{\n  \"a\": {\n    \"b\": \"new\"\n  }\n}\n",
            ),
            ("messages/en/a.json", "{\n  \"b\": \"old\"\n}\n"),
        ],
        target: "messages/en/a.json",
    },
];

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let made = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .status()
        .unwrap();
    assert!(made.success());
    write(dir.path(), files);
    dir
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

const SUPPRESSIONS: Case = Case {
    args: &["lint", "--suppress-all"],
    files: &[
        (
            ".oxlintrc.json",
            "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
        ),
        ("a.js", "debugger;\n"),
        ("oxlint-suppressions.json", "{}\n"),
    ],
    target: "oxlint-suppressions.json",
};

#[test]
fn an_edit_right_before_the_swap_survives_every_command_that_changes_a_project() {
    for case in CASES.iter().chain([&SUPPRESSIONS]) {
        let dir = project(case.files);
        let path = dir.path().join(case.target);
        let edit = "an edit of the user\n";
        let output = pause::rasp(
            dir.path(),
            case.args,
            Some(&|| fs::write(&path, edit).unwrap()),
        );
        let said = format!("{:?} {}: {}", case.args, case.target, said(&output));
        assert_eq!(fs::read_to_string(&path).unwrap(), edit, "{said}");
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("changed while"), "{said}");
        let name = path.file_name().unwrap().to_str().unwrap();
        assert!(said.contains(name), "{said}");
    }
}

const DEAD: &[(&str, &str)] = &[
    (
        "package.json",
        "{ \"name\": \"shop\", \"version\": \"1.0.0\", \"main\": \"index.js\" }\n",
    ),
    ("index.js", "console.log(1);\n"),
    ("dead.js", "console.log(2);\n"),
];

const REMOVALS: [Case; 4] = [
    Case {
        args: &["deadcode", "--fix", "--allow-remove-files"],
        files: DEAD,
        target: "dead.js",
    },
    Case {
        args: &["hooks", "migrate", "--remove-sources"],
        files: &[
            ("rasp.toml", "preset = \"strict\"\n"),
            (
                "lefthook.yml",
                "pre-push:\n  jobs:\n    - name: test\n      run: cargo test\n",
            ),
        ],
        target: "lefthook.yml",
    },
    Case {
        args: &["config", "migrate", "--remove-sources"],
        files: &[
            (
                ".eslintrc.json",
                "{ \"rules\": { \"no-debugger\": \"error\" } }\n",
            ),
            (".oxlintrc.json", "{}\n"),
        ],
        target: ".eslintrc.json",
    },
    Case {
        args: &["i18n", "split", "messages/en.json", "--remove"],
        files: &[
            (
                "messages/en.json",
                "{\n  \"a\": {\n    \"b\": \"c\"\n  }\n}\n",
            ),
            ("src/a.ts", "t('a.b');\n"),
        ],
        target: "messages/en.json",
    },
];

#[test]
fn an_edited_file_is_never_removed() {
    for case in &REMOVALS {
        let dir = project(case.files);
        let path = dir.path().join(case.target);
        let edit = fs::read_to_string(&path)
            .unwrap()
            .replace("cargo test", "cargo test --all")
            .replace("error", "warn")
            .replace("\"c\"", "\"d\"")
            .replace("log(2)", "log(3)");
        let output = pause::rasp(
            dir.path(),
            case.args,
            Some(&|| fs::write(&path, &edit).unwrap()),
        );
        let said = format!("{:?}: {}", case.args, said(&output));
        assert_eq!(
            fs::read_to_string(&path).unwrap_or_default(),
            edit,
            "{said}"
        );
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("changed while"), "{said}");
    }
}

#[test]
fn a_file_that_nobody_edits_is_removed() {
    for case in &REMOVALS {
        let dir = project(case.files);
        let output = pause::rasp(dir.path(), case.args, None);
        let said = format!("{:?}: {}", case.args, said(&output));
        assert!(!dir.path().join(case.target).exists(), "{said}");
        assert!(output.status.success(), "{said}");
    }
}

#[test]
fn an_edit_that_does_not_change_the_hooks_keeps_the_old_files() {
    let dir = project(&[
        ("rasp.toml", "preset = \"strict\"\n"),
        (".husky/pre-commit", ". ./.husky/common.sh\ncargo test\n"),
        (".husky/common.sh", "set -e\n"),
    ]);
    let helper = dir.path().join(".husky/common.sh");
    let output = pause::rasp(
        dir.path(),
        &["hooks", "migrate", "--remove-sources"],
        Some(&|| fs::write(&helper, "set -eu\n").unwrap()),
    );
    let said = said(&output);
    let text = fs::read_to_string(&helper).unwrap_or_default();
    assert_eq!(text, "set -eu\n", "{said}");
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("common.sh"), "{said}");
}

#[test]
fn old_hooks_that_stay_are_all_named_and_git_stops_using_them() {
    let dir = project(&[
        ("rasp.toml", "preset = \"strict\"\n"),
        (".husky/pre-commit", ". ./.husky/common.sh\ncargo test\n"),
        (".husky/common.sh", "set -e\n"),
        (".husky/_/pre-commit", "#!/bin/sh\n"),
    ]);
    let path = || {
        let mut command = Command::new("git");
        _ = command.current_dir(dir.path()).env_remove("GIT_DIR");
        command
    };
    let set = path()
        .args(["config", "core.hooksPath", ".husky/_"])
        .status();
    assert!(set.unwrap().success());
    let output = pause::rasp(
        dir.path(),
        &["hooks", "migrate", "--remove-sources"],
        Some(&|| {
            fs::write(dir.path().join(".husky/common.sh"), "set -eu\n").unwrap();
            fs::write(dir.path().join(".husky/new.sh"), "new\n").unwrap();
        }),
    );
    let said = said(&output);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains(".husky/common.sh ("), "{said}");
    assert!(said.contains(".husky/new.sh ("), "{said}");
    assert!(!dir.path().join(".husky/pre-commit").exists(), "{said}");
    let set = path().args(["config", "core.hooksPath"]).output().unwrap();
    assert!(set.stdout.is_empty(), "{said}");
}

#[cfg(unix)]
#[test]
fn links_are_removed_with_the_files_they_name() {
    use std::os::unix::fs::symlink;

    let dir = project(&[
        ("rasp.toml", "preset = \"strict\"\n"),
        (".husky/pre-commit", "cargo test\n"),
        (".husky/aaa", "a\n"),
        (".husky/x", "x\n"),
    ]);
    symlink("aaa", dir.path().join(".husky/zz")).unwrap();
    symlink("x", dir.path().join(".husky/b")).unwrap();
    let output = pause::rasp(dir.path(), &["hooks", "migrate", "--remove-sources"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(!dir.path().join(".husky").exists(), "{}", said(&output));

    let dir = project(&[
        ("package.json", "{\"name\":\"a\",\"main\":\"index.js\"}\n"),
        ("index.js", "console.log(1);\n"),
        ("real.js", "export const a = 1;\n"),
    ]);
    symlink("real.js", dir.path().join("zlink.js")).unwrap();
    symlink("real.js", dir.path().join("alink.js")).unwrap();
    let args = ["deadcode", "--fix", "--allow-remove-files"];
    let output = pause::rasp(dir.path(), &args, None);
    let said = said(&output);
    assert!(!said.contains("cannot remove"), "{said}");
    for file in ["real.js", "zlink.js", "alink.js"] {
        assert!(!dir.path().join(file).is_symlink(), "{file}: {said}");
        assert!(!dir.path().join(file).exists(), "{file}: {said}");
    }
}

#[test]
fn agent_files_that_somebody_edits_are_not_removed() {
    let dir = project(&[]);
    let added = pause::rasp(dir.path(), &["init", "--agents", "claude"], None);
    assert!(added.status.success(), "{}", said(&added));
    let skill = dir.path().join(".claude/skills/rasp/SKILL.md");
    let edit = "my own words\n";
    let output = pause::rasp(
        dir.path(),
        &["init", "--agents", "claude", "--undo"],
        Some(&|| fs::write(&skill, edit).unwrap()),
    );
    let said = said(&output);
    assert_eq!(
        fs::read_to_string(&skill).unwrap_or_default(),
        edit,
        "{said}"
    );
    assert!(!output.status.success(), "{said}");
}

#[test]
fn an_old_config_stays_until_the_new_one_is_saved() {
    let old = "{ \"rules\": { \"no-debugger\": \"error\" } }\n";
    let dir = project(&[(".eslintrc.json", old), (".oxlintrc.json", "{}\n")]);
    let new = dir.path().join(".oxlintrc.json");
    let output = pause::rasp(
        dir.path(),
        &["config", "migrate", "--remove-sources"],
        Some(&|| fs::write(&new, "{ \"rules\": {} }\n").unwrap()),
    );
    let said = said(&output);
    assert!(!output.status.success(), "{said}");
    let kept = fs::read_to_string(dir.path().join(".eslintrc.json"));
    assert_eq!(kept.unwrap_or_default(), old, "{said}");
}

#[test]
fn a_byte_order_mark_does_not_stop_a_change_and_stays() {
    for case in &CASES {
        let dir = project(case.files);
        let path = dir.path().join(case.target);
        let marked = format!("\u{feff}{}", fs::read_to_string(&path).unwrap());
        fs::write(&path, &marked).unwrap();
        let output = pause::rasp(dir.path(), case.args, None);
        let said = format!("{:?} {}: {}", case.args, case.target, said(&output));
        assert!(!said.contains("changed while"), "{said}");
        let text = fs::read_to_string(&path).unwrap();
        assert_ne!(text, marked, "{said}");
        assert!(text.starts_with('\u{feff}'), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn an_edit_while_clippy_runs_survives_its_fixes() {
    use std::os::unix::fs::PermissionsExt as _;

    for (run, edit, reason) in [
        (
            1,
            "pub fn mine() -> u8 {\n    1\n}\n",
            "the file changed while rasp was running, so it was left alone",
        ),
        (
            2,
            "pub fn mine( {\n",
            "the file changed while rasp tried a fix in it, so rasp left it alone",
        ),
    ] {
        let dir = project(&[
            (
                "Cargo.toml",
                "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            (
                "src/lib.rs",
                "pub fn a(x: &String) -> bool {\n    let y = x.len() == 0;\n    return y;\n}\n",
            ),
            ("edit.txt", edit),
        ]);
        let cargo = dir.path().join("cargo.sh");
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *\" clippy \"*) ;; *) exec cargo \"$@\" ;; esac\necho >> {root}/runs\n[ \"$(wc -l < {root}/runs)\" -eq 2 ] && [ {run} = 2 ] && cp {root}/edit.txt {root}/src/lib.rs\ncargo \"$@\"\nended=$?\n[ {run} = 1 ] && cp {root}/edit.txt {root}/src/lib.rs\nexit $ended\n",
            root = dir.path().display()
        );
        fs::write(&cargo, script).unwrap();
        fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", "."])
            .current_dir(dir.path())
            .env("RASP_CARGO", &cargo)
            .env("RASP_CACHE_DIR", dir.path().join("cache"))
            .env("NO_COLOR", "1")
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap();
        let said = format!("run {run}: {}", said(&output));
        assert!(dir.path().join("runs").exists(), "{said}");
        let text = fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
        assert_eq!(text, edit, "{said}");
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains(reason), "{said}");
        assert!(said.contains("could not save every fix"), "{said}");
    }
}

#[cfg(unix)]
fn with_tool(dir: &Path, name: &str, script: &str) -> std::process::Output {
    use std::os::unix::fs::PermissionsExt as _;

    let tool = dir.join("tool.sh");
    fs::write(&tool, format!("#!/bin/sh\n{script}")).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "."])
        .current_dir(dir)
        .env(name, &tool)
        .env("USERS", dir)
        .env("RASP_NO_CACHE", "1")
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn a_fix_that_was_not_saved_because_of_an_edit_is_reported() {
    let dir = project(&[("a.sh", "#!/bin/sh\necho $1\n")]);
    let found = r#"{"comments":[{"file":"a.sh","line":2,"endLine":2,"column":6,"endColumn":8,"level":"style","code":2250,"message":"Prefer braces","fix":{"replacements":[{"line":2,"endLine":2,"column":6,"endColumn":8,"insertionPoint":"beforeStart","precedence":1,"replacement":"${1}"}]}}]}"#;
    let script = format!("echo 'echo mine' >> \"$USERS/a.sh\"\ncat <<'END'\n{found}\nEND\n");
    let output = with_tool(dir.path(), "RASP_SHELLCHECK", &script);
    let said = said(&output);
    let text = fs::read_to_string(dir.path().join("a.sh")).unwrap();
    assert!(
        text.contains("echo mine") && text.contains("echo $1"),
        "{said}"
    );
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("changed while"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_file_that_is_used_through_a_link_is_not_removed() {
    use std::os::unix::fs::symlink;

    let package = "{\"name\":\"a\",\"type\":\"module\",\"main\":\"index.js\"}\n";
    for (link, target, files) in [
        (
            "used.js",
            "lib/real.js",
            vec![
                ("index.js", "import \"./used.js\";\n"),
                ("lib/real.js", "console.log(1);\n"),
            ],
        ),
        (
            "index.js",
            "real.js",
            vec![("real.js", "console.log(1);\n")],
        ),
        (
            "used.js",
            "node_modules/k/k.js",
            vec![
                (".gitignore", "node_modules\n"),
                ("index.js", "import \"./used.js\";\n"),
                ("node_modules/k/k.js", "console.log(1);\n"),
            ],
        ),
        (
            "packages/a/used.js",
            "../../shared/x.js",
            vec![
                ("shared/x.js", "console.log(1);\n"),
                ("packages/a/index.js", "import \"./used.js\";\n"),
            ],
        ),
    ] {
        let dir = project(&files);
        let root = if link.starts_with("packages") {
            dir.path().join("packages/a")
        } else {
            dir.path().to_path_buf()
        };
        write(
            &root,
            &[
                ("package.json", package),
                ("unused.js", "export const a = 1;\n"),
            ],
        );
        symlink(target, dir.path().join(link)).unwrap();
        let args = ["deadcode", "--fix", "--allow-remove-files"];
        let output = pause::rasp(&root, &args, None);
        let said = said(&output);
        assert!(dir.path().join(link).is_symlink(), "{said}");
        assert!(dir.path().join(link).exists(), "{said}");
        assert!(!root.join("unused.js").exists(), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn a_hook_that_is_a_broken_link_is_not_written_through() {
    use std::os::unix::fs::symlink;

    let dir = project(&[(
        "rasp.toml",
        "[[hooks.pre-commit.commands]]\nrun = \"true\"\n",
    )]);
    let hook = dir.path().join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    drop(fs::remove_file(&hook));
    symlink("../../gone", &hook).unwrap();
    let output = pause::rasp(dir.path(), &["hooks", "install"], None);
    assert!(!output.status.success(), "{}", said(&output));
    assert!(!dir.path().join("gone").exists());
    let output = pause::rasp(dir.path(), &["hooks", "install", "--force"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(!dir.path().join("gone").exists());
    let output = pause::rasp(dir.path(), &["hooks", "uninstall"], None);
    assert!(output.status.success(), "{}", said(&output));
    assert!(hook.is_symlink());
}

#[test]
fn lint_suppressions_are_kept_or_refused_but_never_lost() {
    let text = "{ \"a.js\": { \"no-debugger\": { \"count\": 9 } }, \"b.js\": { \"no-debugger\": { \"count\": 1 } } }";
    let marked = format!("\u{feff}{text}");
    let suppressed = |before: &str, flag: &str| {
        let dir = project(SUPPRESSIONS.files);
        fs::write(dir.path().join("b.js"), "debugger;\n").unwrap();
        let path = dir.path().join(SUPPRESSIONS.target);
        fs::write(&path, before).unwrap();
        let output = pause::rasp(dir.path(), &["lint", flag], None);
        (fs::read_to_string(&path).unwrap(), output)
    };
    for before in ["", "\u{feff}", text, &marked] {
        let (after, output) = suppressed(before, "--suppress-all");
        assert!(output.status.success(), "{before:?}: {}", said(&output));
        let after: serde_json::Value = serde_json::from_str(&after).unwrap();
        for name in ["a.js", "b.js"] {
            assert_eq!(
                after[name]["no-debugger"]["count"], 1,
                "{before:?}: {after}"
            );
        }
    }
    for flag in ["--suppress-all", "--prune-suppressions"] {
        let (after, output) = suppressed("{x", flag);
        assert_eq!(after, "{x", "{flag}");
        let said = said(&output);
        assert!(!output.status.success(), "{flag}: {said}");
        assert!(said.contains("oxlint-suppressions.json"), "{flag}: {said}");
        assert!(!said.contains("rasp was running"), "{flag}: {said}");
    }
}
