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
