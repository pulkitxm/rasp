#![cfg(unix)]

#[path = "support/project.rs"]
mod project;

use project::Project;

fn set(project: &Project, env: &[(&str, &str)]) -> String {
    let mut command = project.command(&["run", "tea"]);
    for (name, value) in env {
        _ = command.env(name, value);
    }
    let (code, said) = project::told(&command.output().unwrap());
    assert_eq!(code, 0, "{said}");
    said
}

fn is_cached(said: &str) -> bool {
    said.contains("(1 cached)")
}

fn counts_a_variable(project: &Project, what: &str, name: &str) {
    let green = set(project, &[(name, "40")]);
    assert!(!is_cached(&green), "{what}: {green}");
    let same = set(project, &[(name, "40")]);
    assert!(is_cached(&same), "{what}: {same}");
    let black = set(project, &[(name, "50")]);
    assert!(!is_cached(&black), "{what} gives a wrong cached: {black}");
}

fn task(run: &str) -> Project {
    Project::new(&format!("[tasks.tea]\nrun = '''{run}'''\ncache = true\n"))
}

#[test]
fn every_variable_that_the_command_names_counts() {
    let mut wrong = Vec::new();
    for (run, name) in [
        ("echo $HOME", "HOME"),
        (concat!("echo $", "{COLUMNS:-80}"), "COLUMNS"),
        ("echo $TERM", "TERM"),
        ("echo $FORCE_COLOR", "FORCE_COLOR"),
        ("echo $GIT_AUTHOR_NAME", "GIT_AUTHOR_NAME"),
        ("echo $GIT_COMMIT", "GIT_COMMIT"),
        ("echo $RASP_TEA", "RASP_TEA"),
        ("printenv TEA_HOUSE", "TEA_HOUSE"),
        ("echo ${#TEA_HOUSE}", "TEA_HOUSE"),
        (
            "test -v TEA_HOUSE || true; echo ${TEA_HOUSE+set}",
            "TEA_HOUSE",
        ),
        ("sh -c \"true # process.env.TEA_HOUSE\"", "TEA_HOUSE"),
    ] {
        let project = task(run);
        let first = set(&project, &[(name, "40")]);
        assert!(!is_cached(&first), "{run}: {first}");
        let same = set(&project, &[(name, "40")]);
        assert!(is_cached(&same), "{run}: {same}");
        if is_cached(&set(&project, &[(name, "50")])) {
            wrong.push(run);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn every_variable_that_a_file_names_counts() {
    let mut wrong = Vec::new();
    for (file, text) in [
        (
            "a.js",
            "const { TEA_HOUSE, OTHER } = process.env;\nmodule.exports = TEA_HOUSE;\n",
        ),
        (
            "a.ts",
            "import { z } from \"zod\";\nexport const env = z.object({ TEA_HOUSE: z.string() }).parse(process.env);\n",
        ),
        (
            "b.ts",
            "import { env } from \"node:process\";\nexport const house = env.TEA_HOUSE;\n",
        ),
        ("c.ts", "export const house = Bun.env.TEA_HOUSE;\n"),
        (
            "a.py",
            "import os\nenv = os.environ\nhouse = env[\"TEA_HOUSE\"]\n",
        ),
        ("index.html", "<title>%TEA_HOUSE%</title>\n"),
        (
            "A.java",
            "class A { String house = System.getenv().get(\"TEA_HOUSE\"); }\n",
        ),
        (
            "a.swift",
            "let house = ProcessInfo.processInfo.environment[\"TEA_HOUSE\"]\n",
        ),
        ("a.exs", "System.fetch_env!(\"TEA_HOUSE\")\n"),
        ("b.exs", "System.get_env(\"TEA_HOUSE\")\n"),
        ("pom.xml", "<a>${env.TEA_HOUSE}</a>\n"),
        (
            "a.ps1",
            concat!("Write-Output $env:TEA_HOUSE $", "{env:TEA_HOUSE}\n"),
        ),
        ("a.cmd", "echo %TEA_HOUSE%\n"),
        ("a.zsh", "echo $TEA_HOUSE\n"),
        ("Justfile", "tea:\n  echo $TEA_HOUSE\n"),
        ("nginx.conf.template", "server_name ${TEA_HOUSE};\n"),
        ("run.sh", "printenv TEA_HOUSE\n"),
        ("more.sh", "#!/bin/bash\necho ${!TEA_HOUSE}\n"),
    ] {
        let project = task("true");
        project.write(file, text);
        let first = set(&project, &[("TEA_HOUSE", "green")]);
        assert!(!is_cached(&first), "{file}: {first}");
        let same = set(&project, &[("TEA_HOUSE", "green"), ("TEA_SHOP", "x")]);
        assert!(is_cached(&same), "{file}: {same}");
        if is_cached(&set(&project, &[("TEA_HOUSE", "black")])) {
            wrong.push(file);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_variable_that_a_build_server_sets_for_git_counts_when_a_file_names_it() {
    let project = task("true");
    project.write("a.js", "module.exports = process.env.GIT_COMMIT;\n");
    counts_a_variable(&project, "GIT_COMMIT in a file", "GIT_COMMIT");
}

#[test]
fn a_variable_that_tools_read_on_their_own_counts() {
    let mut wrong = Vec::new();
    for name in [
        "APP_ENV",
        "ASPNETCORE_ENVIRONMENT",
        "BABEL_ENV",
        "CLASSPATH",
        "DJANGO_SETTINGS_MODULE",
        "LC_NUMERIC",
        "LC_TIME",
        "MAKEFLAGS",
        "MIX_ENV",
        "PERL5LIB",
        "SOURCE_DATE_EPOCH",
    ] {
        let project = task("true");
        drop(set(&project, &[(name, "1")]));
        assert!(is_cached(&set(&project, &[(name, "1")])), "{name}");
        if is_cached(&set(&project, &[(name, "2")])) {
            wrong.push(name);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_step_runs_again_when_a_config_at_home_that_its_tool_reads_changes() {
    let mut wrong = Vec::new();
    for (step, file, text, name, config) in [
        (
            "fmt",
            "a.rs",
            "fn main() {\n    a();\n}\n",
            ".config/rustfmt/rustfmt.toml",
            "hard_tabs = true\n",
        ),
        (
            "fmt",
            "b.rs",
            "fn main() {\n    a();\n}\n",
            ".rustfmt.toml",
            "tab_spaces = 2\n",
        ),
    ] {
        let project = Project::new(&format!("[tasks.tea]\nstep = \"{step}\"\n"));
        project.write(file, text);
        let home = project.beside("home");
        std::fs::create_dir_all(home.join(name).parent().unwrap()).unwrap();
        let run = || {
            let mut command = project.command(&["run", "tea"]);
            _ = command.env("HOME", &home).env_remove("XDG_CONFIG_HOME");
            project::told(&command.output().unwrap())
        };
        let (code, said) = run();
        assert_eq!(code, 0, "{said}");
        let (_, said) = run();
        assert!(is_cached(&said), "{name}: {said}");
        std::fs::write(home.join(name), config).unwrap();
        let (code, said) = run();
        if is_cached(&said) {
            wrong.push(name);
        } else {
            assert_eq!(code, 1, "{name}: {said}");
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_step_runs_again_when_a_config_above_the_repository_changes() {
    for (file, text, name, config) in [
        (
            "a.rs",
            "fn main() {\n    a();\n}\n",
            "rustfmt.toml",
            "hard_tabs = true\n",
        ),
        (
            "a.json",
            "{\n  \"a\": {\n    \"b\": 1\n  }\n}\n",
            ".editorconfig",
            "root = true\n[*]\nindent_style = tab\n",
        ),
    ] {
        let project = Project::new("[tasks.tea]\nstep = \"fmt\"\n");
        project.write(file, text);
        assert!(!is_cached(&set(&project, &[])), "{name}");
        assert!(is_cached(&set(&project, &[])), "{name}");
        std::fs::write(project.beside(name), config).unwrap();
        let (code, said) = project.rasp(&["run", "tea"]);
        assert_eq!(code, 1, "{name}: {said}");
    }
}
