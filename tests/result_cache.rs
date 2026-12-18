use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

struct Project {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rasp.toml"), "").unwrap();
        Self {
            dir,
            cache: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.path().join(rel), text).unwrap();
    }

    fn rasp(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(self.path())
            .env("RASP_CACHE_DIR", self.cache.path())
            .env("RASP_NO_DAEMON", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let output = self.rasp(args);
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{error}: {}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        })
    }

    fn rules(&self, args: &[&str]) -> Vec<String> {
        let mut all = vec![args[0], "--format", "json"];
        all.extend(&args[1..]);
        let value = self.json(&all);
        let list = value
            .get("diagnostics")
            .and_then(Value::as_array)
            .cloned()
            .or_else(|| value.as_array().cloned())
            .unwrap_or_default();
        let mut rules: Vec<String> = list
            .iter()
            .filter_map(|d| d.get("rule").and_then(Value::as_str))
            .map(str::to_owned)
            .collect();
        rules.sort();
        rules
    }

    fn cached(&self, tool: &str) -> u64 {
        self.json(&["cache", "stats", "--json"])
            .pointer(&format!("/tools/{tool}/entries"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    }
}

const DASH: &str = "\u{2014}";

#[test]
fn check_results_are_cached_and_follow_content() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    project.write("clean.txt", "fine\n");
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "first run");
    assert!(project.cached("check") >= 2, "every file cached");
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "cached run");
    project.write("notes.txt", "one, two\n");
    assert!(project.rules(&["check"]).is_empty(), "edit seen");
    project.write("clean.txt", &format!("now {DASH} dirty\n"));
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "new finding");
}

#[test]
fn check_cache_follows_config_changes() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "default config");
    project.write("rasp.toml", "[rules]\nno-em-dash = \"off\"\n");
    assert!(project.rules(&["check"]).is_empty(), "rule turned off");
    project.write("rasp.toml", "");
    assert_eq!(project.rules(&["check"]), ["no-em-dash"], "rule back on");
    assert_eq!(
        project.rules(&["check", "--rule", "trailing-whitespace"]),
        Vec::<String>::new(),
        "rule filter is part of the key"
    );
}

#[test]
fn fix_still_applies_after_a_cached_run() {
    let project = Project::new();
    project.write("notes.txt", "trailing   \n");
    assert_eq!(project.rules(&["check"]), ["trailing-whitespace"], "found");
    assert_eq!(project.rules(&["check"]), ["trailing-whitespace"], "cached");
    let output = project.rasp(&["check", "--fix"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(
        std::fs::read_to_string(project.path().join("notes.txt")).unwrap(),
        "trailing\n",
        "fixed on disk"
    );
    assert!(project.rules(&["check"]).is_empty(), "clean afterwards");
}

#[test]
fn spell_cache_follows_config_changes() {
    let project = Project::new();
    let word = ["t", "eh"].concat();
    project.write("notes.md", &format!("{word} end\n"));
    assert_eq!(project.rules(&["spell"]), ["typos"], "typo found");
    assert_eq!(project.rules(&["spell"]), ["typos"], "cached");
    project.write("rasp.toml", "[rules]\ntypos = \"off\"\n");
    assert!(project.rules(&["spell"]).is_empty(), "typos off");
}

#[test]
fn fmt_cache_follows_formatter_config() {
    let project = Project::new();
    project.write("main.js", "function f() {\n  return 1;\n}\n");
    assert!(
        project.rasp(&["fmt", "--check"]).status.success(),
        "formatted"
    );
    assert!(project.rasp(&["fmt", "--check"]).status.success(), "cached");
    assert_eq!(
        project.cached("fmt"),
        2,
        "main.js and rasp.toml cached as clean"
    );
    project.write(".prettierrc", "{ \"useTabs\": true }\n");
    assert!(
        !project.rasp(&["fmt", "--check"]).status.success(),
        "tabs now wanted"
    );
    std::fs::remove_file(project.path().join(".prettierrc")).unwrap();
    project.write("main.js", "function f() { return 1 }\n");
    assert!(
        !project.rasp(&["fmt", "--check"]).status.success(),
        "content change seen"
    );
}

#[test]
fn no_cache_env_skips_the_store() {
    let project = Project::new();
    project.write("notes.txt", "fine\n");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check"])
        .current_dir(project.path())
        .env("RASP_CACHE_DIR", project.cache.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "check ran");
    assert_eq!(project.cached("check"), 0, "nothing stored");
}

#[test]
fn no_cache_env_still_finds_problems() {
    let project = Project::new();
    project.write("notes.md", "An addittion to the docs.\n");
    project.write("todo.txt", "trailing  \n");
    project.write("app.ts", "const  value=1\n");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(project.path())
            .env("RASP_CACHE_DIR", project.cache.path())
            .env("RASP_NO_CACHE", "1")
            .env("RASP_NO_DAEMON", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
    };
    let check = String::from_utf8_lossy(&run(&["check"]).stdout).into_owned();
    assert!(check.contains("trailing-whitespace"), "{check}");
    let spell = String::from_utf8_lossy(&run(&["spell"]).stdout).into_owned();
    assert!(spell.contains("addittion"), "{spell}");
    let fmt = run(&["fmt", "--check"]);
    assert_eq!(
        fmt.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&fmt.stderr)
    );
    assert!(
        String::from_utf8_lossy(&fmt.stdout).contains("app.ts"),
        "{}",
        String::from_utf8_lossy(&fmt.stdout)
    );
    assert_eq!(project.cached("spell"), 0, "nothing stored");
}

#[test]
fn cache_clean_removes_results() {
    let project = Project::new();
    project.write("notes.txt", "fine\n");
    assert!(project.rasp(&["check"]).status.success(), "check ran");
    assert!(project.cached("check") > 0, "stored");
    assert!(
        project.rasp(&["cache", "clean"]).status.success(),
        "cleaned"
    );
    assert_eq!(project.cached("check"), 0, "gone");
}

#[test]
#[cfg(unix)]
fn daemon_serves_checks_and_sees_edits() {
    let project = Project::new();
    project.write("notes.txt", &format!("one {DASH} two\n"));
    let daemon = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(project.path())
            .env("RASP_CACHE_DIR", project.cache.path())
            .output()
            .unwrap()
    };
    let started = daemon(&["daemon", "start"]);
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    assert!(daemon(&["daemon", "status"]).status.success(), "running");
    let rules = |project: &Project| {
        let output = daemon(&["check", "--format", "json"]);
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        let _ = project;
        value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["rule"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(rules(&project), ["no-em-dash"], "daemon finds it");
    project.write("notes.txt", "one, two\n");
    assert!(rules(&project).is_empty(), "daemon sees the edit");
    project.write("notes.txt", &format!("again {DASH}\n"));
    assert_eq!(rules(&project), ["no-em-dash"], "and the next one");
    let status = daemon(&["daemon", "status", "--json"]);
    let status: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert!(
        status["daemon"]["requests"].as_u64().unwrap() >= 3,
        "requests went through the daemon: {status}"
    );
    assert!(daemon(&["daemon", "stop"]).status.success(), "stopped");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!daemon(&["daemon", "status"]).status.success(), "gone");
    assert_eq!(rules(&project), ["no-em-dash"], "local fallback");
}
