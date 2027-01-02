use std::path::Path;
use std::process::Command;

use serde_json::Value;

const NAMES_PROGRAMS: [(&str, &str); 5] = [
    (
        "film.mjs",
        "import { chromium } from \"playwright\";\n\nawait chromium.launch({ channel: \"chrome\" });\n",
    ),
    (
        "build.py",
        "import subprocess\n\nsubprocess.run([\"cmake\", \".\"], check=True)\n",
    ),
    (
        "package.json",
        "{\n  \"name\": \"tea\",\n  \"private\": true,\n  \"scripts\": {\n    \"film\": \"playwright test && node film.mjs\"\n  }\n}\n",
    ),
    ("docs/notes.md", "# Tea\n\nFilm it with Chrome.\n"),
    ("src/a.ts", "export const a = 1;\n"),
];

const COMMANDS: [(&str, &str); 7] = [
    ("check", "rasp check"),
    ("deadcode", "rasp deadcode"),
    (
        "fmt",
        "git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check",
    ),
    ("lint", "rasp lint"),
    ("loc", "rasp loc"),
    ("schema", "rasp schema validate"),
    ("spell", "rasp spell"),
];

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let done = Command::new("git").args(args).current_dir(root).output();
    assert!(done.unwrap().status.success(), "git {args:?}");
}

fn saying(folder: &Path, name: &str, said: &str) {
    write(folder, name, &format!("#!/bin/sh\necho {said}\n"));
    if cfg!(windows) {
        write(folder, &format!("{name}.cmd"), &format!("@echo {said}\r\n"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(folder.join(name), mode).unwrap();
    }
}

struct Machine {
    home: tempfile::TempDir,
}

impl Machine {
    fn new(programs: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().unwrap();
        for (name, said) in programs {
            saying(home.path(), name, said);
        }
        Self { home }
    }

    fn usual(chrome: &str, cmake: &str, node: &str) -> Self {
        Self::new(&[("google-chrome", chrome), ("cmake", cmake), ("node", node)])
    }

    fn path(&self) -> String {
        let rasp = Path::new(env!("CARGO_BIN_EXE_rasp")).parent().unwrap();
        let rest = std::env::var_os("PATH").unwrap();
        let first = [self.home.path().to_path_buf(), rasp.to_path_buf()];
        let folders = first.into_iter().chain(std::env::split_paths(&rest));
        let path = std::env::join_paths(folders).unwrap();
        path.into_string().unwrap()
    }

    fn rasp(&self, root: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        let _ = command
            .args(args)
            .current_dir(root)
            .env("PATH", self.path())
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_OFFLINE", "1")
            .env_remove("BASH_ENV")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("GITHUB_STEP_SUMMARY")
            .env_remove("RASP_CACHE_DIR")
            .envs(env.iter().copied());
        let done = command.output().unwrap();
        let said = String::from_utf8_lossy(&done.stdout).into_owned();
        assert!(
            done.status.success() && !said.is_empty(),
            "{said}{}",
            String::from_utf8_lossy(&done.stderr)
        );
        said
    }

    fn keys_with(&self, root: &Path, env: &[(&str, &str)]) -> Vec<(String, String)> {
        let plan = self.rasp(root, &["plan", "all", "--json"], env);
        let plan: Value = serde_json::from_str(&plan).unwrap();
        let nodes = plan["nodes"].as_array().unwrap().iter();
        nodes
            .filter(|node| node["id"] != "all")
            .map(|node| {
                let text = |name: &str| node[name].as_str().unwrap().to_owned();
                (text("id"), text("key"))
            })
            .collect()
    }

    fn keys(&self, root: &Path) -> Vec<(String, String)> {
        self.keys_with(root, &[])
    }
}

fn changed(before: &[(String, String)], after: &[(String, String)]) -> Vec<String> {
    assert_eq!(before.len(), after.len());
    let pairs = before.iter().zip(after);
    pairs
        .filter(|(before, after)| before != after)
        .map(|(before, _)| before.0.clone())
        .collect()
}

fn project(tasks: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    for (name, text) in NAMES_PROGRAMS {
        write(root, name, text);
    }
    write(root, "rasp.toml", tasks);
    git(root, &["add", "-A"]);
    dir
}

fn all(tasks: &[(String, String)]) -> String {
    let each = tasks.iter();
    let each = each.map(|(name, lines)| format!("[tasks.{name}]\n{lines}\n\n"));
    let text: String = each.collect();
    let names: Vec<String> = tasks
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect();
    text + &format!("[tasks.all]\ndeps = [{}]\n", names.join(", "))
}

fn as_commands_and_steps() -> String {
    let mut tasks = Vec::new();
    for (step, command) in COMMANDS {
        tasks.push((
            format!("run-{step}"),
            format!("run = {command:?}\ncache = true"),
        ));
        tasks.push((format!("step-{step}"), format!("step = \"{step}\"")));
    }
    all(&tasks)
}

fn of_each(steps: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = steps
        .iter()
        .flat_map(|step| [format!("run-{step}"), format!("step-{step}")])
        .collect();
    names.sort();
    names
}

#[test]
fn a_command_of_rasp_counts_only_the_programs_that_its_step_starts() {
    let dir = project(&as_commands_and_steps());
    let root = dir.path();
    let before = Machine::usual("1", "1", "1").keys(root);
    assert_eq!(before.len(), 2 * COMMANDS.len());
    assert_eq!(Machine::usual("1", "1", "1").keys(root), before);
    let none: [String; 0] = [];
    let other_chrome = Machine::usual("2", "1", "1").keys(root);
    assert_eq!(changed(&before, &other_chrome), none);
    let other_cmake = Machine::usual("1", "2", "1").keys(root);
    assert_eq!(changed(&before, &other_cmake), none);
    let other_node = Machine::usual("1", "1", "2").keys(root);
    assert_eq!(changed(&before, &other_node), of_each(&["fmt", "lint"]));
}

#[test]
fn a_command_of_rasp_runs_again_after_every_change_of_the_project() {
    let dir = project(&as_commands_and_steps());
    let root = dir.path();
    let machine = Machine::usual("1", "1", "1");
    let every = of_each(&COMMANDS.map(|(step, _)| step));
    let before = machine.keys(root);
    write(root, "src/a.ts", "export const a = 2;\n");
    let other_file = machine.keys(root);
    assert_eq!(changed(&before, &other_file), every);
    let settings = as_commands_and_steps() + "\n[files]\nexclude = [\"docs/**\"]\n";
    write(root, "rasp.toml", &settings);
    assert_eq!(changed(&other_file, &machine.keys(root)), every);
}

#[test]
fn a_command_runs_again_with_another_git_and_another_xargs() {
    let dir = project(&as_commands_and_steps());
    let root = dir.path();
    let before = Machine::new(&[("xargs", "1")]).keys(root);
    let other = Machine::new(&[("xargs", "2")]).keys(root);
    assert_eq!(changed(&before, &other), ["run-fmt"]);
    #[cfg(unix)]
    {
        let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|folder| folder.join("git"))
            .find(|git| git.is_file())
            .unwrap();
        let with_git = |version: &str| {
            let machine = Machine::new(&[("xargs", "1")]);
            saying(machine.home.path(), "git", version);
            let text = format!("#!/bin/sh\n: {version}\nexec '{}' \"$@\"\n", real.display());
            write(machine.home.path(), "git", &text);
            machine.keys(root)
        };
        let found = changed(&with_git("1"), &with_git("2"));
        assert_eq!(found, ["run-deadcode", "run-fmt", "step-deadcode"]);
    }
}

#[test]
fn a_command_of_rasp_runs_again_when_a_file_that_git_ignores_and_it_read_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    let rules = "{ \"plugins\": [\"import\"], \"rules\": { \"import/named\": \"warn\" } }\n";
    for (name, text) in [
        (
            "rasp.toml",
            "[tasks.it]\nrun = \"rasp lint\"\ncache = true\n",
        ),
        (".gitignore", "made/\n"),
        (".oxlintrc.json", rules),
        ("a.js", "import { one } from \"./made/b.js\";\none();\n"),
        ("made/b.js", "export const one = () => 1;\n"),
    ] {
        write(root, name, text);
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    let machine = Machine::new(&[]);
    let run = || machine.rasp(root, &["run", "it"], &[]);
    let first = run();
    assert!(first.contains("1 passed (0 cached)"), "{first}");
    let same = run();
    assert!(same.contains("1 passed (1 cached)"), "{same}");
    write(root, "made/b.js", "export const two = () => 1;\n");
    let changed = run();
    assert!(changed.contains("1 passed (0 cached)"), "{changed}");
    assert!(changed.contains("import/named"), "{changed}");
}

#[test]
fn a_list_of_the_files_in_git_counts_what_is_staged_and_not_the_commit() {
    let tasks = [
        ("diff", "git diff --stat"),
        (
            "files",
            "git ls-files -z -- '*.ts' | xargs -0 rasp fmt --check",
        ),
        ("others", "git ls-files --others --exclude-standard"),
        ("status", "git status --porcelain"),
        ("tree", "git ls-files --with-tree=HEAD"),
    ];
    let named = tasks.map(|(name, run)| {
        let lines = format!("run = {run:?}\ncache = true");
        (name.to_owned(), lines)
    });
    let dir = project(&all(&named));
    let root = dir.path();
    let machine = Machine::usual("1", "1", "1");
    let commit = || {
        let who = ["-c", "user.name=tea", "-c", "user.email=tea@example.com"];
        let what = ["commit", "-q", "--allow-empty", "-m", "tea"];
        git(root, &[who.as_slice(), what.as_slice()].concat());
    };
    commit();
    let before = machine.keys(root);
    commit();
    let after = machine.keys(root);
    assert_eq!(changed(&before, &after), ["diff", "status", "tree"]);
    git(root, &["rm", "-q", "--cached", "docs/notes.md"]);
    let unstaged = machine.keys(root);
    assert_eq!(changed(&after, &unstaged), tasks.map(|(name, _)| name));
    write(root, "src/a.ts", "export const a = 2;\n");
    let written = machine.keys(root);
    assert_eq!(changed(&unstaged, &written), tasks.map(|(name, _)| name));
}

#[test]
fn another_rasp_on_the_path_is_another_program_and_counts_like_one() {
    let dir = project(&as_commands_and_steps());
    let root = dir.path();
    let runs: Vec<String> = COMMANDS.map(|(step, _)| format!("run-{step}")).to_vec();
    let with = |rasp: &str, chrome: &str| {
        Machine::new(&[("rasp", rasp), ("google-chrome", chrome)]).keys(root)
    };
    let before = with("1", "1");
    assert_eq!(changed(&before, &with("2", "1")), runs);
    assert_eq!(changed(&before, &with("1", "2")), runs);
    let own = Machine::new(&[("google-chrome", "1")]).keys(root);
    assert_eq!(changed(&before, &own), runs);
}

#[cfg(unix)]
#[test]
fn the_same_rasp_behind_a_link_gives_the_same_key() {
    let dir = project(&as_commands_and_steps());
    let root = dir.path();
    let machine = Machine::usual("1", "1", "1");
    let before = machine.keys(root);
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let copy = machine.home.path().join("rasp");
    std::os::unix::fs::symlink(rasp, &copy).unwrap();
    assert_eq!(machine.keys(root), before);
}

#[test]
fn a_folder_on_the_path_that_moves_with_the_task_makes_every_program_count() {
    let dir = project("[tasks.all]\nrun = \"rasp spell\"\ncache = true\n");
    let root = dir.path();
    let [one, other] = ["1", "2"].map(|chrome| Machine::usual(chrome, "1", "1"));
    let key = |machine: &Machine, more: &str| {
        let between = if cfg!(windows) { ";" } else { ":" };
        let path = machine.path() + between + more;
        machine.rasp(root, &["plan", "all", "--json"], &[("PATH", &path)])
    };
    let folder = root.to_str().unwrap();
    assert_eq!(key(&one, folder), key(&other, folder));
    assert_ne!(key(&one, "bin"), key(&other, "bin"));
}

#[test]
fn dead_code_runs_again_when_a_package_around_its_project_changes() {
    for (name, text, other, files) in [
        (
            "package.json",
            "{ \"name\": \"top\", \"private\": true, \"workspaces\": [\"tea\", \"pot\"] }\n",
            "pot/a.ts",
            ["export const a = 1;\n", "import \"../tea/b\";\n"],
        ),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"pot\"]\n",
            "pot/src/lib.rs",
            ["pub fn a() {}\n", "pub fn b() {}\n"],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        git(top, &["init", "-q", "-b", "main"]);
        write(top, name, text);
        write(top, other, files[0]);
        write(top, "tea/b.ts", "export const b = 1;\n");
        let tasks = "[tasks.run-it]\nrun = \"rasp deadcode\"\ncache = true\n\n[tasks.step-it]\nstep = \"deadcode\"\n\n[tasks.all]\ndeps = [\"run-it\", \"step-it\"]\n";
        write(top, "tea/rasp.toml", tasks);
        let tea = top.join("tea");
        let machine = Machine::usual("1", "1", "1");
        let before = machine.keys(&tea);
        assert_eq!(machine.keys(&tea), before);
        write(top, other, files[1]);
        let after = machine.keys(&tea);
        assert_eq!(changed(&before, &after), ["run-it", "step-it"], "{name}");
    }
}

#[test]
fn dead_code_counts_no_program_of_the_other_files_around_it() {
    let tasks = "[tasks.run-it]\nrun = \"rasp deadcode\"\ncache = true\n\n[tasks.step-it]\nstep = \"deadcode\"\n\n[tasks.all]\ndeps = [\"run-it\", \"step-it\"]\n";
    let dir = project(tasks);
    let root = dir.path();
    write(root, "tools/a.go", "package main\n");
    write(root, "tools/a.rb", "puts 1\n");
    let with = |said: &str| {
        let programs = ["bundle", "cmake", "go", "google-chrome", "node", "ruby"];
        Machine::new(&programs.map(|name| (name, said))).keys(root)
    };
    let none: [String; 0] = [];
    assert_eq!(changed(&with("1"), &with("2")), none);
}

const COUNT_EVERYTHING: [&str; 52] = [
    "true",
    "git ls-files",
    "bun run check:types",
    "node build.js",
    "sh check.sh",
    "./check.sh",
    ". ./check.sh && rasp deadcode",
    "rasp $COMMAND",
    "rasp \"${COMMAND}\"",
    "rasp spell $(git ls-files)",
    "rasp spell `git ls-files`",
    "rasp deadcode > report.txt",
    "rasp deadcode 2>&1",
    "rasp spell < names.txt",
    "rasp deadcode | tee report.txt",
    "rasp deadcode &",
    "rasp deadcode && bun test",
    "bun test; rasp deadcode",
    "(rasp deadcode)",
    "{ rasp deadcode; }",
    "! rasp deadcode",
    "if rasp check; then rasp spell; fi",
    "rasp() { google-chrome; }; rasp spell",
    "alias rasp=google-chrome; rasp spell",
    "PATH=bin rasp spell",
    "env rasp spell",
    "eval 'rasp spell'",
    "sh -c 'rasp spell'",
    "./rasp spell",
    "bin/rasp spell",
    ".\\\\rasp.exe spell",
    "C:\\\\tools\\\\rasp.exe spell",
    "cmd /c rasp spell",
    "rasp.cmd spell",
    "npx rasp spell",
    "cd src && rasp spell",
    "rasp run unit",
    "rasp ci",
    "rasp deploy",
    "rasp audit web",
    "rasp files -x node",
    "rasp spell --unknown",
    "rasp spell --config other.toml",
    "rasp spell ../other",
    "rasp spell /other",
    "rasp spell dist",
    "rasp spell *.ts",
    "rasp spell # all",
    "git ls-files --modified | xargs rasp spell",
    "git ls-files | xargs rasp",
    "git ls-files | xargs node",
    "echo src | xargs rasp spell",
];

#[test]
fn a_command_that_may_start_something_else_counts_every_program_that_the_files_name() {
    let mut tasks: Vec<(String, String)> = COUNT_EVERYTHING
        .iter()
        .enumerate()
        .map(|(at, command)| {
            let run = command.replace('"', "\\\"");
            (
                format!("t{at:02}"),
                format!("run = \"{run}\"\ncache = true"),
            )
        })
        .collect();
    tasks.extend(
        [
            ("with-env", "env = { RASP_SHELLCHECK = \"node\" }"),
            ("with-path", "env = { PATH = \"bin\" }"),
            ("with-pwsh", "shell = \"pwsh\""),
        ]
        .map(|(name, more)| {
            let lines = format!("run = \"rasp spell\"\ncache = true\n{more}");
            (name.to_owned(), lines)
        }),
    );
    let dir = project(&all(&tasks));
    let root = dir.path();
    let names: Vec<String> = tasks.into_iter().map(|(name, _)| name).collect();
    let before = Machine::usual("1", "1", "1").keys(root);
    for other in [Machine::usual("2", "1", "1"), Machine::usual("1", "2", "1")] {
        assert_eq!(changed(&before, &other.keys(root)), names);
    }
}

#[test]
fn a_function_or_a_start_file_of_bash_makes_every_program_count() {
    let dir = project(
        "[tasks.plain]\nrun = \"rasp spell\"\ncache = true\n\n[tasks.bash]\nrun = \"rasp spell\"\nshell = \"bash\"\ncache = true\n\n[tasks.all]\ndeps = [\"bash\", \"plain\"]\n",
    );
    let root = dir.path();
    let [one, other] = ["1", "2"].map(|chrome| Machine::usual(chrome, "1", "1"));
    let differ =
        |env: &[(&str, &str)]| changed(&one.keys_with(root, env), &other.keys_with(root, env));
    let none: [String; 0] = [];
    assert_eq!(differ(&[]), none);
    assert_eq!(differ(&[("BASH_ENV", "start.sh")]), ["bash"]);
    let function = ("BASH_FUNC_rasp%%", "() {  google-chrome\n}");
    assert_eq!(differ(&[function]), ["bash", "plain"]);
}

#[test]
fn code_of_the_project_that_rasp_loads_makes_every_program_count() {
    let tasks = "[tasks.fmt-it]\nrun = \"rasp fmt --check\"\ncache = true\n\n[tasks.lint-it]\nrun = \"rasp lint\"\ncache = true\n\n[tasks.spell-it]\nrun = \"rasp spell\"\ncache = true\n\n[tasks.all]\ndeps = [\"fmt-it\", \"lint-it\", \"spell-it\"]\n";
    let [one, other] = ["1", "2"].map(|chrome| Machine::usual(chrome, "1", "1"));
    for (name, text, expected) in [
        (".oxlintrc.json", "{ \"rules\": {} }\n", vec![]),
        (
            "src/.oxlintrc.json",
            "{ \"jsPlugins\": [\"./a.js\"] }\n",
            vec!["lint-it"],
        ),
        ("oxlint.config.ts", "export default {};\n", vec!["lint-it"]),
        (
            "src/rasp.toml",
            "[lint.javascript]\njs_plugins = [\"./a.js\"]\n",
            vec!["lint-it"],
        ),
        (
            "prettier.config.mjs",
            "export default { semi: false };\n",
            vec![],
        ),
        (
            "prettier.config.mjs",
            "export default await make();\n",
            vec!["fmt-it"],
        ),
        ("src/build.rs", "fn main() {}\n", vec!["lint-it"]),
        ("src/a.go", "package a\n", vec!["lint-it"]),
        ("src/a.rb", "puts 1\n", vec!["fmt-it", "lint-it"]),
    ] {
        let dir = project(tasks);
        write(dir.path(), name, text);
        let found = changed(&one.keys(dir.path()), &other.keys(dir.path()));
        assert_eq!(found, expected, "{name}: {text}");
    }
}

#[test]
fn a_file_whose_name_xargs_may_give_as_an_option_makes_every_program_count() {
    let dir = project(
        "[tasks.fmt-it]\nrun = \"git ls-files -z | xargs -0 rasp fmt --check\"\ncache = true\n\n[tasks.all]\ndeps = [\"fmt-it\"]\n",
    );
    let root = dir.path();
    let [one, other] = ["1", "2"].map(|chrome| Machine::usual(chrome, "1", "1"));
    let none: [String; 0] = [];
    assert_eq!(changed(&one.keys(root), &other.keys(root)), none);
    write(root, "--config=other.ts", "export const a = 1;\n");
    assert_eq!(changed(&one.keys(root), &other.keys(root)), ["fmt-it"]);
}

#[test]
fn a_command_of_rasp_in_a_folder_runs_again_when_settings_above_it_change() {
    let dir = project(
        "[tasks.fmt-it]\nrun = \"rasp fmt --check\"\ncwd = \"src\"\ncache = true\n\n[tasks.words]\nrun = \"rasp spell\"\ncwd = \"src\"\ncache = true\n\n[tasks.dead]\nrun = \"rasp deadcode\"\ncwd = \"src\"\ncache = true\n\n[tasks.all]\ndeps = [\"dead\", \"fmt-it\", \"words\"]\n",
    );
    let root = dir.path();
    let machine = Machine::usual("1", "1", "1");
    let before = machine.keys(root);
    write(root, ".editorconfig", "root = true\n");
    let with_settings = machine.keys(root);
    assert_eq!(
        changed(&before, &with_settings),
        ["dead", "fmt-it", "words"]
    );
    write(root, "docs/notes.md", "# Coffee\n");
    assert_eq!(changed(&with_settings, &machine.keys(root)), ["dead"]);
}

#[test]
fn a_command_of_rasp_is_cached_with_another_browser_and_runs_after_a_change() {
    let dir = project(
        "[tasks.words]\nrun = \"rasp spell\"\ncache = true\n\n[tasks.dead]\nstep = \"deadcode\"\nargs = [\"--lang\", \"python\", \"--no-exit-code\"]\n\n[tasks.all]\ndeps = [\"words\", \"dead\"]\n",
    );
    let root = dir.path();
    let run = |chrome: &str| Machine::usual(chrome, "1", "1").rasp(root, &["run", "all"], &[]);
    let first = run("1");
    assert!(first.contains("3 passed (0 cached)"), "{first}");
    let second = run("2");
    assert!(
        second.contains("(2 cached)") || second.contains("(3 cached)"),
        "{second}"
    );
    write(root, "src/a.ts", "export const a = 2;\n");
    let third = run("2");
    assert!(
        !third.contains("words cached") && !third.contains("dead cached"),
        "{third}"
    );
    let plan = Machine::usual("2", "1", "1").rasp(root, &["plan", "dead"], &[]);
    assert!(
        plan.contains("rasp deadcode --lang python --no-exit-code"),
        "{plan}"
    );
}

#[cfg(unix)]
#[test]
fn a_command_of_rasp_starts_no_program_but_the_ones_that_count() {
    const TRAPS: [&str; 24] = [
        "bun",
        "cargo",
        "cc",
        "chromium",
        "cmake",
        "deno",
        "docker",
        "firefox",
        "go",
        "google-chrome",
        "java",
        "jq",
        "make",
        "node",
        "npm",
        "npx",
        "php",
        "playwright",
        "python",
        "python3",
        "ruby",
        "sh",
        "tsc",
        "uv",
    ];
    let dir = project("");
    let root = dir.path();
    let bin = tempfile::tempdir().unwrap();
    let log = bin.path().join("log");
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|git| git.is_file())
        .unwrap();
    for name in TRAPS {
        saying(bin.path(), name, name);
        let text = format!("#!/bin/sh\necho {name} >> '{}'\n", log.display());
        write(bin.path(), name, &text);
    }
    saying(bin.path(), "git", "git");
    let text = format!(
        "#!/bin/sh\necho git >> '{}'\nexec '{}' \"$@\"\n",
        log.display(),
        real.display()
    );
    write(bin.path(), "git", &text);
    for args in [
        vec!["check"],
        vec!["spell"],
        vec!["loc"],
        vec!["env", "check"],
        vec!["schema", "validate"],
        vec!["deadcode", "--no-exit-code"],
        vec!["fmt", "--check"],
        vec!["lint"],
    ] {
        std::fs::write(&log, "").unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(&args)
            .current_dir(root)
            .env("PATH", bin.path())
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_OFFLINE", "1")
            .env("RASP_RUNNING", "unit")
            .output()
            .unwrap();
        assert!(done.status.code().is_some_and(|code| code < 3), "{args:?}");
        let started = std::fs::read_to_string(&log).unwrap();
        let may_start_git = args[0] == "deadcode";
        let others = started
            .lines()
            .filter(|name| !may_start_git || *name != "git");
        let others: Vec<&str> = others.collect();
        assert!(others.is_empty(), "{args:?} started {others:?}");
    }
}

#[test]
fn a_command_over_sql_files_counts_what_chooses_their_dialect() {
    let tasks: Vec<(String, String)> = ["fmt", "lint"]
        .into_iter()
        .flat_map(|step| {
            let inputs = "inputs = [\"db/**\"]";
            [
                (
                    format!("run-{step}"),
                    format!("run = \"rasp {step}\"\n{inputs}"),
                ),
                (
                    format!("step-{step}"),
                    format!("step = \"{step}\"\n{inputs}"),
                ),
            ]
        })
        .collect();
    let dir = project(&all(&tasks));
    let root = dir.path();
    write(root, "db/a.sql", "SELECT 1;\n");
    let machine = Machine::usual("1", "1", "1");
    let before = machine.keys(root);
    assert_eq!(machine.keys(root), before);
    write(
        root,
        "drizzle.config.ts",
        "export default { dialect: \"mysql\", schema: \"./src/a.ts\" };\n",
    );
    let after = machine.keys(root);
    assert_eq!(changed(&before, &after), of_each(&["fmt", "lint"]));
}
