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

#[test]
fn dead_code_counts_no_program_of_the_other_files_around_it() {
    let tasks = "[tasks.step-it]\nstep = \"deadcode\"\n\n[tasks.all]\ndeps = [\"step-it\"]\n";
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
        let tasks = "[tasks.step-it]\nstep = \"deadcode\"\n\n[tasks.all]\ndeps = [\"step-it\"]\n";
        write(top, "tea/rasp.toml", tasks);
        let tea = top.join("tea");
        let machine = Machine::new(&[]);
        let before = machine.keys(&tea);
        assert_eq!(machine.keys(&tea), before);
        write(top, other, files[1]);
        let after = machine.keys(&tea);
        assert_eq!(changed(&before, &after), ["step-it"], "{name}");
    }
}
