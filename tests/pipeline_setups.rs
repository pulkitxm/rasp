use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
const INSTALL: &str = "[ -e \"$HOME/bin/deno\" ] || {\n  printf '#!/bin/sh\\necho 1\\n' > \"$HOME/bin/deno\"\n  chmod +x \"$HOME/bin/deno\"\n}\necho tools >> \"$HOME/log\"\n";
const CONFIG: &str = "[tasks.tools]\nsetup = true\ninputs = [\"install.sh\"]\nrun = \"sh install.sh\"\n\n[tasks.check]\ndeps = [\"tools\"]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n";
const PROGRAMS: [&str; 3] = ["deno", "python3", "zig"];

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct Machine {
    folder: tempfile::TempDir,
}

impl Machine {
    fn new(files: &[(&str, &str)]) -> Self {
        let machine = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(machine.home().join("bin")).unwrap();
        std::fs::create_dir_all(machine.project().join(".git")).unwrap();
        for (name, text) in files {
            machine.write(name, text);
        }
        machine
    }

    fn with_the_cache_of(other: &Self, files: &[(&str, &str)]) -> Self {
        let machine = Self::new(files);
        if other.cache().exists() {
            copy(&other.cache(), &machine.cache());
        }
        machine
    }

    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    fn project(&self) -> PathBuf {
        self.folder.path().join("project")
    }

    fn cache(&self) -> PathBuf {
        self.project().join(".rasp/cache")
    }

    fn write(&self, name: &str, text: &str) {
        write(&self.project().join(name), text);
    }

    fn install(&self, name: &str, version: &str) {
        let path = self.home().join("bin").join(name);
        if cfg!(windows) {
            write(&path.with_extension("cmd"), &format!("@echo {version}\r\n"));
            return;
        }
        write(&path, &format!("#!/bin/sh\necho {version}\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[cfg(unix)]
    fn remove(&self, name: &str) {
        std::fs::remove_file(self.home().join("bin").join(name)).unwrap();
    }

    fn rasp(&self, args: &[&str]) -> String {
        self.rasp_with(args, &[])
    }

    fn rasp_with(&self, args: &[&str], env: &[(&str, &str)]) -> String {
        let of_the_system: Vec<PathBuf> = if cfg!(windows) {
            let has_one = |folder: &PathBuf| {
                let mut names = PROGRAMS.iter();
                names.any(|name| {
                    ["", ".exe", ".cmd", ".bat"]
                        .iter()
                        .any(|end| folder.join(format!("{name}{end}")).is_file())
                })
            };
            let path = std::env::var_os("PATH").unwrap();
            std::env::split_paths(&path)
                .filter(|folder| !has_one(folder))
                .collect()
        } else {
            ["/usr/bin", "/bin"].map(PathBuf::from).to_vec()
        };
        let path = std::iter::once(self.home().join("bin")).chain(of_the_system);
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.project())
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("HOME", self.home())
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_CACHE_DIR")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        let [said, errors] = [out.stdout, out.stderr].map(|text| String::from_utf8(text).unwrap());
        said + &errors
    }

    fn planned(&self, target: &str) -> Vec<(String, bool)> {
        let plan = self.rasp(&["plan", target, "--json"]);
        let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
        let nodes = plan["nodes"].as_array().unwrap().iter();
        nodes
            .map(|node| {
                let is_cached = node["status"] == "cached";
                (node["id"].as_str().unwrap().to_owned(), is_cached)
            })
            .collect()
    }

    fn run(&self, target: &str) -> Said {
        let planned = self.planned(target);
        let said = Said(self.rasp(&["run", target]));
        for (task, is_cached) in planned {
            assert_eq!(
                said.is_cached(&task),
                is_cached,
                "the plan says something else about {task}:\n{}",
                said.0
            );
        }
        said
    }

    fn installs(&self) -> usize {
        std::fs::read_to_string(self.home().join("log")).map_or(0, |log| log.lines().count())
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            let _ = std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

struct Said(String);

impl Said {
    fn is_cached(&self, task: &str) -> bool {
        let line = self
            .0
            .lines()
            .find(|line| line.starts_with(['✓', '✗', '-']) && line.split(' ').nth(1) == Some(task))
            .unwrap_or_else(|| panic!("no line for {task} in:\n{}", self.0));
        line.ends_with("cached") || line.ends_with("up to date")
    }

    fn all_ran(&self, tasks: &[&str]) {
        for task in tasks {
            assert!(!self.is_cached(task), "{task} was cached:\n{}", self.0);
        }
        assert!(!self.0.contains("is not cached"), "{}", self.0);
    }

    fn all_cached(&self, tasks: &[&str]) {
        for task in tasks {
            assert!(self.is_cached(task), "{task} ran:\n{}", self.0);
        }
    }

    #[cfg(unix)]
    fn is_not_stored(&self, task: &str) {
        let warning = format!("! {task} is not cached: files it reads changed during the run");
        assert!(self.0.contains(&warning), "{}", self.0);
    }
}

#[cfg(unix)]
const FILES: [(&str, &str); 3] = [
    ("rasp.toml", CONFIG),
    ("install.sh", INSTALL),
    ("check.sh", "deno --version\n"),
];
const BOTH: [&str; 2] = ["tools", "check"];

#[cfg(unix)]
#[test]
fn a_task_behind_an_installing_task_is_cached_with_and_without_the_program() {
    let machine = Machine::new(&FILES);
    machine.run("check").all_ran(&BOTH);
    machine.remove("deno");
    machine.run("check").all_cached(&BOTH);
    assert!(!machine.home().join("bin/deno").exists());
    machine.install("deno", "1");
    machine.run("check").all_cached(&BOTH);
    machine.remove("deno");
    machine.run("check").all_cached(&BOTH);
    assert_eq!(machine.installs(), 1);
}

#[cfg(unix)]
#[test]
fn a_fresh_machine_reuses_the_result_and_does_not_start_the_setup() {
    let first = Machine::new(&FILES);
    first.run("check").all_ran(&BOTH);
    let second = Machine::with_the_cache_of(&first, &FILES);
    second.run("check").all_cached(&BOTH);
    assert_eq!(second.installs(), 0);
    second.write("check.sh", "deno --version\necho more\n");
    second.run("check").all_ran(&BOTH);
    assert_eq!(second.installs(), 1);
    let third = Machine::with_the_cache_of(&second, &FILES);
    third.run("check").all_cached(&BOTH);
}

#[cfg(unix)]
#[test]
fn another_install_script_or_another_variable_of_it_runs_both_again() {
    let first = Machine::new(&FILES);
    first.run("check").all_ran(&BOTH);
    let changed = Machine::with_the_cache_of(&first, &FILES);
    changed.write("install.sh", &INSTALL.replace("echo 1", "echo 2"));
    changed.run("check").all_ran(&BOTH);
    let config = CONFIG.replace("[tasks.check]", "env = { KIND = \"new\" }\n\n[tasks.check]");
    let changed = Machine::with_the_cache_of(&first, &FILES);
    changed.write("rasp.toml", &config);
    changed.run("check").all_ran(&BOTH);
}

#[cfg(unix)]
#[test]
fn a_program_that_is_there_counts_by_what_it_contains() {
    let first = Machine::new(&FILES);
    first.run("check").all_ran(&BOTH);
    let other = Machine::with_the_cache_of(&first, &FILES);
    other.install("deno", "2");
    other.run("check").all_ran(&BOTH);
    other.run("check").all_cached(&["check"]);
    let same = Machine::with_the_cache_of(&first, &FILES);
    same.install("deno", "1");
    same.run("check").all_cached(&BOTH);
}

#[cfg(unix)]
#[test]
fn a_result_of_a_program_that_was_there_before_the_setup_is_not_one_of_the_setup() {
    let first = Machine::new(&FILES);
    first.install("deno", "2");
    first.run("check").all_ran(&BOTH);
    let second = Machine::with_the_cache_of(&first, &FILES);
    second.run("check").all_ran(&BOTH);
}

#[cfg(unix)]
#[test]
fn a_missing_program_without_a_setup_in_front_stays_missing() {
    let config = "[tasks.check]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n";
    let files = [
        ("rasp.toml", config),
        ("check.sh", "deno --version || echo none\n"),
    ];
    let machine = Machine::new(&files);
    machine.run("check").all_ran(&["check"]);
    machine.run("check").all_cached(&["check"]);
    machine.install("deno", "1");
    machine.run("check").all_ran(&["check"]);
}

#[cfg(unix)]
#[test]
fn a_program_that_goes_or_changes_during_a_run_stores_nothing() {
    for change in [
        "rm \"$HOME/bin/deno\"",
        "printf '#!/bin/sh\\necho 7\\n' > \"$HOME/bin/deno\"",
    ] {
        let script = format!("deno --version\n{change}\n");
        let files = [FILES[0], FILES[1], ("check.sh", &script)];
        let first = Machine::new(&files);
        first.run("check").is_not_stored("check");
        let second = Machine::with_the_cache_of(&first, &files);
        second.run("check").is_not_stored("check");

        let script = format!("{change}\necho tools >> \"$HOME/log\"\n# deno is on its way\n");
        let files = [
            FILES[0],
            ("install.sh", &format!("command -v deno\n{script}")),
            ("check.sh", "deno --version || true\n"),
        ];
        let first = Machine::new(&files);
        first.install("deno", "1");
        first.run("check").is_not_stored("tools");
        first.install("deno", "1");
        first.run("check").is_not_stored("tools");
        assert_eq!(first.installs(), 2);
    }
}

#[cfg(unix)]
const TWO: &str = "for name in deno zig; do\n  [ -e \"$HOME/bin/$name\" ] || {\n    printf '#!/bin/sh\\necho 1\\n' > \"$HOME/bin/$name\"\n    chmod +x \"$HOME/bin/$name\"\n  }\ndone\n";

#[cfg(unix)]
#[test]
fn a_setup_that_brings_one_program_beside_one_that_is_there() {
    let files = [
        FILES[0],
        ("install.sh", TWO),
        ("check.sh", "deno --version\nzig version\n"),
    ];
    let first = Machine::new(&files);
    first.install("zig", "1");
    first.run("check").all_ran(&BOTH);
    let same = Machine::with_the_cache_of(&first, &files);
    same.install("zig", "1");
    same.run("check").all_cached(&BOTH);
    assert!(!same.home().join("bin/deno").exists());
    let other = Machine::with_the_cache_of(&first, &files);
    other.install("zig", "2");
    other.run("check").all_ran(&BOTH);
    let neither = Machine::with_the_cache_of(&first, &files);
    let said = Said(neither.rasp(&["run", "check"]));
    said.all_ran(&["tools"]);
    said.all_cached(&["check"]);
}

#[cfg(unix)]
#[test]
fn a_chain_of_two_setups_is_known_by_both() {
    let config = "[tasks.base]\nsetup = true\ninputs = [\"base.sh\"]\nrun = \"sh base.sh\"\n\n[tasks.tools]\nsetup = true\ndeps = [\"base\"]\ninputs = [\"install.sh\"]\nrun = \"sh install.sh\"\n\n[tasks.check]\ndeps = [\"tools\"]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n";
    let base = INSTALL.replace("deno", "zig");
    let install = format!("zig version\n{INSTALL}");
    let files = [
        ("rasp.toml", config),
        ("base.sh", base.as_str()),
        ("install.sh", install.as_str()),
        ("check.sh", "deno --version\nzig version\n"),
    ];
    let all = ["base", "tools", "check"];
    let first = Machine::new(&files);
    first.run("check").all_ran(&all);
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("check").all_cached(&all);
    assert_eq!(second.installs(), 0);
    for (name, text) in [("base.sh", &base), ("install.sh", &install)] {
        let changed = Machine::with_the_cache_of(&first, &files);
        changed.write(name, &format!("{text}# another day\n"));
        changed.run("check").all_ran(&all);
    }
    let with_one = Machine::with_the_cache_of(&first, &files);
    with_one.install("zig", "2");
    with_one.run("check").all_ran(&all);
}

#[cfg(unix)]
#[test]
fn a_setup_task_with_files_it_creates_stays_up_to_date() {
    let config = CONFIG.replace(
        "run = \"sh install.sh\"",
        "creates = [\"made\"]\nrun = \"sh install.sh && echo x > made\"",
    );
    let files = [("rasp.toml", config.as_str()), FILES[1], FILES[2]];
    let first = Machine::new(&files);
    first.run("check").all_ran(&BOTH);
    first.write("check.sh", "deno --version\necho more\n");
    let said = first.run("check");
    said.all_cached(&["tools"]);
    said.all_ran(&["check"]);
    first.remove("deno");
    first.write("check.sh", "deno --version\necho even more\n");
    first.run("check").all_ran(&BOTH);
}

#[cfg(unix)]
#[test]
fn what_follows_a_cached_task_is_cached_as_well() {
    let config = format!(
        "{CONFIG}outputs = [\"made\"]\n\n[tasks.after]\ndeps = [\"check\"]\ninputs = [\"after.sh\"]\nrun = \"sh after.sh\"\n\n[tasks.format]\nstep = \"fmt\"\nargs = [\"a.json\"]\ndeps = [\"tools\"]\ninputs = [\"a.json\"]\n\n[tasks.lint]\nstep = \"lint\"\nargs = [\"a.js\"]\ninputs = [\"a.js\"]\ndeps = [\"tools\"]\n\n[pipelines.ci]\ntasks = [\"after\", \"format\", \"lint\"]\n"
    );
    let files = [
        ("rasp.toml", config.as_str()),
        FILES[1],
        ("check.sh", "deno --version > made\n"),
        ("after.sh", "cat made\n"),
        ("a.js", "export const a = 1;\n"),
        ("a.json", "{}\n"),
    ];
    let all = ["tools", "check", "after", "format", "lint"];
    let first = Machine::new(&files);
    first.run("ci").all_ran(&all);
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("ci").all_cached(&all);
    second.write("after.sh", "cat made made\n");
    let said = second.run("ci");
    said.all_cached(&["check", "format", "lint"]);
    said.all_ran(&["tools", "after"]);
    second.run("ci").all_cached(&all);
    assert_eq!(second.installs(), 1);
}

#[cfg(unix)]
#[test]
fn a_task_behind_a_reused_one_finds_the_program_of_the_setup() {
    let config = format!(
        "{CONFIG}\n[tasks.test]\ndeps = [\"check\"]\ninputs = [\"test.sh\"]\nrun = \"sh test.sh\"\n"
    );
    let install = format!("[ ! -e \"$HOME/broken\" ] || exit 1\n{INSTALL}");
    let files = [
        ("rasp.toml", config.as_str()),
        ("install.sh", install.as_str()),
        FILES[2],
        ("test.sh", "deno --version\n"),
    ];
    let all = ["tools", "check", "test"];
    let first = Machine::new(&files);
    first.run("test").all_ran(&all);
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("test").all_cached(&all);
    assert_eq!(second.installs(), 0);
    second.write("test.sh", "deno --version && echo more\n");
    let said = second.run("test");
    said.all_cached(&["check"]);
    said.all_ran(&["tools", "test"]);
    assert!(said.0.contains("  1\n  more\n"), "{}", said.0);
    second.run("test").all_cached(&all);
    let third = Machine::with_the_cache_of(&first, &files);
    third.write("test.sh", "deno --version && echo more\n");
    write(&third.home().join("broken"), "");
    let said = third.run("test").0;
    for line in ["✗ tools", "✓ check cached", "- test skipped"] {
        assert!(said.contains(line), "{line} is missing:\n{said}");
    }
}

#[cfg(unix)]
#[test]
fn a_program_that_another_task_brings_is_not_one_of_the_setup() {
    let config = "[tasks.slow]\nsetup = true\ninputs = [\"slow.sh\"]\nrun = \"sh slow.sh\"\n\n[tasks.other]\nsetup = true\ninputs = [\"other.sh\", \"name\"]\nrun = \"sh other.sh\"\n\n[tasks.check]\ndeps = [\"slow\"]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n\n[pipelines.ci]\ntasks = [\"other\", \"check\"]\n";
    let files = [
        ("rasp.toml", config),
        (
            "slow.sh",
            "for turn in 1 2 3 4 5 6 7 8 9; do\n  [ -e \"$HOME/there\" ] && exit 0\n  sleep 1\ndone\n",
        ),
        (
            "other.sh",
            "program=$(cat name)o\nprintf '#!/bin/sh\\necho 1\\n' > \"$HOME/bin/$program\"\nchmod +x \"$HOME/bin/$program\"\necho x > \"$HOME/there\"\nsleep 2\n",
        ),
        ("name", "den"),
        ("check.sh", "deno --version || true\n"),
    ];
    let first = Machine::new(&files);
    let said = first.rasp(&["run", "ci", "-j", "4"]);
    assert!(said.contains("3 passed (0 cached)"), "{said}");
    let second = Machine::with_the_cache_of(&first, &files);
    write(&second.home().join("there"), "x\n");
    second.run("check").all_ran(&["slow", "check"]);
}

#[cfg(unix)]
#[test]
fn a_task_behind_a_setup_may_bring_a_program_itself() {
    let config = "[tasks.tools]\nsetup = true\ninputs = [\"tools.sh\"]\nrun = \"sh tools.sh\"\n\n[tasks.own]\ndeps = [\"tools\"]\ninputs = [\"own.sh\"]\nrun = \"sh own.sh\"\n\n[tasks.last]\ndeps = [\"own\"]\ninputs = [\"last.sh\"]\nrun = \"sh last.sh\"\n";
    let own = format!("{INSTALL}deno --version\n");
    let files = [
        ("rasp.toml", config),
        ("tools.sh", "echo nothing\n"),
        ("own.sh", own.as_str()),
        ("last.sh", "deno --version\n"),
    ];
    let all = ["tools", "own", "last"];
    let first = Machine::new(&files);
    first.run("last").all_ran(&all);
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("last").all_cached(&all);
    assert_eq!(second.installs(), 0);
    let other = Machine::with_the_cache_of(&first, &files);
    other.install("deno", "2");
    other.run("last").all_ran(&["own", "last"]);
}

#[cfg(unix)]
#[test]
fn setups_side_by_side_know_what_they_bring() {
    let config = "[tasks.one]\nsetup = true\ninputs = [\"one.sh\"]\nrun = \"sh one.sh\"\n\n[tasks.two]\nsetup = true\ninputs = [\"two.sh\"]\nrun = \"sh two.sh\"\n\n[tasks.check]\ndeps = [\"one\", \"two\"]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n";
    let one = format!("sleep 1\n{INSTALL}");
    let two = format!("{}sleep 2\n", INSTALL.replace("deno", "zig"));
    let files = [
        ("rasp.toml", config),
        ("one.sh", one.as_str()),
        ("two.sh", two.as_str()),
        ("check.sh", "deno --version\nzig version\n"),
    ];
    let all = ["one", "two", "check"];
    let first = Machine::new(&files);
    first.run("check").all_ran(&all);
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("check").all_cached(&all);
    assert_eq!(second.installs(), 0);
}

#[cfg(unix)]
const NEIGHBOURS: &str = "[tasks.one]\nsetup = true\ninputs = [\"one.sh\"]\nrun = \"sh one.sh\"\n\n[tasks.two]\nsetup = true\ninputs = [\"two.sh\"]\nrun = \"sh two.sh\"\n\n[tasks.check]\ndeps = [\"one\"]\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n\n[tasks.last]\ndeps = [\"two\"]\ninputs = [\"last.sh\"]\nrun = \"sh last.sh\"\n\n[pipelines.ci]\ntasks = [\"check\", \"last\"]\n";

#[cfg(unix)]
#[test]
fn a_program_that_a_neighbour_brings_during_a_run_stores_nothing() {
    let two = format!("sleep 0.5\n{INSTALL}");
    let machine = Machine::new(&[
        ("rasp.toml", NEIGHBOURS),
        ("one.sh", "echo one\n"),
        ("two.sh", two.as_str()),
        ("check.sh", "deno --version || echo without\nsleep 1.5\n"),
        ("last.sh", "echo last\n"),
    ]);
    machine.run("ci").is_not_stored("check");
    machine.remove("deno");
    let said = machine.run("ci");
    assert!(!said.is_cached("check"), "{}", said.0);
}

#[cfg(unix)]
#[test]
fn a_program_that_two_setups_side_by_side_name_belongs_to_neither() {
    let two = format!("{INSTALL}sleep 2\n");
    let files = [
        ("rasp.toml", NEIGHBOURS),
        ("one.sh", "echo deno\nsleep 1\n"),
        ("two.sh", two.as_str()),
        ("check.sh", "deno --version\n"),
        ("last.sh", "echo last\n"),
    ];
    let first = Machine::new(&files);
    let said = first.run("ci");
    said.is_not_stored("one");
    said.is_not_stored("two");
    let second = Machine::with_the_cache_of(&first, &files);
    second.write("two.sh", &two.replace("echo 1", "echo 2"));
    let said = second.run("ci");
    assert!(!said.is_cached("check"), "{}", said.0);
}

#[cfg(unix)]
#[test]
fn packages_that_a_setup_brings_are_known_by_it() {
    for (install, check) in [
        (
            "mkdir -p \"$HOME/lib/python3.9/site-packages/tea-1.0.dist-info\"\n# python3\npython3 -V\n",
            "python3 -m tea\n",
        ),
        (
            "mkdir -p node_modules/playwright\necho '{}' > node_modules/playwright/package.json\n",
            "echo playwright\n",
        ),
    ] {
        let files = [
            FILES[0],
            (".gitignore", "node_modules/\n"),
            ("install.sh", install),
            ("check.sh", check),
        ];
        let first = Machine::new(&files);
        first.install("python3", "1");
        first.run("check").all_ran(&BOTH);
        first.run("check").all_cached(&BOTH);
        let second = Machine::with_the_cache_of(&first, &files);
        second.install("python3", "1");
        second.run("check").all_cached(&BOTH);
    }
}

#[cfg(unix)]
#[test]
fn a_failure_forgets_the_result_for_fresh_machines_too() {
    let files = [
        FILES[0],
        FILES[1],
        ("check.sh", "deno --version\n[ ! -e \"$HOME/broken\" ]\n"),
    ];
    for how in ["--no-cache", "--force"] {
        let machine = Machine::new(&files);
        machine.run("check").all_ran(&BOTH);
        machine.remove("deno");
        machine.run("check").all_cached(&BOTH);
        write(&machine.home().join("broken"), "x\n");
        let said = machine.rasp(&["run", "check", how]);
        assert!(said.contains("✗ check"), "{said}");
        std::fs::remove_file(machine.home().join("broken")).unwrap();
        machine.remove("deno");
        machine.run("check").all_ran(&BOTH);
    }
}

#[cfg(windows)]
#[test]
fn a_program_in_any_form_of_windows_is_known_by_the_setup_that_brings_it() {
    for form in ["deno.cmd", "deno.bat", "deno.exe"] {
        for called in ["deno", form] {
            let config = CONFIG.replace("sh check.sh", &format!("sh check.sh && echo {called}"));
            let install = format!(
                "ls ../home/bin | grep -q deno || cat made > ../home/bin/{form}\necho tools >> ../home/log\n"
            );
            let check = format!("echo {called} --version\n");
            let files = [
                ("rasp.toml", config.as_str()),
                ("install.sh", install.as_str()),
                ("made", "@echo 1\r\n"),
                ("check.sh", check.as_str()),
            ];
            let first = Machine::new(&files);
            first.run("check").all_ran(&BOTH);
            first.run("check").all_cached(&BOTH);
            let second = Machine::with_the_cache_of(&first, &files);
            second.run("check").all_cached(&BOTH);
            assert_eq!(second.installs(), 0);
            let other = Machine::with_the_cache_of(&first, &files);
            other.install("deno", "2");
            other.run("check").all_ran(&BOTH);
        }
    }
}

#[cfg(unix)]
const IN_A_PACKAGE: [(&str, &str); 6] = [
    (
        "rasp.toml",
        "[tasks.tools]\nsetup = true\ninputs = [\"install.sh\"]\nrun = \"sh install.sh\"\n\n[tasks.check]\ndeps = [\"tools\"]\ncwd = \"app\"\ninputs = [\"check.sh\"]\nrun = \"sh check.sh\"\n",
    ),
    ("install.sh", INSTALL),
    ("app/check.sh", "deno --version\n"),
    (
        "app/package.json",
        "{ \"name\": \"app\", \"dependencies\": { \"lib\": \"file:../lib\" } }\n",
    ),
    ("lib/package.json", "{ \"name\": \"lib\" }\n"),
    ("lib/a.js", "export const a = 1;\n"),
];

#[cfg(unix)]
#[test]
fn a_command_of_rasp_behind_a_setup_is_reused_on_a_fresh_machine() {
    let install = "#!/bin/sh\nprogram=\"$(cat name)o\"\nprintf '#!/bin/sh\\necho 1\\n' > \"$HOME/bin/$program\"\nchmod +x \"$HOME/bin/$program\"\necho tools >> \"$HOME/log\"\n";
    let setup = "[tasks.tools]\nsetup = true\ninputs = [\"install.sh\"]\nrun = \"sh install.sh\"\n";
    for check in ["run = \"rasp lint\"\ncache = true", "step = \"lint\""] {
        let config = format!("{setup}\n[tasks.check]\ndeps = [\"tools\"]\n{check}\n");
        let files = [
            ("rasp.toml", config.as_str()),
            ("install.sh", install),
            ("name", "den"),
            ("a.ts", "export const a = 1;\n"),
        ];
        let with_rasp = |machine: Machine| {
            let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
            std::os::unix::fs::symlink(rasp, machine.home().join("bin/rasp")).unwrap();
            machine
        };
        let first = with_rasp(Machine::new(&files));
        first.run("check").all_ran(&BOTH);
        first.run("check").all_cached(&BOTH);
        let second = with_rasp(Machine::with_the_cache_of(&first, &files));
        second.run("check").all_cached(&BOTH);
        assert_eq!(second.installs(), 0, "{check}");
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_chooses_a_version_counts_while_the_program_is_missing() {
    for (chooses, says) in [
        (".tool-versions", "echo 1"),
        (".java-version", "java -version || true"),
    ] {
        let install = INSTALL.replace("echo 1", says);
        let chooses = format!("app/{chooses}");
        let files = [
            IN_A_PACKAGE[0],
            ("install.sh", install.as_str()),
            IN_A_PACKAGE[2],
            (chooses.as_str(), "1\n"),
        ];
        let first = Machine::new(&files);
        first.run("check").all_ran(&BOTH);
        let same = Machine::with_the_cache_of(&first, &files);
        same.run("check").all_cached(&BOTH);
        assert_eq!(same.installs(), 0);
        let other = Machine::with_the_cache_of(&first, &files);
        other.write(&chooses, "2\n");
        other.run("check").all_ran(&BOTH);
    }
}

#[cfg(unix)]
#[test]
fn a_build_server_counts_while_the_program_that_starts_node_is_missing() {
    let install = INSTALL.replace("echo 1", "node --version || true");
    let files = [FILES[0], ("install.sh", install.as_str()), FILES[2]];
    let run =
        |machine: &Machine, ci: &str| Said(machine.rasp_with(&["run", "check"], &[("CI", ci)]));
    let first = Machine::new(&files);
    run(&first, "one").all_ran(&BOTH);
    let same = Machine::with_the_cache_of(&first, &files);
    run(&same, "one").all_cached(&BOTH);
    assert_eq!(same.installs(), 0);
    let other = Machine::with_the_cache_of(&first, &files);
    run(&other, "two").all_ran(&["check"]);
}

#[cfg(unix)]
#[test]
fn a_package_that_a_manifest_names_counts_behind_a_setup_on_a_fresh_machine_too() {
    let first = Machine::new(&IN_A_PACKAGE);
    first.run("check").all_ran(&BOTH);
    let second = Machine::with_the_cache_of(&first, &IN_A_PACKAGE);
    second.run("check").all_cached(&BOTH);
    assert_eq!(second.installs(), 0);
    second.write("lib/a.js", "export const a = 2;\n");
    second.run("check").all_ran(&BOTH);
    assert_eq!(second.installs(), 1);
    let third = Machine::with_the_cache_of(&second, &IN_A_PACKAGE);
    third.run("check").all_cached(&BOTH);
    third.write("lib/a.js", "export const a = 2;\n");
    third.run("check").all_cached(&BOTH);
    assert_eq!(third.installs(), 0);
    third.write("lib/a.js", "export const a = 3;\n");
    third.run("check").all_ran(&BOTH);
}

#[cfg(unix)]
#[test]
fn a_manifest_that_changes_behind_a_setup_stores_nothing() {
    let named = "{ \\\"dependencies\\\": { \\\"lib\\\": \\\"file:../other\\\" } }";
    let script = format!("deno --version\necho \"{named}\" > package.json\n");
    let mut files = IN_A_PACKAGE;
    files[2].1 = &script;
    let first = Machine::new(&files);
    first.run("check").is_not_stored("check");
    let second = Machine::with_the_cache_of(&first, &files);
    second.run("check").is_not_stored("check");
    assert_eq!(second.installs(), 1);
}
