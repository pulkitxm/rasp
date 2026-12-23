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

const CASES: [Case; 7] = [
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

#[test]
fn an_edit_right_before_the_swap_survives_every_command_that_changes_a_project() {
    for case in &CASES {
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
    }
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

    for (run, edit) in [
        (1, "pub fn mine() -> u8 {\n    1\n}\n"),
        (2, "pub fn mine( {\n"),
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
        assert!(!output.status.success(), "{said}");
        assert!(said.contains("src/lib.rs changed while"), "{said}");
    }
}
