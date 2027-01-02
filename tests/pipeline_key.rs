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

fn counts(project: &Project, what: &str, env: &[(&str, &str)], change: impl FnOnce()) {
    let before = set(project, env);
    assert!(!is_cached(&before), "{what}: {before}");
    let same = set(project, env);
    assert!(is_cached(&same), "{what}: {same}");
    change();
    let after = set(project, env);
    assert!(!is_cached(&after), "{what} gives a wrong cached: {after}");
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
fn a_task_that_asks_git_for_the_commit_runs_again_after_a_commit() {
    let mut wrong = Vec::new();
    for run in [
        "git rev-parse HEAD",
        "git log -1 --format=%s",
        "git describe --always",
        "sh say.sh",
    ] {
        let project = task(run);
        project.write("say.sh", "echo \"$(git rev-parse --short HEAD)\"\n");
        drop(project.commit("Second"));
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{run}");
        drop(project.commit("Third"));
        if is_cached(&set(&project, &[])) {
            wrong.push(run);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_build_that_takes_the_commit_into_its_result_runs_again_after_a_commit() {
    let mut wrong = Vec::new();
    for (file, text) in [
        (
            "vite.config.ts",
            "const commit = execSync(\"git rev-parse --short HEAD\").toString();\n",
        ),
        (
            "build.rs",
            "fn main() {\n    Command::new(\"git\").args([\"rev-parse\", \"HEAD\"]);\n}\n",
        ),
        (
            "setup.py",
            "commit = subprocess.check_output(['git', 'describe', '--tags'])\n",
        ),
        (
            "Makefile",
            "VERSION := $(shell git describe --tags --always)\n",
        ),
    ] {
        let project = task("true");
        project.write(file, text);
        drop(project.commit("Second"));
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{file}");
        drop(project.commit("Third"));
        if is_cached(&set(&project, &[])) {
            wrong.push(file);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_task_that_asks_git_for_a_tag_or_a_branch_runs_again_when_it_changes() {
    let project = task("git describe --tags --always");
    counts(&project, "a tag", &[], || {
        drop(project.git(&["tag", "v1"]));
    });
    let project = task("git branch --show-current");
    counts(&project, "a branch", &[], || {
        drop(project.git(&["switch", "-q", "-c", "tea"]));
    });
    let project = task("git log --format=%s green..HEAD");
    drop(project.git(&["branch", "green"]));
    drop(project.commit("Second"));
    counts(&project, "a branch that the command names", &[], || {
        drop(project.git(&["branch", "-f", "green", "HEAD"]));
    });
    let project = task("git log --format=%s green..HEAD");
    drop(project.git(&["branch", "green"]));
    drop(project.commit("Second"));
    drop(project.git(&["pack-refs", "--all"]));
    counts(&project, "a packed branch", &[], || {
        drop(project.git(&["branch", "-f", "green", "HEAD"]));
        drop(project.git(&["pack-refs", "--all"]));
    });
}

#[test]
fn a_branch_that_a_script_names_counts() {
    let mut wrong = Vec::new();
    for (run, file, text) in [
        ("sh say.sh", "say.sh", "git diff --stat origin/main\n"),
        (
            "sh say.sh",
            "say.sh",
            "BASE=origin/main\ngit log --oneline $BASE\n",
        ),
        ("sh say.sh", "say.sh", "git diff --stat \\\n  origin/main\n"),
        (
            "true",
            "say.ts",
            "execFileSync(\"git\", [\n  \"diff\",\n  \"origin/main\",\n]);\n",
        ),
        (
            "true",
            "say.py",
            "subprocess.run([\"git\", \"rev-list\", base])\n",
        ),
        ("git log --all --format=%s", "a", "a\n"),
        ("git log -1 --format=%D", "a", "a\n"),
        ("git branch --remotes", "a", "a\n"),
        ("git for-each-ref", "a", "a\n"),
        ("git rev-parse HEAD; git status", "a", "a\n"),
    ] {
        let project = task(run);
        project.write(file, text);
        drop(project.commit("Second"));
        drop(project.git(&["update-ref", "refs/remotes/origin/main", "HEAD~1"]));
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{run}: {text}");
        drop(project.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]));
        if is_cached(&set(&project, &[])) {
            wrong.push((run, text));
        }
    }
    assert_eq!(wrong, Vec::new(), "these give a wrong cached");
}

#[test]
fn a_branch_that_no_command_looks_at_does_not_count() {
    for (run, file, text) in [
        ("git rev-parse HEAD", "a", "a\n"),
        ("git log -1 --format=%h -- src", "a", "a\n"),
        ("git status --porcelain", "a", "a\n"),
        (
            "true",
            "say.ts",
            "execSync(\"git rev-parse --short HEAD\", { encoding: \"utf8\" }).toString();\n",
        ),
        (
            "true",
            "build.rs",
            "Command::new(\"git\")\n    .args([\"rev-parse\", \"HEAD\"])\n    .output();\n",
        ),
    ] {
        let project = task(run);
        project.write(file, text);
        drop(project.commit("Second"));
        drop(project.git(&["update-ref", "refs/remotes/origin/main", "HEAD~1"]));
        drop(set(&project, &[]));
        drop(project.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]));
        assert!(is_cached(&set(&project, &[])), "{run}: {text}");
    }
}

#[test]
fn a_git_call_over_several_lines_counts() {
    let mut wrong = Vec::new();
    for (file, text) in [
        (
            "build.rs",
            "Command::new(\"git\")\n    .args([\"rev-parse\", \"HEAD\"])\n    .output();\n",
        ),
        (
            "say.ts",
            "execFileSync(\"git\", [\n  \"rev-parse\",\n  \"HEAD\",\n]);\n",
        ),
    ] {
        let project = task("true");
        project.write(file, text);
        drop(project.commit("Second"));
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{file}");
        drop(project.commit("Third"));
        if is_cached(&set(&project, &[])) {
            wrong.push(file);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_task_that_compares_with_the_index_runs_again_when_the_index_changes() {
    let project = task("git diff --cached --name-only");
    project.write("tea.txt", "green\n");
    counts(&project, "the index", &[], || {
        drop(project.git(&["add", "tea.txt"]));
    });
}

#[test]
fn a_commit_changes_nothing_for_a_task_that_does_not_ask_for_it() {
    let project = task("echo tea");
    project.write("notes.md", "Run git rev-parse HEAD to see it.\n");
    project.write(
        "tests/commit.test.js",
        "execSync(\"git rev-parse HEAD\", { cwd: temporary });\n",
    );
    drop(project.commit("Second"));
    drop(set(&project, &[]));
    drop(project.commit("Third"));
    assert!(is_cached(&set(&project, &[])));
}

#[test]
fn the_script_that_a_command_runs_counts_when_it_is_not_an_input() {
    let mut wrong = Vec::new();
    for (run, file, before, after) in [
        ("sh ./tea.sh", "tea.sh", "echo green\n", "echo black\n"),
        (
            "./tea",
            "tea",
            "#!/bin/sh\necho green\n",
            "#!/bin/sh\necho black\n",
        ),
        (
            "true && . ./tea.sh",
            "tea.sh",
            "echo green\n",
            "echo black\n",
        ),
        (
            "sh -e scripts/tea.sh one",
            "scripts/tea.sh",
            "echo green\n",
            "echo black\n",
        ),
        (
            "make tea",
            "Makefile",
            "tea:\n\t@echo green\n",
            "tea:\n\t@echo black\n",
        ),
    ] {
        let project = Project::new(&format!(
            "[tasks.tea]\nrun = \"{run}\"\ninputs = [\"src/**\"]\n"
        ));
        project.write("src/a", "a\n");
        project.write(file, before);
        executable(&project, file);
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{run}");
        project.write(file, after);
        if is_cached(&set(&project, &[])) {
            wrong.push(run);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

fn executable(project: &Project, file: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let path = project.root().join(file);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_script_of_the_package_that_a_command_runs_counts_when_it_is_not_an_input() {
    let project = Project::new("[tasks.tea]\nrun = \"npm run tea\"\ninputs = [\"src/**\"]\n");
    project.program(
        "npm",
        "exec sh -c \"$(sed -n 's/.*\"tea\": \"\\(.*\\)\".*/\\1/p' package.json)\"\n",
    );
    project.write("src/a", "a\n");
    let package = |version: &str, tea: &str| {
        project.write(
            "package.json",
            &format!("{{\n  \"version\": \"{version}\",\n  \"scripts\": {{\n    \"tea\": \"{tea}\"\n  }}\n}}\n"),
        );
    };
    package("1.0.0", "echo green");
    drop(set(&project, &[]));
    package("1.0.1", "echo green");
    assert!(is_cached(&set(&project, &[])));
    package("1.0.1", "echo black");
    let after = set(&project, &[]);
    assert!(!is_cached(&after), "a wrong cached: {after}");
}

#[test]
fn a_script_that_another_script_starts_counts() {
    for (run, first) in [
        ("sh one.sh", "src/a"),
        ("npm run tea", "package.json"),
        ("sh one.sh", "one.sh"),
    ] {
        let project = Project::new(&format!(
            "[tasks.tea]\nrun = \"{run}\"\ninputs = [\"{first}\"]\n"
        ));
        project.program("npm", "sh two.sh\n");
        project.write("src/a", "a\n");
        project.write("one.sh", "sh ./two.sh\n");
        project.write("two.sh", "echo green\n");
        project.write(
            "package.json",
            "{ \"scripts\": { \"tea\": \"sh two.sh\" } }\n",
        );
        counts(&project, run, &[], || {
            project.write("two.sh", "echo black\n");
        });
    }
}

#[test]
fn a_program_on_the_path_that_the_task_sets_counts() {
    let project = Project::new(
        "[tasks.tea]\nrun = \"brew\"\ninputs = [\"src/**\"]\nenv = { PATH = \"tools:/usr/bin:/bin\" }\n",
    );
    project.write("src/a", "a\n");
    project.write("tools/brew", "#!/bin/sh\necho green\n");
    executable(&project, "tools/brew");
    counts(&project, "a program on the path of the task", &[], || {
        project.write("tools/brew", "#!/bin/sh\necho black\n");
    });
}

#[test]
fn a_file_above_the_folder_of_the_task_that_chooses_its_tools_counts() {
    let mut wrong = Vec::new();
    for (program, file) in [
        ("cargo", "rust-toolchain.toml"),
        ("cargo", ".cargo/config.toml"),
        ("node", ".nvmrc"),
        ("python3", ".python-version"),
        ("node", ".tool-versions"),
    ] {
        let project = Project::new(&format!(
            "[tasks.tea]\nrun = \"{program} tea\"\ncwd = \"app\"\ncache = true\n"
        ));
        project.program(program, "echo tea\n");
        project.write("app/a", "a\n");
        project.write(file, "1\n");
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{file}");
        project.write(file, "2\n");
        if is_cached(&set(&project, &[])) {
            wrong.push(file);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_file_beside_the_task_that_chooses_its_tools_counts_when_it_is_not_an_input() {
    let mut wrong = Vec::new();
    for (program, file) in [
        ("cargo", "rust-toolchain.toml"),
        ("cargo", ".cargo/config.toml"),
        ("node", ".nvmrc"),
        ("node", ".tool-versions"),
    ] {
        let project = Project::new(&format!(
            "[tasks.tea]\nrun = \"{program} tea\"\ninputs = [\"src/**\"]\ncache = true\n"
        ));
        project.program(program, "echo tea\n");
        project.write("src/a", "a\n");
        project.write(file, "1\n");
        drop(set(&project, &[]));
        assert!(is_cached(&set(&project, &[])), "{file}");
        project.write(file, "2\n");
        if is_cached(&set(&project, &[])) {
            wrong.push(file);
        }
    }
    assert_eq!(wrong, Vec::<&str>::new(), "these give a wrong cached");
}

#[test]
fn a_file_above_the_repository_that_chooses_a_tool_counts() {
    let project = task("node tea");
    project.program("node", "echo tea\n");
    counts(&project, ".nvmrc above the repository", &[], || {
        std::fs::write(project.beside(".nvmrc"), "20\n").unwrap();
    });
}

#[test]
fn the_settings_of_cargo_at_home_count() {
    let project = task("cargo tea");
    project.program("cargo", "echo tea\n");
    let home = project.beside("home");
    std::fs::create_dir_all(&home).unwrap();
    let home = home.to_string_lossy().into_owned();
    counts(
        &project,
        "the settings at home",
        &[("CARGO_HOME", home.as_str())],
        || {
            let text = "[build]\nrustflags = [\"-Ctarget-cpu=native\"]\n";
            std::fs::write(project.beside("home/config.toml"), text).unwrap();
        },
    );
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

#[test]
fn what_a_script_that_is_not_an_input_imports_or_starts_counts() {
    let node = "console.log(process.env.TEA_HOUSE);\n";
    let python = "import os\nprint(os.environ.get('TEA_HOUSE'))\n";
    let shell = "echo $TEA_HOUSE\n";
    let mut wrong = Vec::new();
    for (run, files) in [
        (
            "node a.mjs",
            vec![("a.mjs", "import './b.mjs';\n"), ("b.mjs", node)],
        ),
        (
            "node bin/a.cjs",
            vec![
                ("bin/a.cjs", "require('../lib');\n"),
                ("lib/index.js", node),
            ],
        ),
        (
            "python3 a.py",
            vec![("a.py", "import b as c\n"), ("b.py", python)],
        ),
        (
            "python3 a.py",
            vec![
                ("a.py", "from tea.b import os\n"),
                ("tea/__init__.py", ""),
                ("tea/b.py", python),
            ],
        ),
        ("python3 -m tea", vec![("tea/__main__.py", python)]),
        (
            "make tea",
            vec![("Makefile", "tea:\n\t@sh b.sh\n"), ("b.sh", shell)],
        ),
        (
            "sh bin/a.sh",
            vec![
                ("bin/a.sh", "D=$(dirname \"$0\")\nsh \"$D/b.sh\"\n"),
                ("bin/b.sh", shell),
            ],
        ),
        (
            "sh bin/a.sh",
            vec![
                ("bin/a.sh", ". \"$(dirname \"$0\")/../lib/b.sh\"\n"),
                ("lib/b.sh", shell),
            ],
        ),
        (
            "bash a.sh",
            vec![("a.sh", "name=TEA_HOUSE\necho \"${!name}\"\n")],
        ),
        ("sh a.sh", vec![("a.sh", "env | grep ^TEA_ || true\n")]),
    ] {
        let project = Project::new(&format!(
            "[tasks.tea]\nrun = \"{run}\"\ninputs = [\"src/**\"]\n"
        ));
        project.write("src/a", "a\n");
        for (file, text) in &files {
            project.write(file, text);
        }
        let green = [("TEA_HOUSE", "green")];
        drop(set(&project, &green));
        assert!(is_cached(&set(&project, &green)), "{run}: {files:?}");
        if is_cached(&set(&project, &[("TEA_HOUSE", "black")])) {
            wrong.push((run, files));
        }
    }
    assert_eq!(wrong, Vec::new(), "these give a wrong cached");
}
