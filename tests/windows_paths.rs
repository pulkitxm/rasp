#![cfg(windows)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use regex::Regex;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(
        root,
        "package.json",
        "{\"name\":\"shop\",\"private\":true,\"dependencies\":{\"left-pad\":\"1.0.0\"}}\n",
    );
    write(
        root,
        "pnpm-workspace.yaml",
        "packages:\n  - \"packages/*\"\n",
    );
    write(
        root,
        "packages/ui/package.json",
        "{\"name\":\"@shop/ui\",\"version\":\"1.0.0\"}\n",
    );
    write(
        root,
        "src/index.ts",
        "export const used = 1;\nconsole.log(used);\ndebugger;\n",
    );
    write(root, "src/orphan.ts", "export const unused = 2;\n");
    write(root, "src/app.py", "import os\nbreakpoint()\n");
    write(
        root,
        "src/cart.py",
        "def total( items ):\n    return sum( items )\n",
    );
    let article = ["t", "eh"].concat();
    write(
        root,
        "docs/guide.md",
        &format!("This is {article} order service.\n"),
    );
    dir
}

fn output(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn fed(dir: &Path, args: &[&str], text: &str) -> std::process::Output {
    let input = dir.join("input.txt");
    std::fs::write(&input, text).unwrap();
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .stdin(std::fs::File::open(input).unwrap())
        .output()
        .unwrap()
}

fn backslashed(text: &str) -> Vec<String> {
    let pattern = Regex::new(
        r"(?i)(?:src|docs|packages|ui|temp|local|appdata|users|runneradmin|runner|\.)\\{1,2}[a-z0-9._~@-]",
    )
    .unwrap();
    pattern
        .find_iter(text)
        .map(|found| found.as_str().to_owned())
        .collect()
}

fn assert_forward(commands: &[(&str, &str)]) {
    let dir = project();
    let mut failures = String::new();
    for (expected, line) in commands {
        let args: Vec<&str> = line.split_whitespace().collect();
        let text = output(dir.path(), &args);
        let found = backslashed(&text);
        if !found.is_empty() || !text.contains(expected) {
            _ = writeln!(
                failures,
                "=== rasp {line}: expected {expected}, backslashed {found:?}\n{text}"
            );
        }
    }
    assert!(failures.is_empty(), "{failures}");
}

#[test]
fn fmt_prints_forward_slashes() {
    assert_forward(&[
        ("src/cart.py", "fmt --check"),
        ("src/cart.py", "fmt --diff src/cart.py"),
        ("src/cart.py", "fmt -l"),
        ("src/cart.py", "fmt --check --output-format concise"),
        ("src/cart.py", "fmt --check --output-format json"),
    ]);
}

#[test]
fn lint_prints_forward_slashes() {
    assert_forward(&[
        ("src/index.ts", "lint"),
        ("src/app.py", "lint"),
        ("src/app.py", "lint --output-format concise"),
        ("src/app.py", "lint --output-format full"),
        ("src/app.py", "lint --output-format grouped"),
        ("src/app.py", "lint --output-format json"),
        ("src/app.py", "lint --output-format sarif"),
        ("src/app.py", "lint --output-format github"),
        ("src/app.py", "lint --output-format junit"),
        ("src/app.py", "lint --output-format gitlab"),
        ("src/app.py", "lint --show-files"),
    ]);
}

const WITH_BACKSLASHES: &str = concat!(
    "import os\n",
    "SETTINGS = {\n",
    "    \"filename\": \"src\\\\app.py\",\n",
    "    \"path\": \"C:\\\\data\\\\new\",\n",
    "}\n",
    "print(SETTINGS, r\"\"\"\n",
    "src\\app: a\\b\n",
    " --> docs\\guide\n",
    "\"\"\")\n",
);

#[test]
fn a_fixed_standard_input_keeps_its_backslashes() {
    let dir = project();
    let wanted = WITH_BACKSLASHES.replace("import os\n", "");
    for args in [
        &["lint", "--fix", "-"][..],
        &["lint", "--fix", "--stdin-filename", r"src\app.py", "-"],
    ] {
        let out = fed(dir.path(), args, WITH_BACKSLASHES);
        assert_eq!(String::from_utf8_lossy(&out.stdout), wanted, "{args:?}");
    }
    write(dir.path(), "ruff.toml", "fix = true\n");
    let out = fed(dir.path(), &["lint", "-"], WITH_BACKSLASHES);
    assert_eq!(String::from_utf8_lossy(&out.stdout), wanted);
}

#[test]
fn a_finding_in_standard_input_names_its_file_with_forward_slashes() {
    let dir = project();
    let args = ["lint", "--stdin-filename", r"src\app.py", "-"];
    let out = fed(dir.path(), &args, WITH_BACKSLASHES);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--> src/app.py:1:8"), "{text}");
    assert!(text.contains(r#""filename": "src\\app.py","#), "{text}");
}

#[test]
fn a_patch_keeps_the_backslashes_of_the_code() {
    let dir = project();
    write(dir.path(), "src/app.py", WITH_BACKSLASHES);
    for line in ["lint --diff src/app.py", "fmt --diff src/app.py"] {
        let args: Vec<&str> = line.split_whitespace().collect();
        let text = output(dir.path(), &args);
        assert!(text.contains("--- src/app.py"), "{line}: {text}");
        assert!(
            text.contains(r#""filename": "src\\app.py","#),
            "{line}: {text}"
        );
    }
}

#[test]
fn a_project_outside_the_working_folder_is_named_like_a_user_writes_it() {
    let here = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in [here.path(), root] {
        std::fs::create_dir_all(folder.join(".git")).unwrap();
    }
    write(root, "src/shop.ts", "x=1 \ndebugger;\n");
    write(root, "src/shop.sh", "echo $1 \n");
    let folder = dunce::canonicalize(root).unwrap();
    let file = format!("{}/src/shop.ts", folder.display()).replace('\\', "/");
    for arguments in [
        &["fmt", "-l"][..],
        &["lint", "--output-format", "concise"],
        &["check", "--format", "compact"],
    ] {
        let named = [arguments, &[root.to_str().unwrap()]].concat();
        let text = output(here.path(), &named);
        assert!(text.contains(&file), "{arguments:?}: {text}");
        assert!(!text.contains("//?/"), "{arguments:?}: {text}");
    }
}

#[test]
fn a_path_named_in_another_case_keeps_its_exclusions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(
        root,
        "rasp.toml",
        "[files]\nexclude = [\"Src/Generated/**\"]\n",
    );
    write(root, ".raspignore", "Src/Legacy/\n");
    write(root, ".gitignore", "Src/Ignored.ts\n");
    let left = [
        "Src/Generated/made.ts",
        "Src/Generated/made.py",
        "Src/Legacy/old.ts",
        "Src/Legacy/old.py",
        "Src/Ignored.ts",
    ];
    let text = |rel: &str| {
        if Path::new(rel).extension().is_some_and(|kind| kind == "py") {
            "import os\nx=1\n"
        } else {
            "x=1\n"
        }
    };
    for rel in left.iter().chain(&["Src/shop.ts", "Src/shop.py"]) {
        write(root, rel, text(rel));
    }
    for name in ["src", "SRC", "./src/", r".\src", "Src"] {
        let found = output(root, &["fmt", "-l", name]);
        for rel in ["Src/shop.ts", "Src/shop.py"] {
            assert!(found.contains(rel), "{name}: {found}");
        }
        for rel in ["made.", "old.", "Ignored."] {
            assert!(!found.contains(rel), "{name}: {found}");
        }
        let found = output(root, &["lint", "--output-format", "concise", name]);
        assert!(found.contains("Src/shop.py:1:8"), "{name}: {found}");
        for rel in ["made.py", "old.py"] {
            assert!(!found.contains(rel), "{name}: {found}");
        }
        for command in ["check", "spell"] {
            let found = output(root, &[command, "--format", "json", name]);
            assert!(found.contains("\"filesChecked\": 2"), "{name}: {found}");
        }
    }
    drop(output(root, &["fmt", "src"]));
    drop(output(&root.join("Src"), &["fmt", "generated"]));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    for rel in left {
        assert_eq!(read(rel), text(rel), "{rel}");
    }
    assert_eq!(read("Src/shop.ts"), "x = 1;\n");
}

#[test]
fn check_prints_forward_slashes() {
    assert_forward(&[
        ("src/index.ts", "check"),
        ("src/index.ts", "check --format compact"),
        ("src/index.ts", "check --format json"),
        ("src/index.ts", "check --format sarif"),
        ("src/index.ts", "check --format github"),
        ("src/index.ts", "check --format junit"),
        ("src/index.ts", "check --format gitlab"),
    ]);
}

#[test]
fn spell_prints_forward_slashes() {
    assert_forward(&[
        ("docs/guide.md", "spell"),
        ("docs/guide.md", "spell --format compact"),
        ("docs/guide.md", "spell --format json"),
        ("docs/guide.md", "spell --format sarif"),
    ]);
}

#[test]
fn deadcode_prints_forward_slashes() {
    assert_forward(&[
        ("src/orphan.ts", "deadcode"),
        ("src/orphan.ts", "deadcode --reporter compact"),
        ("src/orphan.ts", "deadcode --reporter json"),
        ("src/orphan.ts", "deadcode --reporter codeclimate"),
        ("src/orphan.ts", "deadcode --reporter markdown"),
    ]);
}

#[test]
fn grep_prints_forward_slashes() {
    assert_forward(&[
        ("src/index.ts", "grep used"),
        ("src/index.ts", "grep -l used"),
        ("src/index.ts", "grep --vimgrep used"),
        ("src/index.ts", "grep --files"),
    ]);
}

#[test]
fn files_prints_forward_slashes() {
    assert_forward(&[
        ("src/index.ts", "files .ts"),
        ("src/app.py", "files -e py"),
        ("packages/ui", "files -t d"),
    ]);
}

#[test]
fn loc_prints_forward_slashes() {
    assert_forward(&[
        ("src/index.ts", "loc --files"),
        ("src/index.ts", "loc --files -o json"),
        ("src/index.ts", "loc --streaming simple"),
    ]);
}

#[test]
fn workspaces_prints_forward_slashes() {
    assert_forward(&[
        ("packages/ui", "workspaces"),
        ("packages/ui", "workspaces --json"),
    ]);
}
