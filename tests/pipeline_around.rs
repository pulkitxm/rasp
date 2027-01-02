use std::path::Path;
use std::process::Command;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(project.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    for (name, text) in files {
        write(project.path(), name, text);
    }
    project
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap_or(root))
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn run(root: &Path, task: &str) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", task])
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env_remove("RASP_CACHE_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), shown)
}

fn passes(root: &Path, task: &str, is_cached: bool) {
    let (code, shown) = run(root, task);
    assert_eq!(code, Some(0), "{shown}");
    assert_eq!(shown.contains("(1 cached)"), is_cached, "{shown}");
}

const TASKS: &str = "[tasks.lint]\nstep = \"lint\"\ncwd = \"pk/a\"\n\n[tasks.fmt]\nstep = \"fmt\"\ncwd = \"pk/a\"\n\n[tasks.named]\nstep = \"lint\"\ncwd = \"pk/a\"\ninputs = [\"*.py\"]\n";

#[test]
fn a_step_in_a_folder_runs_again_when_a_config_above_it_changes() {
    let project = project(&[
        ("rasp.toml", TASKS),
        ("ruff.toml", "[lint]\nignore = [\"F401\"]\n"),
        ("pk/a/x.py", "import os\n"),
        ("pk/a/x.json", "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n"),
        ("pk/b/y.py", "import sys\n"),
    ]);
    let root = project.path();
    for task in ["lint", "fmt", "named"] {
        passes(root, task, false);
        passes(root, task, true);
    }
    write(root, "pk/b/y.py", "import json\n");
    write(root, "README.md", "# A\n");
    write(root, "pk/drizzle.config.ts", "export default {};\n");
    for task in ["lint", "fmt", "named"] {
        passes(root, task, true);
    }
    write(root, "ruff.toml", "");
    let (code, shown) = run(root, "lint");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("F401"), "{shown}");
    passes(root, "named", true);
    write(
        root,
        "pk/.editorconfig",
        "root = true\n[*.json]\nindent_style = space\nindent_size = 4\n",
    );
    let (code, shown) = run(root, "fmt");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("x.json"), "{shown}");
    std::fs::remove_file(root.join("pk/.editorconfig")).unwrap_or_else(|error| panic!("{error}"));
    passes(root, "fmt", false);
    write(
        root,
        "prettier.config.mjs",
        "export default { tabWidth: 4 };\n",
    );
    let (code, shown) = run(root, "fmt");
    assert_eq!(code, Some(1), "{shown}");
}

#[test]
fn a_step_in_a_folder_runs_again_when_a_config_that_rasp_toml_names_changes() {
    let config = "[lint.terraform]\nconfig = \"ci/tflint.conf\"\n\n[tasks.lint]\nstep = \"lint\"\ncwd = \"env\"\n";
    let rule = |name: &str| format!("rule \"{name}\" {{\n  enabled = false\n}}\n");
    let unused = rule("terraform_unused_declarations");
    let project = project(&[
        ("rasp.toml", config),
        ("ci/tflint.conf", &unused),
        ("ci/other.conf", "one\n"),
        (
            "env/main.tf",
            "terraform {\n  required_version = \">= 1.2\"\n}\nlocals {\n  a = 1\n}\n",
        ),
    ]);
    let root = project.path();
    passes(root, "lint", false);
    write(root, "ci/other.conf", "two\n");
    passes(root, "lint", true);
    write(root, "ci/tflint.conf", &rule("terraform_typed_variables"));
    let (_, shown) = run(root, "lint");
    assert!(shown.contains("terraform_unused_declarations"), "{shown}");
}

#[test]
fn a_lint_step_in_a_folder_sees_the_files_that_its_own_belong_to() {
    let tasks = "[tasks.lint]\nstep = \"lint\"\ncwd = \"pk/a\"\n";
    let proto =
        |package: &str| format!("syntax = \"proto3\";\npackage {package};\nmessage A {{}}\n");
    let project = project(&[
        ("rasp.toml", tasks),
        (
            "buf.yaml",
            "version: v2\nlint:\n  use: [PACKAGE_SAME_DIRECTORY]\n",
        ),
        ("pk/a/a.proto", &proto("pk.a")),
        ("pk/b/b.proto", &proto("pk.b")),
        ("pk/b/other.txt", "one\n"),
    ]);
    let root = project.path();
    passes(root, "lint", false);
    passes(root, "lint", true);
    write(root, "pk/b/other.txt", "two\n");
    passes(root, "lint", true);
    write(root, "pk/b/b.proto", &proto("pk.a"));
    let (code, shown) = run(root, "lint");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("declared multiple times"), "{shown}");
    write(root, "pk/b/b.proto", &proto("pk.b"));
    passes(root, "lint", true);
}

#[test]
fn a_lint_step_of_a_project_in_a_repository_sees_the_files_outside_of_the_project() {
    let call = "terraform {\n  required_version = \">= 1.0\"\n}\n\nmodule \"net\" {\n  source = \"../net\"\n  name   = \"a\"\n}\n";
    let project = project(&[
        ("env/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        ("env/main.tf", call),
        ("net/main.tf", "variable \"name\" {\n  type = string\n}\n"),
        ("net/other.txt", "one\n"),
        ("sh/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        ("sh/run.sh", "#!/bin/sh\necho a\n"),
        ("lib/names.sh", "echo a\n"),
    ]);
    let (env, sh) = (project.path().join("env"), project.path().join("sh"));
    for folder in [&env, &sh] {
        passes(folder, "lint", false);
        passes(folder, "lint", true);
    }
    write(project.path(), "net/other.txt", "two\n");
    passes(&env, "lint", true);
    passes(&sh, "lint", true);
    write(project.path(), "net/main.tf", "variable \"name\" {\n");
    let (code, shown) = run(&env, "lint");
    assert_ne!(code, Some(0), "{shown}");
    passes(&sh, "lint", true);
    write(project.path(), "lib/names.sh", "echo b\n");
    passes(&sh, "lint", false);
    passes(&sh, "lint", true);
}

#[test]
fn a_lint_step_over_scripts_sees_every_file_of_the_project() {
    let project = project(&[
        ("rasp.toml", TASKS),
        ("pk/a/x.ts", "export const a = 1;\n"),
        ("pk/a/run.sh", "#!/bin/sh\necho a\n"),
        ("pk/b/y.ts", "export const b = 1;\n"),
        ("lib/names.sh", "echo b\n"),
    ]);
    let root = project.path();
    for task in ["lint", "fmt"] {
        passes(root, task, false);
        passes(root, task, true);
    }
    for (name, text) in [
        ("pk/b/y.ts", "export const b = 2;\n"),
        ("lib/names.sh", "echo c\n"),
        ("pk/b/new.txt", "one\n"),
    ] {
        write(root, name, text);
        passes(root, "lint", false);
        passes(root, "lint", true);
        passes(root, "fmt", true);
    }
}

#[cfg(unix)]
#[test]
fn a_step_in_a_folder_waits_for_no_pipe_beside_it() {
    let project = project(&[
        ("rasp.toml", TASKS),
        ("pk/a/x.sh", "echo a\n"),
        ("pk/b/y.sh", "echo a\n"),
    ]);
    let root = project.path();
    nix::unistd::mkfifo(&root.join("pk/b/z.sh"), nix::sys::stat::Mode::S_IRWXU)
        .unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", "lint"])
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env_remove("RASP_CACHE_DIR")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap_or_else(|error| panic!("{error}"));
    let started = std::time::Instant::now();
    while child
        .try_wait()
        .unwrap_or_else(|error| panic!("{error}"))
        .is_none()
    {
        if started.elapsed() > std::time::Duration::from_secs(60) {
            drop(child.kill());
            drop(child.wait());
            panic!("the run waits for a pipe");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(all(unix, feature = "js"))]
#[test]
fn a_lint_step_that_reads_types_sees_a_change_in_an_ignored_folder() {
    use std::os::unix::fs::PermissionsExt as _;
    let tool = "node_modules/.bin/tsgolint";
    let project = project(&[
        (
            "rasp.toml",
            "[lint.javascript]\ntype_aware = true\n\n[tasks.types]\nstep = \"lint\"\n",
        ),
        (".gitignore", "node_modules\n"),
        ("a.ts", "export const cup = 1;\n"),
        (
            "node_modules/tea/index.d.ts",
            "export const leaf: string;\n",
        ),
        (
            tool,
            "#!/bin/sh\ncat > /dev/null\n! grep -q number node_modules/tea/index.d.ts\n",
        ),
    ]);
    let root = project.path();
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(root.join(tool), mode).unwrap_or_else(|error| panic!("{error}"));
    passes(root, "types", false);
    write(
        root,
        "node_modules/tea/index.d.ts",
        "export const leaf: number;\n",
    );
    let (code, shown) = run(root, "types");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("type-aware linter"), "{shown}");
}
