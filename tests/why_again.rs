use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const KETTLE: &str = "rasp-test-kettle";

struct Project {
    dir: tempfile::TempDir,
    bin: tempfile::TempDir,
    home: tempfile::TempDir,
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
        home: tempfile::tempdir().unwrap(),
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
            .env("HOME", self.home.path())
            .env("XDG_STATE_HOME", self.home.path().join("state"))
            .env("LOCALAPPDATA", self.home.path().join("state"))
            .env("NO_COLOR", "1")
            .env("RASP_OFFLINE", "1")
            .env_remove("NODE_ENV")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_NO_CACHE")
            .env_remove("RASP_CACHE_DIR")
            .env_remove("RASP_STRICT");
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
        plan.contains("because rasp knows no earlier run of it\n"),
        "{plan}"
    );
    let shown = project.run("tea");
    let wanted = "\n  ran: rasp knows no earlier run of it\n";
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
        std::fs::remove_dir_all(project.root().join(".rasp/cache/last-lists")).unwrap();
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
fn a_file_that_git_ignores_and_a_step_read_is_named() {
    let config = "[tasks.lint]\nstep = \"lint\"\ncwd = \"web\"\n";
    let files = [
        (".gitignore", "made/\n"),
        ("web/a.py", "A = 1\n"),
        ("web/ruff.toml", "extend = \"made/base.toml\"\n"),
        ("web/made/base.toml", "line-length = 90\n"),
    ];
    let project = project(config, &files);
    project.kept("lint");
    std::thread::sleep(std::time::Duration::from_millis(100));
    project.write("web/made/base.toml", "line-length = 80\n");
    let why = project.planned("lint", "lint")["why"].clone();
    assert_eq!(why[0]["name"], "web/made/base.toml", "{why:#}");
    assert_eq!(why[0]["change"], "changed", "{why:#}");
    let line = "web/made/base.toml changed (`rasp lint` read it in the last run)";
    project.says("lint", line);
}

#[test]
fn a_script_that_the_command_starts_is_named_when_it_is_no_input() {
    let config = "[tasks.tea]\nrun = \"sh build.sh && sh tools/pour.sh\"\ninputs = [\"src/**\"]\n\n[tasks.milk]\nrun = \"true || npm run milk\"\ncwd = \"app\"\ninputs = [\"src/**\"]\n";
    let package = |version: &str, milk: &str| {
        format!("{{ \"version\": \"{version}\", \"scripts\": {{ \"milk\": \"{milk}\" }} }}\n")
    };
    let first = package("1.0.0", "echo one");
    let files = [
        ("src/a.txt", "one\n"),
        ("build.sh", "echo one\n"),
        ("tools/pour.sh", "echo one\n"),
        ("app/package.json", first.as_str()),
        ("app/src/a.txt", "one\n"),
    ];
    let project = project(config, &files);
    project.kept("tea");
    for name in ["build.sh", "tools/pour.sh"] {
        project.write(name, "echo two\n");
        let why = &project.planned("tea", "tea")["why"];
        assert_eq!(why.as_array().unwrap().len(), 1, "{why:#}");
        assert_eq!(why[0]["kind"], "file", "{why:#}");
        project.says(
            "tea",
            &format!("{name} changed (the command or a script of it names it)"),
        );
    }
    project.kept("milk");
    project.write("app/package.json", &package("1.0.1", "echo one"));
    project.kept("milk");
    project.write("app/package.json", &package("1.0.1", "echo two"));
    let line = "app/package.json changed (the command runs its `scripts`)";
    project.says("milk", line);
}

#[test]
fn what_a_task_asks_git_for_is_named() {
    let config = "[tasks.commit]\nrun = \"git rev-parse HEAD\"\ninputs = [\"src/**\"]\n\n[tasks.files]\nrun = \"git ls-files\"\ninputs = [\"src/**\"]\n\n[tasks.tags]\nrun = \"git tag\"\ninputs = [\"src/**\"]\n";
    let project = project(config, &[("src/a.txt", "one\n"), ("other.txt", "one\n")]);
    let git = |args: &[&str]| {
        let done = Command::new("git")
            .args(["-c", "user.name=tea", "-c", "user.email=tea@example.com"])
            .args(args)
            .current_dir(project.root())
            .output()
            .unwrap();
        assert!(done.status.success(), "git {args:?}");
    };
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&["tag", "one"]);
    for task in ["commit", "files", "tags"] {
        project.kept(task);
    }
    git(&["tag", "two"]);
    project.says("tags", "a branch or tag in git changed");
    git(&["add", "other.txt"]);
    project.says("files", "what is staged in git changed");
    git(&["commit", "-q", "-m", "two"]);
    project.says("commit", "the commit changed");
    git(&["checkout", "-q", "-b", "other"]);
    project.says("commit", "the branch that git is on changed");
    let (_, shown) = project.rasp(&["run", "files"]);
    assert!(shown.contains(" cached\n"), "{shown}");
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
    let line = "ruff.toml is new (`rasp lint` may read it)";
    project.says("lint", line);
    project.write("pk/b/z.py", "C = 1\n");
    let line = "pk/b/z.py is new (`rasp lint` looks at the name of every such file)";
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

fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_below(&path));
        } else {
            found.push(path);
        }
    }
    found
}

fn copy(from: &Path, to: &Path) {
    for path in files_below(from) {
        let target = to.join(path.strip_prefix(from).unwrap());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let _ = std::fs::copy(&path, target).unwrap();
    }
}

const SECRETS: &str = "[tasks.tea]\nrun = \"true --password kettle\"\ninputs = [\"conf/**\", \".npmrc\"]\npass_env = [\"CUP\"]\nneeds_env = [\"MILK\"]\nenv = { DB_PASSWORD = \"kettle\" }\n";

fn with_secrets(value: &str) -> Project {
    let config = SECRETS.replace("kettle", value);
    let text = format!("TOKEN={value}\n");
    let files = ["conf/prod.env", "conf/secrets.json", "conf/.env", ".npmrc"];
    let files = files.map(|name| (name, text.as_str()));
    let mut project = project(&config, &files);
    project.write("conf/read.sh", "echo $MILK $SPOON\n");
    for name in ["CUP", "MILK", "SPOON"] {
        project.set(name, value);
    }
    project
}

#[test]
fn what_is_kept_beside_the_results_confirms_no_guess() {
    let kept = |project: &Project| -> Vec<String> {
        let cache = project.root().join(".rasp/cache");
        let files = ["last-runs", "last-lists"].map(|name| files_below(&cache.join(name)));
        let texts = files.iter().flatten();
        texts
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    };
    let numbers = |project: &Project| -> Vec<String> {
        let all = kept(project).join("\n");
        let parts = all.split(|sign: char| !sign.is_ascii_alphanumeric());
        let is_a_digest = |part: &&str| part.len() > 13 && part.bytes().any(|b| b.is_ascii_digit());
        parts.filter(is_a_digest).map(str::to_owned).collect()
    };
    let (one, other) = (with_secrets("hunter2"), with_secrets("hunter2"));
    one.kept("tea");
    other.kept("tea");
    let (ours, theirs) = (numbers(&one), numbers(&other));
    assert!(ours.len() > 20, "{ours:?}");
    let is_a_key = |number: &&String| number.len() == 64;
    for number in ours.iter().filter(|number| !is_a_key(number)) {
        assert!(
            !theirs.contains(number),
            "{number} is the same with another key"
        );
    }
    for text in kept(&one) {
        assert!(!text.contains("hunter2"), "{text}");
    }
}

#[test]
fn a_cache_from_another_machine_tells_no_right_guess_from_a_wrong_one() {
    let project = with_secrets("hunter2");
    project.kept("tea");
    let said = |guess: &str| {
        let guessed = with_secrets(guess);
        copy(
            &project.root().join(".rasp/cache"),
            &guessed.root().join(".rasp/cache"),
        );
        guessed.write("conf/new", "");
        guessed.planned("tea", "tea")["why"].clone()
    };
    let right = said("hunter2");
    assert_eq!(right, said("hunter3"));
    assert_eq!(right[0]["name"], "conf/new");
    assert_ne!(right[0]["change"], "changed");
    assert_eq!(right[1]["kind"], "elsewhere");
    assert_eq!(right.as_array().unwrap().len(), 2, "{right:#}");
}

#[test]
fn a_run_on_another_machine_is_said_once() {
    let config = "[tasks.tea]\nrun = \"cat a\"\ninputs = [\"a\"]\n\n[tasks.milk]\nrun = \"cat a\"\ninputs = [\"a\"]\n\n[pipelines.all]\ntasks = [\"tea\", \"milk\"]\n";
    let mut project = project(config, &[("a", "one\n")]);
    project.kept("all");
    project.home = tempfile::tempdir().unwrap();
    project.write("a", "two\n");
    let line = "an input changed, but rasp cannot say which, because the last run was on another machine, or its key is gone\n";
    let (_, plan) = project.rasp(&["plan", "all"]);
    assert_eq!(plan.matches(line).count(), 1, "{plan}");
    let shown = project.run("all");
    assert_eq!(shown.matches(line).count(), 1, "{shown}");
    project.write("a", "three\n");
    let shown = project.run("all");
    let line = "  ran again: a changed (`a` in `inputs` of ";
    assert_eq!(shown.matches(line).count(), 2, "{shown}");
}

#[test]
fn going_back_to_an_earlier_state_is_the_last_run() {
    let project = project(TEA, &[("src/a.txt", "one\n"), ("src/b.txt", "one\n")]);
    project.kept("tea");
    project.write("src/a.txt", "two\n");
    project.kept("tea");
    project.write("src/a.txt", "one\n");
    project.kept("tea");
    project.write("src/b.txt", "two\n");
    let line = "src/b.txt changed (`src/**` in `inputs` of tea in rasp.toml)";
    project.says("tea", line);
}

#[test]
fn a_file_that_is_left_out_is_not_said_to_be_gone() {
    let config = "[tasks.tea]\nrun = \"cat src/a.txt\"\ninputs = [\"src/**\", \"more/*\"]\n";
    let files = [
        ("src/a.txt", "one\n"),
        ("src/b.txt", "one\n"),
        ("more/c", "one\n"),
    ];
    let project = project(config, &files);
    project.kept("tea");
    project.write(".gitignore", "b.txt\n");
    let line = "src/b.txt does not count any more (an ignore file leaves it out)";
    project.says("tea", line);
    project.write("src/a.txt", "two\n");
    project.kept("tea");
    std::thread::sleep(std::time::Duration::from_millis(20));
    project.write(".gitignore", "");
    let line = "src/b.txt counts now (`src/**` in `inputs` of tea in rasp.toml)";
    project.says("tea", line);
    project.write("rasp.toml", &config.replace(", \"more/*\"", ""));
    let why = &project.planned("tea", "tea")["why"];
    assert_eq!(why[0]["text"], "`tasks.tea.inputs` changed", "{why:#}");
    assert_eq!(why[1]["text"], "more/c does not count any more");
    assert_eq!(why[1]["change"], "left-out");
    let place = "nothing in `inputs` of tea in rasp.toml matches it";
    assert_eq!(why[1]["where"], place);
    project.remove("more/c");
    let why = &project.planned("tea", "tea")["why"];
    assert_eq!(why[1]["text"], "more/c is gone");
    assert_eq!(why[1]["where"], Value::Null, "{why:#}");
}

#[test]
fn settings_that_change_during_a_run_are_compared_with_those_it_began_with() {
    let task = |more: &str| {
        format!(
            "[tasks.tea]\nrun = \"cp next rasp.toml\"\ninputs = [\"src/**\"]\n\n[tasks.milk]\nrun = \"true\"\n{more}"
        )
    };
    let next = task("env = { CUP = \"1\" }\n");
    let project = project(&task(""), &[("src/a", "one\n"), ("next", &next)]);
    let (_, shown) = project.rasp(&["run", "tea"]);
    assert!(shown.contains("changed during the run"), "{shown}");
    let why = &project.planned("tea", "tea")["why"];
    assert_eq!(why[0]["text"], "`tasks.milk.env.CUP` is new", "{why:#}");
    assert_eq!(why.as_array().unwrap().len(), 1, "{why:#}");
}

#[test]
fn a_variable_that_makes_rasp_strict_is_not_blamed_on_compilers() {
    let mut project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    project.set("RASP_STRICT", "1");
    let line = "the variable RASP_STRICT counts now (it makes rasp strict)";
    project.says("tea", line);
}

#[test]
fn every_state_that_buf_compares_with_is_named() {
    let config = "[tasks.lint]\nstep = \"lint\"\n";
    let proto = "syntax = \"proto3\";\n\npackage tea.v1;\n\nmessage Cup {}\n";
    let own = "[lint.protobuf]\nagainst = \"./before\"\n";
    let files = [
        ("a/rasp.toml", own),
        ("a/tea/v1/cup.proto", proto),
        ("a/before/tea/v1/cup.proto", proto),
        ("b/rasp.toml", own),
        ("b/tea/v1/cup.proto", proto),
        ("b/before/tea/v1/cup.proto", proto),
    ];
    let project = project(config, &files);
    drop(project.rasp(&["run", "lint"]));
    project.write("b/before/tea/v1/more.proto", proto);
    let why = project.planned("lint", "lint")["why"].clone();
    let compared: Vec<&Value> = why
        .as_array()
        .unwrap()
        .iter()
        .filter(|reason| reason["kind"] == "compared")
        .collect();
    assert_eq!(compared.len(), 1, "{why:#}");
    let name = compared[0]["name"].as_str().unwrap();
    assert_eq!(name, "`b/before`, which `buf breaking` compares with,");
}

fn workspace(packages: usize, files: usize) -> Project {
    let config = "[tasks.build]\nrun = \"true\"\ncache = true\nworkspaces = true\n";
    let top = "{\"name\": \"top\", \"private\": true, \"workspaces\": [\"pk/*\"]}\n";
    let project = project(config, &[("package.json", top)]);
    for at in 0..packages {
        let needs = if at == 0 {
            "{}"
        } else {
            "{\"p0\": \"workspace:*\"}"
        };
        let text =
            format!("{{\"name\": \"p{at}\", \"version\": \"1.0.0\", \"dependencies\": {needs}}}\n");
        project.write(&format!("pk/p{at}/package.json"), &text);
        for file in 0..files {
            project.write(&format!("pk/p{at}/src/file{file}.js"), "one\n");
        }
    }
    project
}

#[test]
fn the_files_of_a_package_are_kept_once_for_all_that_use_it() {
    let project = workspace(6, 200);
    drop(project.rasp(&["run", "build"]));
    let cache = project.root().join(".rasp/cache");
    let runs = files_below(&cache.join("last-runs"));
    assert_eq!(runs.len(), 6);
    for path in &runs {
        let length = std::fs::metadata(path).unwrap().len();
        assert!(length < 3000, "{length} bytes in {}", path.display());
    }
    let lists = files_below(&cache.join("last-lists"));
    let long = lists
        .iter()
        .filter(|path| std::fs::metadata(path).unwrap().len() > 5000);
    assert_eq!(long.count(), 6, "one list for each package");
    project.write("pk/p0/src/file7.js", "two\n");
    let why = &project.planned("build", "build#p3")["why"];
    assert_eq!(why[0]["text"], "pk/p0/src/file7.js changed", "{why:#}");
    assert_eq!(why[0]["where"], "in a package it depends on");
}

#[test]
fn many_reasons_are_counted_and_not_listed() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    for at in 0..120 {
        project.write(&format!("src/new{at:03}"), "one\n");
    }
    let why = project.planned("tea", "tea")["why"].clone();
    let why = why.as_array().unwrap();
    assert_eq!(why.len(), 51);
    assert_eq!(why[50]["kind"], "more");
    assert_eq!(why[50]["count"], 70);
    let line = "src/new000 is new (`src/**` in `inputs` of tea in rasp.toml), and 119 more";
    project.says("tea", line);
}

#[test]
fn a_task_that_was_renamed_leaves_nothing_behind() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    let cache = project.root().join(".rasp/cache");
    for path in files_below(&cache.join("last-runs"))
        .into_iter()
        .chain(files_below(&cache.join("last-lists")))
    {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(48);
        file.set_modified(long_ago).unwrap();
    }
    project.write("rasp.toml", &TEA.replace("tasks.tea", "tasks.cup"));
    project.kept("cup");
    let runs = files_below(&cache.join("last-runs"));
    assert_eq!(runs.len(), 1, "{runs:?}");
    let text = std::fs::read_to_string(&runs[0]).unwrap();
    assert!(text.contains("\"cup\""), "{text}");
}

#[test]
fn files_outside_of_the_package_are_named_with_the_manifest() {
    let config = "[tasks.tea]\nrun = \"true\"\ncache = true\ncwd = \"app\"\n";
    let files = [
        (
            "app/package.json",
            "{\"name\": \"app\", \"dependencies\": {\"cup\": \"file:../lib/cup\"}}\n",
        ),
        ("app/a.js", "one\n"),
        ("lib/cup/package.json", "{\"name\": \"cup\"}\n"),
        ("lib/cup/cup.js", "one\n"),
    ];
    let project = project(config, &files);
    project.kept("tea");
    project.write("lib/cup/cup.js", "two\n");
    project.says("tea", "lib/cup/cup.js changed (app/package.json names it)");
}

#[test]
fn a_file_outside_of_the_project_is_never_shown_with_its_whole_path() {
    let config = "[tasks.tea]\nrun = \"true\"\ncache = true\n";
    let project = project("", &[("shop/rasp.toml", config)]);
    project.remove("rasp.toml");
    project.write(
        "shop/Cargo.toml",
        "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[dependencies]\ncup = { path = \"../cup\" }\n",
    );
    project.write(
        "cup/Cargo.toml",
        "[package]\nname = \"cup\"\nversion = \"1.0.0\"\n",
    );
    project.write("cup/src/lib.rs", "pub fn a() {}\n");
    let config = project.root().join("shop/rasp.toml");
    let config = config.to_str().unwrap();
    let plan = || {
        project
            .rasp(&["plan", "tea", "--json", "--config", config])
            .1
    };
    drop(project.rasp(&["run", "tea", "--config", config]));
    project.write("cup/src/lib.rs", "pub fn b() {}\n");
    let shown = plan();
    assert!(shown.contains("\"../cup/src/lib.rs changed\""), "{shown}");
    assert!(shown.contains("\"Cargo.toml names it\""), "{shown}");
    let node: Value = serde_json::from_str(&shown).unwrap();
    let why = node["nodes"][0]["why"].to_string();
    assert!(!why.contains(project.root().to_str().unwrap()), "{why}");
}

#[test]
fn a_manifest_that_a_task_rewrites_leads_to_other_folders_in_the_same_run() {
    let config = "[tasks.link]\nrun = \"cp next.json app/package.json\"\ninputs = [\"next.json\"]\noutputs = [\"app/package.json\"]\n\n[tasks.tea]\nrun = \"true\"\ncache = true\ncwd = \"app\"\ndeps = [\"link\"]\n";
    let manifest = |folder: &str| {
        format!("{{\"name\": \"app\", \"dependencies\": {{\"cup\": \"file:../{folder}\"}}}}\n")
    };
    let (red, blue) = (manifest("red"), manifest("blue"));
    let files = [
        ("next.json", red.as_str()),
        ("app/package.json", &red),
        ("app/a.js", "one\n"),
        ("red/package.json", "{\"name\": \"cup\"}\n"),
        ("blue/package.json", "{\"name\": \"cup\"}\n"),
        ("blue/cup.js", "one\n"),
    ];
    let project = project(config, &files);
    project.kept("tea");
    project.write("next.json", &blue);
    let shown = project.run("tea");
    assert!(
        shown.contains("  ran again: app/package.json changed"),
        "{shown}"
    );
    let shown = project.run("tea");
    assert!(shown.contains("(2 cached)"), "{shown}");
    project.write("blue/cup.js", "two\n");
    project.says("tea", "blue/cup.js changed (app/package.json names it)");
}

#[test]
fn a_patch_and_a_manifest_above_are_named() {
    let config = "[tasks.tea]\nrun = \"true\"\ncache = true\ncwd = \"pk/app\"\n";
    let workspace = "packages:\n  - pk/*\npatchedDependencies:\n  cup@1.0.0: patches/cup.patch\n";
    let files = [
        ("package.json", "{\"name\": \"top\", \"private\": true}\n"),
        ("pnpm-workspace.yaml", workspace),
        ("patches/cup.patch", "one\n"),
        (
            "pk/app/package.json",
            "{\"name\": \"app\", \"dependencies\": {\"cup\": \"1.0.0\"}}\n",
        ),
    ];
    let project = project(config, &files);
    project.kept("tea");
    project.write("patches/cup.patch", "two\n");
    let line = "patches/cup.patch changed (pnpm-workspace.yaml names it)";
    project.says("tea", line);
    let files = [
        (
            "pom.xml",
            "<project><artifactId>top</artifactId><version>1</version></project>\n",
        ),
        (
            "pk/app/pom.xml",
            "<project><parent><artifactId>top</artifactId><version>1</version><relativePath>../../pom.xml</relativePath></parent><artifactId>app</artifactId></project>\n",
        ),
    ];
    for (name, text) in files {
        project.write(name, text);
    }
    project.kept("tea");
    project.write(
        "pom.xml",
        "<project><artifactId>top</artifactId><version>1</version><name>t</name></project>\n",
    );
    project.says("tea", "pom.xml changed (pk/app/pom.xml names it)");
}

fn why(project: &Project, task: &str) -> Vec<(String, String)> {
    let why = project.planned(task, task)["why"].clone();
    let why = why.as_array().unwrap().iter();
    why.map(|reason| {
        let place = reason["where"].as_str().unwrap_or_default();
        (
            reason["text"].as_str().unwrap().to_owned(),
            place.to_owned(),
        )
    })
    .collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(text, place)| ((*text).to_owned(), (*place).to_owned()))
        .collect()
}

#[test]
fn a_far_folder_without_a_matching_file_is_named_too() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ncwd = \"box\"\ninputs = [\"a.txt\"]\n";
    let with = r#"{"name":"box","dependencies":{"lib":"file:../lib"}}"#;
    let without = r#"{"name":"box"}"#;
    let files = [
        ("box/a.txt", "a\n"),
        ("lib/n.md", "n\n"),
        ("lib/package.json", r#"{"name":"lib"}"#),
        ("box/package.json", with),
    ];
    let project = project(config, &files);
    project.kept("tea");
    project.write("box/package.json", without);
    let gone = (
        "lib/ does not count any more",
        "no manifest leads to it any more",
    );
    assert_eq!(why(&project, "tea"), pairs(&[gone]));
    project.kept("tea");
    project.write("box/package.json", with);
    project.write("box/a.txt", "b\n");
    let changed = (
        "box/a.txt changed",
        "`a.txt` in `inputs` of tea in rasp.toml",
    );
    let new = ("lib/ counts now", "box/package.json names it");
    assert_eq!(why(&project, "tea"), pairs(&[changed, new]));
}

#[test]
fn a_variable_that_still_counts_for_another_reason_is_not_named() {
    let config =
        "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"src/**\"]\npass_env = [\"RASP_TEST_CUP\"]\n";
    let mut project = project(config, &[("src/a.sh", "echo $RASP_TEST_CUP\n")]);
    project.set("RASP_TEST_CUP", "one");
    project.kept("tea");
    let file = (
        "src/a.sh changed",
        "`src/**` in `inputs` of tea in rasp.toml",
    );
    project.write("src/a.sh", "echo none\n");
    assert_eq!(why(&project, "tea"), pairs(&[file]));
    project.kept("tea");
    project.write("src/a.sh", "echo $RASP_TEST_CUP again\n");
    assert_eq!(why(&project, "tea"), pairs(&[file]));
    project.set("RASP_TEST_CUP", "two");
    let changed = (
        "the variable RASP_TEST_CUP changed",
        "`pass_env` of tea in rasp.toml",
    );
    assert_eq!(why(&project, "tea"), pairs(&[file, changed]));
}

#[test]
fn a_file_that_was_there_and_changed_since_is_not_new() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"a\"]\n";
    let project = project(config, &[("a", "a\n"), ("b", "b\n")]);
    project.kept("tea");
    project.write("b", "b2\n");
    project.write("rasp.toml", &config.replace("[\"a\"]", "[\"a\", \"b\"]"));
    let all = why(&project, "tea");
    assert_eq!(all[1].0, "b counts now", "{all:?}");
}

#[test]
fn a_file_above_the_folder_is_named_with_the_pattern_that_leads_there() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ncwd = \"src\"\ninputs = [\"**/*.txt\", \"../gen/data.txt\"]\n";
    let project = project(config, &[("src/a.txt", "a\n"), ("gen/data.txt", "g\n")]);
    project.kept("tea");
    project.write("gen/data.txt", "g2\n");
    let place = "`../gen/data.txt` in `inputs` of tea in rasp.toml";
    let changed = ("gen/data.txt changed", place);
    assert_eq!(why(&project, "tea"), pairs(&[changed]));
    project.kept("tea");
    project.write("rasp.toml", &config.replace(", \"../gen/data.txt\"", ""));
    let place = "nothing in `inputs` of tea in rasp.toml matches it";
    let all = why(&project, "tea");
    let left = pairs(&[("gen/data.txt does not count any more", place)]);
    assert_eq!(all[1..], left, "{all:?}");
}

#[test]
fn an_empty_table_that_gets_its_first_setting_is_not_gone() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"a\"]\n\n[rules]\n";
    let project = project(config, &[("a", "a\n")]);
    project.kept("tea");
    project.write("rasp.toml", &format!("{config}debug-leftovers = \"off\"\n"));
    let new = pairs(&[("`rules.debug-leftovers` is new", "rasp.toml")]);
    assert_eq!(why(&project, "tea"), new);
    project.kept("tea");
    project.write("rasp.toml", config);
    project.write("a", "b\n");
    let changed = ("a changed", "`a` in `inputs` of tea in rasp.toml");
    let gone = ("`rules.debug-leftovers` is gone", "rasp.toml");
    assert_eq!(why(&project, "tea"), pairs(&[changed, gone]));
}

#[test]
fn a_link_that_leads_out_of_the_project_is_named_when_its_target_goes() {
    let mut project = project("", &[]);
    let repository = std::mem::replace(&mut project.dir, tempfile::tempdir().unwrap());
    project.dir = tempfile::tempdir_in(repository.path()).unwrap();
    let config = "[tasks.look]\nstep = \"lint\"\n\n[rules]\nlinks = \"off\"\n";
    project.write("rasp.toml", config);
    project.write("a.md", "# A\n\n![more](../more/more.png)\n");
    write(&repository.path().join("more/more.png"), "");
    project.kept("look");
    std::fs::remove_file(repository.path().join("more/more.png")).unwrap();
    let all = why(&project, "look");
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(
        all[0].0.ends_with("more.png was added or removed"),
        "{all:?}"
    );
    assert_eq!(all[0].1, "`rasp lint` checks links to it");
}

#[test]
fn a_cache_without_notes_has_earlier_runs() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"a\"]\n\n[tasks.milk]\nrun = \"echo b\"\ninputs = [\"b\"]\n\n[pipelines.all]\ntasks = [\"tea\", \"milk\"]\n";
    let project = project(config, &[("a", "a\n"), ("b", "b\n")]);
    let (_, shown) = project.rasp(&["run", "all"]);
    let line = "no earlier run of any of them is in the cache";
    assert!(shown.contains(line), "{shown}");
    for folder in ["last-runs", "last-lists"] {
        std::fs::remove_dir_all(project.root().join(".rasp/cache").join(folder)).unwrap();
    }
    let shown = project.run("all");
    assert!(!shown.contains(line), "{shown}");
    assert_eq!(shown.matches(" cached\n").count(), 2, "{shown}");
}

#[test]
fn notes_that_were_cut_off_are_written_again_from_a_kept_result() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    for file in files_below(&project.root().join(".rasp/cache/last-runs")) {
        let text = std::fs::read(&file).unwrap();
        std::fs::write(&file, &text[..text.len() - 1]).unwrap();
    }
    project.kept("tea");
    project.write("src/a.txt", "two\n");
    project.says(
        "tea",
        "src/a.txt changed (`src/**` in `inputs` of tea in rasp.toml)",
    );
}

#[cfg(unix)]
#[test]
fn a_key_that_anybody_can_guess_is_replaced() {
    let project = project(TEA, &[("src/a.txt", "one\n")]);
    project.kept("tea");
    let key = project.home.path().join("state/rasp/last-runs.key");
    let is_fine = || {
        std::fs::read_to_string(&key)
            .is_ok_and(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    assert!(is_fine());
    let bad = ["\0".repeat(64), "0".repeat(64), "abc".to_owned()];
    for text in &bad {
        std::fs::write(&key, text).unwrap();
        project.write("src/a.txt", text);
        project.kept("tea");
        assert!(is_fine(), "{text:?} is still the key");
        assert_ne!(&std::fs::read_to_string(&key).unwrap(), text);
    }
    std::fs::remove_file(&key).unwrap();
    std::os::unix::fs::symlink("/nothing/here", &key).unwrap();
    project.write("src/a.txt", "two\n");
    project.kept("tea");
    assert!(is_fine(), "a link to nothing is still the key");
}

#[test]
fn a_passed_variable_that_was_empty_is_named() {
    let config =
        "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"a\"]\npass_env = [\"RASP_TEST_CUP\"]\n";
    let mut project = project(config, &[("a", "a\n")]);
    project.set("RASP_TEST_CUP", "");
    project.kept("tea");
    project.set("RASP_TEST_CUP", "two");
    let changed = (
        "the variable RASP_TEST_CUP changed",
        "`pass_env` of tea in rasp.toml",
    );
    assert_eq!(why(&project, "tea"), pairs(&[changed]));
}

#[test]
fn a_new_name_is_new_and_a_file_that_was_ignored_counts_now() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ninputs = [\"src/**\"]\n";
    let files = [
        ("src/a", "a\n"),
        ("src/log", "one\n"),
        (".gitignore", "log\n"),
    ];
    let project = project(config, &files);
    project.kept("tea");
    std::fs::rename(project.root().join("src/a"), project.root().join("src/b")).unwrap();
    let place = "`src/**` in `inputs` of tea in rasp.toml";
    let renamed = [("src/a is gone", place), ("src/b is new", place)];
    assert_eq!(why(&project, "tea"), pairs(&renamed));
    project.kept("tea");
    project.write("src/log", "two\n");
    project.write(".gitignore", "other\n");
    let counted = ("src/log counts now", place);
    assert_eq!(why(&project, "tea"), pairs(&[counted]));
}

#[test]
fn no_key_is_written_into_the_project() {
    let config = "[tasks.tea]\nrun = \"echo a\"\ncache = true\n";
    let project = project(config, &[("a", "a\n")]);
    let run = || {
        let home = project.root().join("home");
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["run", "tea"])
            .current_dir(project.root())
            .env("HOME", &home)
            .env("XDG_STATE_HOME", home.join("state"))
            .env("LOCALAPPDATA", home.join("state"))
            .env("NO_COLOR", "1")
            .env_remove("RASP_CACHE_DIR")
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let first = run();
    assert!(!first.contains("is not cached"), "{first}");
    assert!(run().contains(" cached\n"));
    assert!(!project.root().join("home/state/rasp").exists());
}

#[test]
fn a_long_rasp_toml_is_not_hashed_again_for_each_task() {
    let config = |cup: &str| -> String {
        let task = |at| format!("[tasks.t{at}]\nrun = \"echo {at} {cup}\"\ninputs = [\"a\"]\n");
        (0..200).map(task).collect::<Vec<_>>().join("\n")
    };
    let project = project(&config("tea"), &[("a", "a\n")]);
    project.kept("t7");
    project.write("rasp.toml", &config("mug"));
    let reasons = why(&project, "t7");
    assert_eq!(reasons[0].0, "`tasks.t7.run` changed", "{reasons:?}");
}
