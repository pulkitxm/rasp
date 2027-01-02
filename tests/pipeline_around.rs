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
fn a_step_of_a_project_runs_again_when_a_file_beside_the_project_breaks_it() {
    let lint = "[tasks.lint]\nstep = \"lint\"\n";
    let fmt = "[tasks.lint]\nstep = \"fmt\"\n";
    let project = project(&[
        ("py/rasp.toml", lint),
        ("py/ruff.toml", "extend = \"../far/ruff.toml\"\n"),
        ("py/a.py", "import os\n"),
        ("js/rasp.toml", lint),
        (
            "js/.oxlintrc.json",
            "{ \"plugins\": [\"import\"], \"rules\": { \"import/named\": \"error\" } }\n",
        ),
        ("js/a.js", "import { x } from \"../far/x.js\";\nx();\n"),
        ("md/rasp.toml", lint),
        ("md/a.md", "# A\n\n[b](../far/b.md)\n"),
        ("data/rasp.toml", "[tasks.lint]\nstep = \"schema\"\n"),
        (
            "data/a.json",
            "{ \"$schema\": \"../far/a.json\", \"a\": 1 }\n",
        ),
        (
            "in/rasp.toml",
            "[tasks.lint]\nstep = \"lint\"\ncwd = \"py\"\n",
        ),
        ("in/ruff.toml", "extend = \"../far/ruff.toml\"\n"),
        ("in/py/a.py", "import os\n"),
        ("fp/rasp.toml", fmt),
        ("fp/ruff.toml", "extend = \"../far/ruff.toml\"\n"),
        (
            "fp/a.py",
            "a = call(\"aaaaaaaaaaaaaaa\", \"bbbbbbbbbbbbbbb\")\n",
        ),
        ("fj/rasp.toml", fmt),
        (
            "fj/package.json",
            "{\n  \"prettier\": \"../far/p.json\"\n}\n",
        ),
        ("fj/a.js", "a();\n"),
        ("far/p.json", "{ \"semi\": true }\n"),
        ("far/ruff.toml", "[lint]\nselect = [\"E\"]\n"),
        ("far/x.js", "export function x() {}\n"),
        ("far/b.md", "# B\n"),
        (
            "far/a.json",
            "{ \"properties\": { \"a\": { \"type\": \"number\" } } }\n",
        ),
        ("far/other.txt", "one\n"),
    ]);
    let folders =
        ["py", "js", "md", "data", "in", "fp", "fj"].map(|name| project.path().join(name));
    for folder in &folders {
        passes(folder, "lint", false);
        passes(folder, "lint", true);
    }
    write(project.path(), "far/other.txt", "two\n");
    for folder in &folders {
        passes(folder, "lint", true);
    }
    write(
        project.path(),
        "far/ruff.toml",
        "line-length = 30\n[lint]\nselect = [\"F\"]\n",
    );
    write(project.path(), "far/p.json", "{ \"semi\": false }\n");
    write(project.path(), "far/x.js", "export function y() {}\n");
    write(
        project.path(),
        "far/a.json",
        "{ \"properties\": { \"a\": { \"type\": \"string\" } } }\n",
    );
    std::fs::remove_file(project.path().join("far/b.md")).unwrap_or_else(|error| panic!("{error}"));
    for folder in &folders {
        let (code, shown) = run(folder, "lint");
        assert_eq!(code, Some(1), "{}: {shown}", folder.display());
    }
}

fn key(root: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["plan", "lint", "--json"])
        .current_dir(root)
        .env_remove("RASP_CACHE_DIR")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    plan["nodes"][0]["key"]
        .as_str()
        .unwrap_or_else(|| panic!("{plan}"))
        .to_owned()
}

#[test]
fn a_lint_step_counts_what_each_language_reads_beside_the_project() {
    for (own, far) in [
        ("a.rs", "lib/src/lib.rs"),
        ("a.rs", "lib/Cargo.toml"),
        ("a.go", "lib/l.go"),
        ("a.go", "lib/go.mod"),
        ("a.ts", "lib/l.tsx"),
        ("a.rs", ".cargo/config.toml"),
        ("a.js", "lib/package.json"),
        ("a.vue", "lib/tsconfig.json"),
        ("A.java", "lib/checkstyle.xml"),
        ("a.kt", "lib/B.java"),
        ("a.php", "lib/b.php"),
        ("a.dart", "lib/b.dart"),
        ("a.md", "lib/b.md"),
    ] {
        let project = project(&[
            ("app/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
            (&format!("app/{own}"), ""),
            (far, "1\n"),
            ("lib/other.txt", "1\n"),
        ]);
        let app = project.path().join("app");
        let before = key(&app);
        write(project.path(), "lib/other.txt", "2\n");
        assert_eq!(key(&app), before, "{own} {far}");
        write(project.path(), far, "2\n");
        assert_ne!(key(&app), before, "{own} {far}");
    }
}

type Case<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str);

fn counts_the_file_it_names((step, config, text, file, source, far): Case<'_>) {
    let project = project(&[
        (".gitignore", "made/\n"),
        (
            "app/rasp.toml",
            &format!("[tasks.lint]\nstep = \"{step}\"\n"),
        ),
        (&format!("app/{config}"), text),
        (&format!("app/{file}"), source),
        (far, "{}\n"),
        ("far/other.toml", "a = 1\n"),
        ("far/other.json", "{}\n"),
    ]);
    std::fs::remove_dir(project.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    let app = project.path().join("app");
    let before = key(&app);
    write(project.path(), "far/other.toml", "a = 2\n");
    write(project.path(), "far/other.json", "{ }\n");
    write(project.path(), "far/new.txt", "");
    assert_eq!(key(&app), before, "{step} {config}");
    write(project.path(), far, "{ }\n");
    assert_ne!(key(&app), before, "{step} {config}");
}

#[test]
fn a_config_counts_every_file_that_it_names_wherever_that_lies() {
    let css = "a {\n  color: red;\n}\n";
    for case in [
        (
            "lint",
            "ruff.toml",
            "extend = \"../far/b.toml\"\n",
            "a.py",
            "",
            "far/b.toml",
        ),
        (
            "fmt",
            "ruff.toml",
            "extend = \"../far/b.toml\"\n",
            "a.py",
            "",
            "far/b.toml",
        ),
        (
            "lint",
            "ruff.toml",
            "extend = \"made/b.toml\"\n",
            "a.py",
            "",
            "app/made/b.toml",
        ),
        (
            "lint",
            "pyproject.toml",
            "[tool.ruff]\nextend = \"../b.toml\"\n",
            "a.py",
            "",
            "b.toml",
        ),
        (
            "lint",
            ".rubocop.yml",
            "inherit_from: ../far/b.yml\n",
            "a.rb",
            "",
            "far/b.yml",
        ),
        (
            "lint",
            "analysis_options.yaml",
            "include: ../b.yaml\n",
            "a.dart",
            "",
            "b.yaml",
        ),
        (
            "fmt",
            "biome.json",
            "{ \"extends\": [\"../b.jsonc\"] }",
            "a.css",
            css,
            "b.jsonc",
        ),
        (
            "fmt",
            "package.json",
            "{ \"prettier\": \"../far\" }",
            "a.css",
            css,
            "far/index.js",
        ),
        (
            "fmt",
            ".prettierrc.mjs",
            "import b from \"../my far/b.mjs\";",
            "a.css",
            css,
            "my far/b.mjs",
        ),
        (
            "lint",
            "tsconfig.json",
            "{ \"extends\": \"../base\", }",
            "a.ts",
            "",
            "base.json",
        ),
        (
            "lint",
            ".oxlintrc.json",
            "{ \"extends\": [\"../far/o.json\"] }",
            "a.ts",
            "",
            "far/o.json",
        ),
    ] {
        counts_the_file_it_names(case);
    }
}

#[test]
fn a_config_counts_what_it_inherits_from_a_package_or_under_another_name() {
    let css = "a {\n  color: red;\n}\n";
    for case in [
        (
            "fmt",
            "mago.toml",
            "extends = \"../far\"\n",
            "a.php",
            "<?php\n",
            "far/mago.json",
        ),
        (
            "fmt",
            ".biome.json",
            "{ \"extends\": [\"../b.jsonc\"] }",
            "a.css",
            css,
            "b.jsonc",
        ),
        (
            "fmt",
            "biome.json",
            "{ \"extends\": [\"@acme/style/b.json\"] }",
            "a.css",
            css,
            "node_modules/@acme/style/b.json",
        ),
        (
            "fmt",
            ".prettierrc",
            "\"acme\"\n",
            "a.css",
            css,
            "node_modules/acme/index.json",
        ),
        (
            "fmt",
            ".prettierrc",
            "acme\n",
            "a.css",
            css,
            "node_modules/acme/index.json",
        ),
        (
            "fmt",
            "package.json",
            "{ \"prettier\": \"acme\" }",
            "a.css",
            css,
            "node_modules/acme/index.json",
        ),
        (
            "fmt",
            "package.yaml",
            "prettier: acme\n",
            "a.css",
            css,
            "node_modules/acme/index.json",
        ),
        (
            "fmt",
            "prettier.config.cjs",
            "module.exports = { ...require(\"acme\") };",
            "a.css",
            css,
            "node_modules/acme/index.js",
        ),
        (
            "fmt",
            "prettier.config.mjs",
            "import a from \"acme\";\nexport default a;\n",
            "a.css",
            css,
            "node_modules/acme/index.js",
        ),
        (
            "lint",
            "tsconfig.json",
            "{ \"extends\": \"@acme/ts\" }",
            "a.ts",
            "",
            "node_modules/@acme/ts/tsconfig.json",
        ),
        (
            "lint",
            "tsconfig.json",
            "{ \"extends\": [\"@acme/ts/base\"] }",
            "a.ts",
            "",
            "node_modules/@acme/ts/base.json",
        ),
    ] {
        counts_the_file_it_names(case);
    }
}

#[test]
fn a_script_without_an_ending_counts_the_scripts_beside_the_project() {
    let project = project(&[
        ("app/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        (
            "app/bin/run",
            "#!/usr/bin/env node\nimport \"../../lib/a.js\";\n",
        ),
        ("lib/a.js", ""),
    ]);
    let app = project.path().join("app");
    let before = key(&app);
    write(project.path(), "lib/a.js", "a();\n");
    assert_ne!(key(&app), before);
}

#[test]
fn a_config_follows_the_configs_that_it_names_and_ends_in_a_circle() {
    let project = project(&[
        ("app/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        ("app/.oxlintrc.json", "{ \"extends\": [\"../a/o.json\"] }"),
        ("app/a.js", ""),
        ("a/o.json", "{ \"extends\": [\"../b/o.json\"] }"),
        ("b/o.json", "{ \"extends\": [\"../a/o.json\"] }"),
    ]);
    let app = project.path().join("app");
    let before = key(&app);
    write(
        project.path(),
        "b/o.json",
        "{ \"extends\": [\"../a/o.json\"], \"rules\": {} }",
    );
    assert_ne!(key(&app), before);
}

#[test]
fn a_config_behind_extends_of_a_rasp_file_under_another_name_counts() {
    let project = project(&[
        (
            "app/team.toml",
            "[lint.javascript]\nextends = [\"../far/a.json\"]\n\n[tasks.lint]\nstep = \"lint\"\n",
        ),
        ("app/a.js", "debugger;\n"),
        ("far/a.json", "{ \"extends\": [\"./deep/b.json\"] }\n"),
        (
            "far/deep/b.json",
            "{ \"rules\": { \"no-debugger\": \"off\" } }\n",
        ),
    ]);
    let app = project.path().join("app");
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "--config", "team.toml", "lint"])
            .current_dir(&app)
            .env("RASP_CACHE_DIR", project.path().join("cache"))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&output.stdout).into_owned();
        let said = out + &String::from_utf8_lossy(&output.stderr);
        (output.status.code(), said)
    };
    for _ in 0..2 {
        let (code, said) = run();
        assert_eq!(code, Some(0), "{said}");
    }
    let rule = "{ \"rules\": { \"no-debugger\": \"error\" } }\n";
    write(project.path(), "far/deep/b.json", rule);
    let (code, said) = run();
    assert_eq!(code, Some(1), "{said}");
}

#[test]
fn a_config_behind_extends_in_rasp_toml_or_behind_a_pattern_counts() {
    for (table, own, config, text, near, far) in [
        (
            "[lint.javascript]\nextends = [\"../far/a.json\"]\n",
            "a.js",
            "app/other.txt",
            "",
            "{ \"extends\": [\"./deep/b.json\"] }\n",
            "far/deep/b.json",
        ),
        (
            "",
            "a.rb",
            "app/.rubocop.yml",
            "inherit_from: ../far/deep/*.yml\n",
            "{}\n",
            "far/deep/b.yml",
        ),
        (
            "",
            "a.rb",
            "app/.rubocop.yml",
            "inherit_from:\n  - ../far/**/{b,c}.yml\n",
            "{}\n",
            "far/deep/b.yml",
        ),
    ] {
        let project = project(&[
            (
                "app/rasp.toml",
                &format!("{table}\n[tasks.lint]\nstep = \"lint\"\n"),
            ),
            (&format!("app/{own}"), ""),
            (config, text),
            ("far/a.json", near),
            (far, "{}\n"),
            ("far/deep/other.txt", "1\n"),
        ]);
        let app = project.path().join("app");
        let before = key(&app);
        write(project.path(), "far/deep/other.txt", "2\n");
        assert_eq!(key(&app), before, "{far}");
        write(project.path(), far, "{ }\n");
        assert_ne!(key(&app), before, "{far}");
    }
}

#[test]
fn packages_stay_cached_when_a_file_changes_that_none_of_them_reads() {
    for (step, file, source) in [("fmt", "a.js", "a();\n"), ("lint", "a.py", "A = 1\n")] {
        let tasks = format!("[tasks.lint]\nstep = \"{step}\"\nworkspaces = true\n");
        let project = project(&[
            ("rasp.toml", &tasks),
            (
                "package.json",
                "{\n  \"name\": \"shop\",\n  \"workspaces\": [\"p/*\"]\n}\n",
            ),
            ("p/a/package.json", "{\n  \"name\": \"a\"\n}\n"),
            (&format!("p/a/{file}"), source),
            ("p/b/package.json", "{\n  \"name\": \"b\"\n}\n"),
            (&format!("p/b/{file}"), source),
            ("words/de.json", "{}\n"),
            ("words/de.toml", "a = 1\n"),
        ]);
        let (code, shown) = run(project.path(), "lint");
        assert_eq!(code, Some(0), "{shown}");
        write(project.path(), "words/de.json", "[]\n");
        write(project.path(), "words/de.toml", "a = 2\n");
        let (_, shown) = run(project.path(), "lint");
        assert!(shown.contains("(2 cached)"), "{step}: {shown}");
    }
}

#[test]
fn a_page_counts_whether_the_files_beside_the_project_that_it_links_to_exist() {
    let project = project(&[
        ("app/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        (
            "app/a.md",
            "# A\n\n[a](../far/a%20b.txt) [b](../far/c.txt#d)\n",
        ),
        ("far/a b.txt", ""),
        ("far/c.txt", ""),
    ]);
    let app = project.path().join("app");
    let before = key(&app);
    write(project.path(), "far/new.txt", "");
    assert_eq!(key(&app), before);
    for name in ["far/a b.txt", "far/c.txt"] {
        let path = project.path().join(name);
        std::fs::remove_file(&path).unwrap_or_else(|error| panic!("{error}"));
        assert_ne!(key(&app), before, "{name}");
        write(project.path(), name, "");
        assert_eq!(key(&app), before, "{name}");
    }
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

#[test]
fn a_format_step_runs_again_when_a_config_in_the_home_folder_changes() {
    let project = project(&[
        ("rasp.toml", ""),
        ("a.rs", "fn main() {\n    a();\n}\n"),
        ("b.php", "<?php\n\nif ($a) {\n    b();\n}\n"),
        ("c.sh", "if a; then\n\tb\nfi\n"),
    ]);
    let of_shfmt = if cfg!(target_os = "macos") {
        "Library/Application Support/shfmt/editorconfig"
    } else if cfg!(windows) {
        "AppData/shfmt/editorconfig"
    } else {
        ".config/shfmt/editorconfig"
    };
    for (name, text) in [
        (".rustfmt.toml", "hard_tabs = true\n"),
        (".config/rustfmt/rustfmt.toml", "hard_tabs = true\n"),
        (".config/mago.toml", "[formatter]\ntab-width = 2\n"),
        (of_shfmt, "[*]\nindent_style = space\nindent_size = 2\n"),
    ] {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), name, "");
        let code = || {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["run", "fmt"])
                .current_dir(project.path())
                .env("HOME", home.path())
                .env("RASP_NO_DAEMON", "1")
                .env("RUSTUP_HOME", rustup())
                .env("AppData", home.path().join("AppData"))
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("RASP_CACHE_DIR")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            output.status.code()
        };
        assert_eq!(code(), Some(0), "{name}");
        write(home.path(), name, text);
        assert_eq!(code(), Some(1), "{name} changed");
    }
}

fn rustup() -> std::path::PathBuf {
    let named = std::env::var_os("RUSTUP_HOME").map(std::path::PathBuf::from);
    named.unwrap_or_else(|| std::env::home_dir().unwrap().join(".rustup"))
}

#[test]
fn a_formatter_step_over_packages_runs_again_only_where_a_file_changed() {
    for top in ["", "app/"] {
        let all = [
            (
                "rasp.toml",
                "[tasks.fmt]\nstep = \"fmt\"\nworkspaces = true\n",
            ),
            (
                "package.json",
                "{\n  \"name\": \"top\",\n  \"workspaces\": [\"packages/*\"]\n}\n",
            ),
            (
                "packages/a/package.json",
                "{\n  \"name\": \"a\",\n  \"version\": \"1.0.0\"\n}\n",
            ),
            (
                "packages/b/package.json",
                "{\n  \"name\": \"b\",\n  \"version\": \"1.0.0\"\n}\n",
            ),
            ("packages/a/de.json", "{ \"a\": \"1\" }\n"),
            ("packages/b/b.py", "b = 1\n"),
            (
                "packages/b/pyproject.toml",
                "[project]\nname = \"b\"\nversion = \"1\"\n",
            ),
        ];
        let files: Vec<(String, &str)> = all
            .iter()
            .map(|(path, text)| (format!("{top}{path}"), *text))
            .collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (&**path, *text)).collect();
        let project = project(&files);
        let root = project.path().join(top);
        let (code, said) = run(&root, "fmt");
        assert_eq!(code, Some(0), "{said}");
        assert!(said.contains("(0 cached)"), "{said}");
        let (_, said) = run(&root, "fmt");
        assert!(said.contains("2 passed (2 cached)"), "{said}");
        write(&root, "packages/a/de.json", "{ \"a\": \"2\" }\n");
        let (_, said) = run(&root, "fmt");
        assert!(said.contains("2 passed (1 cached)"), "{top}: {said}");
    }
}

#[test]
fn only_what_a_page_links_to_runs_its_lint_step_again() {
    let project = project(&[
        ("app/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        (
            "app/README.md",
            "# App\n\n[a](../far/b.md) [my file](<../far/my file.txt>) ![i](../far/a%20b.svg)\n\n[far]: ../far/c.txt\n\n[far]\n",
        ),
        ("far/b.md", "# B\n"),
        ("far/my file.txt", "1\n"),
        ("far/a b.svg", "<svg></svg>\n"),
        ("far/c.txt", "1\n"),
    ]);
    let app = project.path().join("app");
    passes(&app, "lint", false);
    passes(&app, "lint", true);
    write(project.path(), "other/notes.txt", "1\n");
    write(project.path(), "far/d.txt", "1\n");
    passes(&app, "lint", true);
    for far in ["far/b.md", "far/my file.txt", "far/a b.svg", "far/c.txt"] {
        let path = project.path().join(far);
        let before = std::fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
        let known = key(&app);
        std::fs::remove_file(&path).unwrap_or_else(|error| panic!("{error}"));
        assert_ne!(key(&app), known, "{far}");
        let (code, said) = run(&app, "lint");
        assert_eq!(code, Some(1), "{far}: {said}");
        std::fs::write(&path, before).unwrap_or_else(|error| panic!("{error}"));
        passes(&app, "lint", true);
    }
}

#[cfg(unix)]
#[test]
fn a_format_step_runs_again_when_a_shared_config_of_the_workspace_changes() {
    for (config, named, entry, two, four) in [
        (
            ".prettierrc",
            "\"@repo/style\"\n",
            "index.json",
            "{ \"tabWidth\": 2 }\n",
            "{ \"tabWidth\": 4 }\n",
        ),
        (
            ".prettierrc",
            "\"@repo/style\"\n",
            "index.js",
            "module.exports = { tabWidth: 2 };\n",
            "module.exports = { tabWidth: 4 };\n",
        ),
    ] {
        let manifest = format!("{{ \"name\": \"@repo/style\", \"main\": \"{entry}\" }}\n");
        let shared = format!("packages/style/{entry}");
        let project = project(&[
            ("rasp.toml", TASKS),
            (".gitignore", "node_modules\n"),
            (config, named),
            ("packages/style/package.json", &manifest),
            (&shared, two),
            ("pk/a/x.json", "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n"),
        ]);
        let root = project.path();
        std::fs::create_dir_all(root.join("node_modules/@repo")).unwrap();
        let link = root.join("node_modules/@repo/style");
        std::os::unix::fs::symlink("../../packages/style", link).unwrap();
        passes(root, "fmt", false);
        passes(root, "fmt", true);
        write(root, &shared, four);
        let (code, shown) = run(root, "fmt");
        assert_eq!(code, Some(1), "{entry}: {shown}");
        assert!(shown.contains("x.json"), "{entry}: {shown}");
    }
}

#[cfg(unix)]
#[test]
fn a_format_step_runs_again_when_any_file_that_a_name_of_a_shared_config_leads_to_changes() {
    let two = "module.exports = { tabWidth: 2 };\n";
    let project = project(&[
        ("rasp.toml", TASKS),
        (".gitignore", "node_modules\n"),
        (
            "package.json",
            "{ \"imports\": { \"#own\": \"./own.js\" } }\n",
        ),
        ("own.js", two),
        (
            "packages/style/package.json",
            "{ \"exports\": { \"import\": \"./a.mjs\", \"require\": \"./b.cjs\" } }\n",
        ),
        ("packages/style/a.mjs", "export default { tabWidth: 2 };\n"),
        ("packages/style/b.cjs", two),
        ("pk/a/x.json", "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n"),
    ]);
    let root = project.path();
    std::fs::create_dir_all(root.join("node_modules")).unwrap();
    std::os::unix::fs::symlink("../packages/style", root.join("node_modules/style")).unwrap();
    for (config, text, shared) in [
        (".prettierrc", "\"style\"\n", "packages/style/b.cjs"),
        (
            "prettier.config.mjs",
            "import own from \"#own\";\nexport default own;\n",
            "own.js",
        ),
    ] {
        write(root, config, text);
        passes(root, "fmt", false);
        passes(root, "fmt", true);
        write(root, shared, "module.exports = { tabWidth: 4 };\n");
        let (code, shown) = run(root, "fmt");
        assert_eq!(code, Some(1), "{shared}: {shown}");
        assert!(shown.contains("x.json"), "{shared}: {shown}");
        std::fs::remove_file(root.join(config)).unwrap();
    }
}

#[test]
fn a_lint_step_runs_again_when_a_variable_that_a_linter_reads_changes() {
    for name in [
        "CLASSPATH",
        "CPATH",
        "CPLUS_INCLUDE_PATH",
        "C_INCLUDE_PATH",
        "GEM_HOME",
        "INCLUDE",
        "JAVA_TOOL_OPTIONS",
        "OBJC_INCLUDE_PATH",
        "OXLINT_TSGOLINT_PATH",
        "RBENV_VERSION",
        "RUBYOPT",
        "SDKROOT",
        "_JAVA_OPTIONS",
    ] {
        let project = project(&[("rasp.toml", ""), ("a.py", "A = 1\n")]);
        let is_cached = |value: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["run", "lint"])
                .current_dir(project.path())
                .env(name, value)
                .env("RASP_OFFLINE", "1")
                .env("RASP_NO_DAEMON", "1")
                .env_remove("RASP_CACHE_DIR")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let shown = String::from_utf8_lossy(&output.stdout);
            assert_eq!(output.status.code(), Some(0), "{name}: {shown}");
            shown.contains("(1 cached)")
        };
        assert!(!is_cached("one"), "{name}");
        assert!(is_cached("one"), "{name}");
        assert!(!is_cached("two"), "{name} changed");
    }
}

#[test]
fn a_step_stays_cached_when_a_variable_changes_that_no_tool_of_it_reads() {
    let project = project(&[
        ("rasp.toml", ""),
        ("py/rasp.toml", "[tasks.lint]\nstep = \"lint\"\n"),
        ("py/a.py", "A = 1\n"),
        (
            "c/rasp.toml",
            "[tasks.lint]\nstep = \"lint\"\n\n[tasks.fmt]\nstep = \"fmt\"\n",
        ),
        ("c/a.c", "int a;\n"),
    ]);
    let key = |folder: &str, task: &str, variable: (&str, &str)| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["plan", task, "--json"])
            .current_dir(project.path().join(folder))
            .env(variable.0, variable.1)
            .output()
            .unwrap();
        let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        plan["nodes"][0]["key"].as_str().unwrap().to_owned()
    };
    for (folder, task, name, counts) in [
        ("py", "lint", "SOURCE_DATE_EPOCH", false),
        ("c", "fmt", "SOURCE_DATE_EPOCH", false),
        ("c", "lint", "SOURCE_DATE_EPOCH", true),
        ("py", "lint", "GEM_HOST_API_KEY", false),
        ("py", "lint", "GEM_SPEC_CACHE", true),
        ("py", "lint", "BUNDLE_RUBYGEMS__PKG__GITHUB__COM", false),
        ("py", "lint", "BUNDLE_GEMFILE", true),
        ("py", "lint", "BUNDLE_LOCAL__RACK", true),
    ] {
        let one = key(folder, task, (name, "1"));
        assert_eq!(
            key(folder, task, (name, "1")),
            one,
            "{folder} {task} {name}"
        );
        let changed = key(folder, task, (name, "2")) != one;
        assert_eq!(changed, counts, "{folder} {task} {name}");
    }
}

#[test]
fn a_step_counts_every_place_outside_of_the_project_where_a_tool_looks_for_settings() {
    let project = project(&[("rasp.toml", ""), ("a.py", "A = 1\n")]);
    for (variable, value, name) in [
        ("HOME", "", ".config/go/env"),
        ("HOME", "", ".config/rubocop/config.yml"),
        ("CARGO_HOME", "moved", "moved/config.toml"),
        ("GOENV", "moved/goenv", "moved/goenv"),
        ("XDG_CONFIG_HOME", "moved", "moved/go/env"),
        ("XDG_CONFIG_HOME", "moved", "moved/mago.toml"),
        ("XDG_CONFIG_HOME", "moved", ".config/mago.toml"),
    ] {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), name, "a = 1\n");
        let key = || {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["plan", "lint", "--json"])
                .current_dir(project.path())
                .env_remove("CARGO_HOME")
                .env_remove("GOENV")
                .env_remove("XDG_CONFIG_HOME")
                .env("USERPROFILE", home.path())
                .env("HOME", home.path())
                .env(variable, home.path().join(value))
                .output()
                .unwrap();
            let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            plan["nodes"][0]["key"].as_str().unwrap().to_owned()
        };
        let before = key();
        assert_eq!(key(), before, "{variable} {name}");
        write(home.path(), name, "a = 2\n");
        assert_ne!(key(), before, "{variable} {name}");
    }
}
