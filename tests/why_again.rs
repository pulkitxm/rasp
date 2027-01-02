use std::path::Path;
use std::process::Command;

use serde_json::Value;

const KETTLE: &str = "rasp-test-kettle";

struct Project {
    dir: tempfile::TempDir,
    bin: tempfile::TempDir,
    env: Vec<(&'static str, String)>,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn project(config: &str, files: &[(&str, &str)]) -> Project {
    let project = Project {
        dir: tempfile::tempdir().unwrap(),
        bin: tempfile::tempdir().unwrap(),
        env: Vec::new(),
    };
    let done = Command::new("git")
        .args(["init", "-q"])
        .current_dir(project.root())
        .status()
        .unwrap();
    assert!(done.success());
    project.write("rasp.toml", config);
    for (name, text) in files {
        project.write(name, text);
    }
    project
}

impl Project {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, name: &str, text: &str) {
        write(&self.root().join(name), text);
    }

    fn remove(&self, name: &str) {
        std::fs::remove_file(self.root().join(name)).unwrap();
    }

    fn install(&self, name: &str, text: &str) {
        let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        write(&self.bin.path().join(name), text);
    }

    fn set(&mut self, name: &'static str, value: &str) {
        self.env.retain(|(known, _)| *known != name);
        self.env.push((name, value.to_owned()));
    }

    fn rasp(&self, args: &[&str]) -> (Option<i32>, String) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let own = std::iter::once(self.bin.path().to_path_buf());
        let path = std::env::join_paths(own.chain(std::env::split_paths(&path))).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        let _ = command
            .args(args)
            .current_dir(self.root())
            .env("PATH", path)
            .env("NO_COLOR", "1")
            .env("RASP_OFFLINE", "1")
            .env_remove("NODE_ENV")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_NO_CACHE")
            .env_remove("RASP_CACHE_DIR");
        for (name, value) in &self.env {
            let _ = command.env(name, value);
        }
        let out = command.output().unwrap();
        let shown = String::from_utf8_lossy(&out.stdout).into_owned();
        (
            out.status.code(),
            shown + &String::from_utf8_lossy(&out.stderr),
        )
    }

    fn run(&self, task: &str) -> String {
        let (code, shown) = self.rasp(&["run", task]);
        assert_eq!(code, Some(0), "{shown}");
        shown
    }

    fn kept(&self, task: &str) {
        drop(self.rasp(&["run", task]));
        let shown = self.run(task);
        assert!(shown.contains(" cached\n"), "{shown}");
        assert!(!shown.contains("  ran"), "nothing ran: {shown}");
    }

    fn planned(&self, target: &str, id: &str) -> Value {
        let (code, shown) = self.rasp(&["plan", target, "--json"]);
        assert_eq!(code, Some(0), "{shown}");
        let plan: Value = serde_json::from_str(&shown).unwrap();
        let mut nodes = plan["nodes"].as_array().unwrap().iter();
        nodes.find(|node| node["id"] == id).unwrap().clone()
    }

    fn says(&self, task: &str, line: &str) {
        let planned = &self.planned(task, task)["why"];
        let (_, plan) = self.rasp(&["plan", task]);
        let wanted = format!("because {line}\n");
        assert!(plan.contains(&wanted), "{wanted} in {plan}{planned:#}");
        let shown = self.run(task);
        let wanted = format!("\n  ran again: {line}\n");
        assert!(shown.contains(&wanted), "{wanted} in {shown}{planned:#}");
        self.kept(task);
    }
}

const TEA: &str =
    "[tasks.tea]\nrun = \"cat src/a.txt\"\ninputs = [\"src/**\", \"!src/old\", \"conf/*\"]\n";

#[test]
fn a_task_that_runs_for_the_first_time_says_so() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    let (_, plan) = project.rasp(&["plan", "tea"]);
    assert!(
        plan.contains("because no earlier run is in the cache\n"),
        "{plan}"
    );
    let shown = project.run("tea");
    let wanted = "\n  ran: no earlier run is in the cache\n";
    assert!(shown.contains(wanted), "{shown}");
    project.kept("tea");
    assert_eq!(project.planned("tea", "tea")["why"], Value::Array(vec![]));
}

#[test]
fn a_file_that_changed_came_or_went_is_named_with_its_pattern() {
    let project = project(TEA, &[("src/a.txt", "one\n"), ("src/b.txt", "one\n")]);
    project.kept("tea");
    let place = |pattern: &str| format!("(`{pattern}` in `inputs` of tea in rasp.toml)");
    project.write("src/a.txt", "two\n");
    project.says("tea", &format!("src/a.txt changed {}", place("src/**")));
    project.write("conf/new", "one\n");
    project.says("tea", &format!("conf/new is new {}", place("conf/*")));
    project.remove("src/b.txt");
    project.says("tea", &format!("src/b.txt is gone {}", place("src/**")));
    project.write("conf/new", "two\n");
    project.write("src/a.txt", "three\n");
    project.write("src/c.txt", "one\n");
    project.write("src/old/d.txt", "one\n");
    let why = &project.planned("tea", "tea")["why"];
    let names: Vec<&str> = why
        .as_array()
        .unwrap()
        .iter()
        .map(|reason| reason["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["conf/new", "src/a.txt", "src/c.txt"]);
    assert_eq!(why[2]["change"], "new");
    assert_eq!(why[2]["kind"], "file");
    assert_eq!(why[2]["where"], "`src/**` in `inputs` of tea in rasp.toml");
    let line = format!("conf/new changed {}, and 2 more", place("conf/*"));
    project.says("tea", &line);
}

#[test]
fn a_report_holds_every_reason() {
    let project = project(TEA, &[("src/a.txt", "one\n"), ("src/b.txt", "one\n")]);
    project.kept("tea");
    project.write("src/a.txt", "two\n");
    project.write("src/b.txt", "two\n");
    let report = || {
        let (code, shown) = project.rasp(&["run", "tea", "--report", "json=out/r.json"]);
        assert_eq!(code, Some(0), "{shown}");
        let text = std::fs::read_to_string(project.root().join("out/r.json")).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()["tasks"][0]["why"].clone()
    };
    let why = report();
    assert_eq!(why.as_array().unwrap().len(), 2, "{why:#}");
    assert_eq!(why[1]["text"], "src/b.txt changed");
    assert_eq!(report(), Value::Array(vec![]), "taken from the cache");
    let (_, shown) = project.rasp(&["run", "tea", "--force", "--quiet"]);
    assert!(!shown.contains("  ran"), "{shown}");
}

#[test]
fn a_setting_is_named_with_its_file() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    project.write("rasp.toml", &format!("# tea\n{TEA}"));
    project.says(
        "tea",
        "the text of rasp.toml changed, though no setting did",
    );
    project.write("rasp.toml", &format!("{TEA}env = {{ CUP = \"1\" }}\n"));
    project.says("tea", "`tasks.tea.env.CUP` is new (rasp.toml)");
    project.write(
        "rasp.toml",
        &format!("{TEA}\n[tasks.milk]\nrun = \"true\"\n"),
    );
    let why = &project.planned("tea", "tea")["why"];
    assert_eq!(why[0]["name"], "tasks.tea.env.CUP", "{why:#}");
    assert_eq!(why[1]["name"], "tasks.milk.run", "{why:#}");
    assert_eq!(why.as_array().unwrap().len(), 2, "{why:#}");
    project.kept("tea");
    let forget = || {
        std::fs::remove_dir_all(project.root().join(".rasp/cache/last-settings")).unwrap();
    };
    forget();
    project.write("rasp.toml", &format!("{TEA}\n[tasks.milk]\nrun = \"ls\"\n"));
    project.says("tea", "the settings changed");
    forget();
    project.write("rasp.toml", &format!("{TEA}env = {{ CUP = \"2\" }}\n"));
    project.says("tea", "its `env` is new (the settings of tea in rasp.toml)");
}

#[test]
fn a_variable_is_named_and_its_value_never_shown() {
    let task = "[tasks.tea]\nrun = \"cat a.sh\"\ninputs = [\"a.sh\"]\npass_env = [\"CUP\"]\nneeds_env = [\"MILK\"]\n";
    let mut project = project(task, &[("a.sh", "echo $SPOON\n")]);
    for name in ["CUP", "MILK", "SPOON"] {
        project.set(name, "hidden-value-1");
    }
    project.kept("tea");
    project.set("CUP", "hidden-value-2");
    project.says(
        "tea",
        "the variable CUP changed (`pass_env` of tea in rasp.toml)",
    );
    project.set("MILK", "hidden-value-2");
    project.says(
        "tea",
        "the variable MILK changed (`needs_env` of tea in rasp.toml)",
    );
    project.set("SPOON", "hidden-value-2");
    project.says("tea", "the variable SPOON changed (a.sh reads it)");
    project.set("NODE_ENV", "hidden-value-2");
    project.says(
        "tea",
        "the variable NODE_ENV counts now (many programs read it)",
    );
    project.env.retain(|(name, _)| *name != "SPOON");
    let (_, plan) = project.rasp(&["plan", "tea", "--json"]);
    let wanted = "the variable SPOON does not count any more";
    assert!(plan.contains(wanted), "{plan}");
    assert!(!plan.contains("hidden-value"), "{plan}");
    let runs = project.root().join(".rasp/cache/last-runs");
    for entry in std::fs::read_dir(runs).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains("hidden-value"), "{text}");
        let last: Value = serde_json::from_str(&text).unwrap();
        for part in ["passed-variables", "secrets"] {
            let digests = last["parts"][part]["digests"].as_object().unwrap();
            assert!(!digests.is_empty());
            for (name, digest) in digests {
                assert!(digest.as_u64().unwrap() <= 0xffff, "{name} can be guessed");
            }
        }
    }
}

#[test]
fn a_program_is_named_with_what_starts_it() {
    let in_the_command = format!("[tasks.tea]\nrun = \"true {KETTLE}\"\ninputs = [\"src/**\"]\n");
    let tea = project(&in_the_command, &[("src/a.txt", "one\n")]);
    tea.install(KETTLE, "one");
    tea.kept("tea");
    tea.install(KETTLE, "two");
    tea.says(
        "tea",
        &format!("the program {KETTLE} changed (the command of tea in rasp.toml)"),
    );
    let in_a_script = "[tasks.tea]\nrun = \"cat src/boil.sh\"\ninputs = [\"src/**\"]\n";
    let tea = project(in_a_script, &[("src/boil.sh", "magick tea.png cup.png\n")]);
    tea.install("magick", "one");
    tea.kept("tea");
    tea.install("magick", "two");
    tea.says("tea", "the program magick changed (src/boil.sh starts it)");
}

#[test]
fn a_task_that_it_depends_on_is_named() {
    let config = "[tasks.water]\nrun = \"cat water\"\ninputs = [\"water\"]\n\n[tasks.tea]\nrun = \"cat leaf\"\ninputs = [\"leaf\"]\ndeps = [\"water\"]\n\n[tasks.talk]\nrun = \"echo hi\"\n\n[tasks.cup]\nrun = \"cat leaf\"\ninputs = [\"leaf\"]\ndeps = [\"talk\"]\n";
    let project = project(config, &[("water", "one\n"), ("leaf", "one\n")]);
    project.kept("tea");
    project.write("water", "two\n");
    let why = &project.planned("tea", "tea")["why"];
    assert_eq!(why[0]["kind"], "task", "{why:#}");
    assert_eq!(why[0]["name"], "water");
    let shown = project.run("tea");
    for line in [
        "  ran again: water changed (`water` in `inputs` of water in rasp.toml)\n",
        "  ran again: the task water, which it depends on, changed (`deps` of tea in rasp.toml)\n",
    ] {
        assert!(shown.contains(line), "{line} in {shown}");
    }
    let shown = project.run("cup");
    let line = "  ran: nothing is kept of talk, which it depends on\n";
    assert!(shown.contains(line), "{shown}");
    assert_eq!(
        shown.matches("  ran").count(),
        1,
        "talk is never kept: {shown}"
    );
    let why = &project.planned("cup", "talk")["why"];
    assert_eq!(why[0]["kind"], "never", "{why:#}");
}

#[test]
fn a_run_that_failed_or_lost_its_result_is_told_apart() {
    let config = "[tasks.tea]\nrun = \"test ! -f stop && cat a\"\ninputs = [\"a\"]\n";
    let project = project(config, &[("a", "one\n"), ("stop", "")]);
    let (code, shown) = project.rasp(&["run", "tea"]);
    assert_eq!(code, Some(1), "{shown}");
    project.remove("stop");
    project.says("tea", "its last run failed");
    std::fs::remove_dir_all(project.root().join(".rasp/cache/runs")).unwrap();
    project.says("tea", "its kept result is gone or cannot be used");
}

#[test]
fn a_built_in_step_names_the_settings_above_it() {
    let config = "[tasks.lint]\nstep = \"lint\"\ncwd = \"pk/a\"\n";
    let files = [("pk/a/x.py", "A = 1\n"), ("pk/b/y.py", "B = 1\n")];
    let project = project(config, &files);
    project.kept("lint");
    project.write("pk/a/x.py", "A = 2\n");
    let line = "pk/a/x.py changed (`rasp lint` reads every file of its folder)";
    project.says("lint", line);
    project.write("ruff.toml", "[lint]\nignore = [\"F401\"]\n");
    let line = "ruff.toml is new (`rasp lint` reads it as a setting)";
    project.says("lint", line);
    project.write("pk/b/z.py", "C = 1\n");
    let line = "pk/b/z.py is new (`rasp lint` looks at every name of a Python file)";
    project.says("lint", line);
}

#[test]
fn a_file_above_the_folder_of_the_task_is_shown_from_the_project() {
    let config = "[tasks.tea]\nrun = \"cat b\"\ncwd = \"app\"\ninputs = [\"../shared/**\"]\n";
    let project = project(config, &[("app/b", "one\n"), ("shared/deep/a", "one\n")]);
    project.kept("tea");
    project.write("shared/deep/a", "two\n");
    let line = "shared/deep/a changed (`../shared/**` in `inputs` of tea in rasp.toml)";
    project.says("tea", line);
}

#[test]
fn rasp_ci_says_it_too() {
    let config = format!("{TEA}\n[pipelines.ci]\ntasks = [\"tea\"]\n");
    let project = project(&config, &[("src/a.txt", "one\n")]);
    drop(project.rasp(&["ci"]));
    project.write("src/a.txt", "two\n");
    let (code, shown) = project.rasp(&["ci"]);
    assert_eq!(code, Some(0), "{shown}");
    let line = "  ran again: src/a.txt changed (`src/**` in `inputs` of tea in rasp.toml)\n";
    assert!(shown.contains(line), "{shown}");
}
