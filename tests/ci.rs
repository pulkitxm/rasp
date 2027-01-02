#[cfg(unix)]
#[path = "support/ended.rs"]
mod ended;
#[cfg(unix)]
#[path = "support/running.rs"]
mod running;
#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::path::Path;
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    rasp_env(dir, args, &[])
}

fn rasp_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR");
    for (name, value) in env {
        let _ = command.env(name, value);
    }
    command.output().unwrap()
}

fn exits(dir: &Path, args: &[&str], code: i32) -> String {
    let out = rasp(dir, args);
    let shown = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(code), "rasp {args:?}: {shown}");
    shown
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap_or_default()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
    text(&out.stdout).trim().to_owned()
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("ci run ")
        .tempdir()
        .unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "dev@example.com"],
        vec!["config", "user.name", "Dev"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        drop(git(dir.path(), &args));
    }
    dir
}

const CONFIG: &str = "[tasks.unit]\nrun = \"echo ran >> ran.log && cat data.txt\"\nsource = \".github/workflows/ci.yml#tests\"\ncache = true\n\n[tasks.docs]\nrun = \"echo docs\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\", \"docs\"]\nfail_fast = false\n";

fn shop() -> tempfile::TempDir {
    let dir = repo();
    write(dir.path(), "rasp.toml", CONFIG);
    write(dir.path(), "data.txt", "stock\n");
    write(dir.path(), ".gitignore", "ran.log\n");
    drop(git(dir.path(), &["add", "-A"]));
    drop(git(dir.path(), &["commit", "-qm", "start"]));
    dir
}

fn runs(dir: &Path) -> usize {
    read(dir, "ran.log").lines().count()
}

#[test]
fn sums_up_every_task_and_its_time() {
    let dir = shop();
    let out = exits(dir.path(), &["ci"], 0);
    let summary = out.split("\nsummary\n").nth(1).unwrap();
    for (line, name) in summary.lines().zip(["docs", "unit"]) {
        let words: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(words.get(..2), Some([name, "passed"].as_slice()), "{out}");
        assert!(words.last().unwrap().ends_with('s'), "{out}");
    }
    assert!(!out.contains("stock"), "a task that passes is quiet: {out}");
    let out = exits(dir.path(), &["ci", "--force", "--verbose"], 0);
    assert!(out.contains("  stock\n"), "{out}");
}

#[test]
fn a_failure_shows_its_output_and_how_to_run_it_again() {
    let dir = shop();
    std::fs::remove_file(dir.path().join("data.txt")).unwrap();
    let out = exits(dir.path(), &["ci"], 1);
    assert!(out.contains("data.txt"), "the output of the task: {out}");
    assert!(out.contains("docs  passed"), "docs still ran: {out}");
    assert!(
        out.contains("run one again with `rasp ci --job unit`"),
        "{out}"
    );
    let again = exits(dir.path(), &["ci"], 1);
    assert!(
        again.contains("unit  failed"),
        "a failure is never kept: {again}"
    );
    write(dir.path(), "data.txt", "stock\n");
    drop(exits(dir.path(), &["ci"], 0));
}

#[test]
fn the_same_files_are_not_run_twice_even_across_a_commit() {
    let dir = shop();
    let root = dir.path();
    write(root, "jos\u{e9} menu.txt", "tea\n");
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 1, "first run");
    let out = exits(root, &["ci"], 0);
    assert!(out.contains("(2 cached)"), "{out}");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "menu"]));
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 1, "the commit has the files that passed");

    drop(exits(root, &["ci", "--force"], 0));
    assert_eq!(runs(root), 2, "--force");
    drop(exits(root, &["ci", "--no-cache"], 0));
    assert_eq!(runs(root), 3, "--no-cache");
    write(root, "new.txt", "");
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 4, "an untracked file counts");
    write(
        root,
        "rasp.toml",
        &CONFIG.replace("echo docs", "echo papers"),
    );
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 5, "the pipeline itself counts");
}

#[test]
fn looking_at_the_files_leaves_the_index_and_the_repository_alone() {
    let dir = shop();
    let root = dir.path();
    write(root, "staged.txt", "one\n");
    drop(git(root, &["add", "staged.txt"]));
    write(root, "staged.txt", "two\n");
    write(root, "loose.txt", "x\n");
    let state = |root: &Path| {
        (
            git(root, &["status", "--porcelain"]),
            git(root, &["count-objects"]),
            git(root, &["ls-files", "-s"]),
        )
    };
    let before = state(root);
    drop(exits(root, &["ci"], 0));
    assert_eq!(before, state(root), "nothing is staged or stored");
}

#[test]
fn only_the_cache_is_written_beside_what_rasp_keeps_for_a_project() {
    let dir = shop();
    let root = dir.path();
    let names = || {
        let entries = std::fs::read_dir(root.join(".rasp")).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    for command in ["ci", "plan", "ci"] {
        drop(exits(root, &[command], 0));
        assert_eq!(names(), ["cache"], "rasp {command}");
    }

    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    let kept = [".rasp/.capped", ".rasp/deployments/shop/1.bin"];
    for path in kept {
        write(root, path, "kept");
        let file = std::fs::File::options()
            .write(true)
            .open(root.join(path))
            .unwrap();
        file.set_modified(long_ago).unwrap();
    }
    for command in ["ci", "plan"] {
        write(root, "data.txt", command);
        std::fs::remove_dir_all(root.join(".rasp/cache")).unwrap();
        drop(exits(root, &[command], 0));
        for path in kept {
            assert_eq!(read(root, path), "kept", "rasp {command}: {path}");
            let meta = std::fs::metadata(root.join(path)).unwrap();
            assert_eq!(meta.modified().unwrap(), long_ago, "{path}");
        }
        let deployments = std::fs::read_dir(root.join(".rasp/deployments")).unwrap();
        assert_eq!(deployments.count(), 1, "rasp {command}");
    }
}

#[test]
fn a_task_that_changes_the_files_is_run_again() {
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", "");
    drop(exits(root, &["ci"], 0));
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 2, "the files are not the ones that passed");
}

#[test]
fn files_git_was_told_to_ignore_changes_in_are_not_trusted() {
    let dir = shop();
    let root = dir.path();
    drop(git(
        root,
        &["update-index", "--assume-unchanged", "data.txt"],
    ));
    drop(exits(root, &["ci"], 0));
    write(root, "data.txt", "changed\n");
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 2, "git cannot see the change, so it runs");
}

#[test]
fn one_job_can_be_picked_by_task_or_hosted_name() {
    let dir = shop();
    let root = dir.path();
    let out = exits(root, &["ci", "--job", "docs"], 0);
    assert!(!out.contains("unit"), "{out}");
    let out = exits(root, &["ci", "--job", "tests"], 0);
    assert!(out.contains("unit") && !out.contains("docs"), "{out}");
    let out = exits(root, &["ci", "--job", "nope"], 2);
    assert!(out.contains("there are unit, docs"), "{out}");
}

#[test]
fn works_outside_git_and_without_a_pipeline() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.json", "{ \"a\": 1 }\n");
    drop(exits(dir.path(), &["ci"], 0));
    let workflow = "on: push\npermissions: {}\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo a\n";
    write(dir.path(), ".github/workflows/ci.yml", workflow);
    let out = exits(dir.path(), &["ci"], 0);
    assert!(out.contains("`rasp ci import` brings in"), "{out}");
}

#[test]
fn a_pipeline_cannot_start_itself() {
    let dir = repo();
    let config = format!(
        "[tasks.loop]\nrun = '\"{}\" ci'\n\n[pipelines.ci]\ntasks = [\"loop\"]\n",
        env!("CARGO_BIN_EXE_rasp").replace('\\', "/")
    );
    write(dir.path(), "rasp.toml", &config);
    let out = exits(dir.path(), &["ci"], 1);
    assert!(out.contains("starts it again"), "{out}");
}

#[test]
fn a_task_sees_its_own_repository_when_a_hook_names_another_folder() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.top]\nrun = \"cd sub && git rev-parse --show-prefix > ../out.log\"\n\n[pipelines.ci]\ntasks = [\"top\"]\n",
    );
    write(root, "sub/a.txt", "x");
    let out = rasp_env(root, &["ci"], &[("GIT_DIR", ".git")]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stdout));
    assert_eq!(read(root, "out.log").trim(), "sub/", "the folder it is in");
}

#[test]
fn setup_runs_only_when_a_task_needs_it_and_its_inputs_changed() {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", "*.log\ndeps/\n");
    write(root, "lock.txt", "1\n");
    write(root, "src.txt", "1\n");
    write(
        root,
        "rasp.toml",
        "[tasks.install]\nsetup = true\nrun = \"echo x >> install.log && mkdir -p deps && cp lock.txt deps/done\"\ninputs = [\"lock.txt\"]\ncreates = [\"deps/done\"]\n\n[tasks.unit]\ndeps = [\"install\"]\nrun = \"echo x >> unit.log && test -f deps/done\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let count = |file: &str| read(root, file).lines().count();
    drop(exits(root, &["run", "ci"], 0));
    drop(exits(root, &["run", "ci"], 0));
    assert_eq!((count("install.log"), count("unit.log")), (1, 1), "cached");
    write(root, "src.txt", "2\n");
    let out = exits(root, &["run", "ci"], 0);
    assert!(out.contains("install up to date"), "{out}");
    assert_eq!((count("install.log"), count("unit.log")), (1, 2), "source");
    std::fs::remove_dir_all(root.join("deps")).unwrap();
    write(root, "src.txt", "3\n");
    drop(exits(root, &["run", "ci"], 0));
    assert_eq!((count("install.log"), count("unit.log")), (2, 3), "gone");
    write(root, "lock.txt", "2\n");
    drop(exits(root, &["run", "ci"], 0));
    assert_eq!((count("install.log"), count("unit.log")), (3, 4), "lock");
}

#[test]
fn a_bash_task_runs_in_bash() {
    let dir = repo();
    write(
        dir.path(),
        "rasp.toml",
        "[tasks.words]\nshell = \"bash\"\nrun = '''\nlist=(one two)\n[[ ${#list[@]} -eq 2 ]] && echo \"found ${list[1]}\"\n'''\n",
    );
    let out = exits(dir.path(), &["run", "words"], 0);
    assert!(out.contains("found two"), "{out}");
}

#[test]
fn a_script_longer_than_a_shell_on_windows_takes_runs_whole() {
    let dir = tempfile::tempdir().unwrap();
    let words = "one-more-word ".repeat(1500);
    for shell in ["sh", "bash"] {
        let task = |last: &str| {
            let script = format!(
                "count=0\nfor word in {words}; do count=$((count + 1)); done\nprintf '%s\\n' \"$count \\\"h\u{e9}llo\\\" ${{RASP_SCRIPT-unset}}\"\n{last}"
            );
            let config = format!(
                "[tasks.long]\nshell = \"{shell}\"\nrun = '''\n{script}\n'''\n[pipelines.ci]\ntasks = [\"long\"]\n"
            );
            write(dir.path(), "rasp.toml", &config);
        };
        task("sh -c 'echo \"child ${RASP_SCRIPT-unset}\"'");
        let out = exits(dir.path(), &["ci", "--force", "--verbose"], 0);
        assert!(out.contains("1500 \"h\u{e9}llo\" unset"), "{shell}: {out}");
        assert!(out.contains("child unset"), "{shell}: {out}");
        task("exit 3");
        let out = exits(dir.path(), &["ci", "--force"], 1);
        assert!(out.contains("1500 "), "{shell}: {out}");
    }
}

#[test]
fn an_edit_right_after_staging_is_seen() {
    let dir = shop();
    let root = dir.path();
    write(root, "data.txt", "good\n");
    drop(git(root, &["add", "data.txt"]));
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"grep -q good data.txt\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["ci"], 0));
    write(root, "data.txt", "evil\n");
    drop(exits(root, &["ci"], 1));
}

#[test]
fn a_task_that_is_never_cached_runs_every_time() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.message]\nrun = \"git log -1 --format=%s | grep '^feat'\"\n\n[pipelines.ci]\ntasks = [\"message\"]\n",
    );
    drop(git(root, &["add", "."]));
    drop(git(
        root,
        &["commit", "-q", "--allow-empty", "-m", "feat: x"],
    ));
    drop(exits(root, &["ci"], 0));
    drop(git(root, &["commit", "-q", "--amend", "-m", "bad message"]));
    drop(exits(root, &["ci"], 1));
}

#[test]
fn findings_are_shown_on_every_run() {
    let dir = shop();
    let root = dir.path();
    write(root, "a.js", "debugger;\n");
    write(
        root,
        "rasp.toml",
        "[tasks.style]\nstep = \"lint\"\n\n[pipelines.ci]\ntasks = [\"style\"]\n",
    );
    for _ in 0..2 {
        let shown = exits(root, &["ci", "--report", "json=out.json", "--verbose"], 0);
        assert!(shown.contains("no-debugger"), "{shown}");
        assert!(read(root, "out.json").contains("no-debugger"), "the report");
    }
}

#[test]
fn a_failure_takes_back_every_earlier_pass_of_the_same_files() {
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", "broken\n");
    write(
        root,
        "rasp.toml",
        "[tasks.gen]\nrun = \"true\"\ncache = true\n\n[tasks.unit]\nrun = \"test ! -e broken\"\ncache = true\ndeps = [\"gen\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    for args in [
        &["ci", "--job", "unit", "--force"][..],
        &["ci", "--force", "--no-cache"],
        &["ci", "--force"],
    ] {
        drop(std::fs::remove_file(root.join("broken")));
        drop(exits(root, &["ci", "--force"], 0));
        write(root, "broken", "");
        drop(exits(root, args, 1));
        drop(exits(root, &["ci"], 1));
    }
}

#[test]
fn one_job_never_speaks_for_the_pipeline() {
    let dir = shop();
    let root = dir.path();
    write(root, "data.txt", "x\n");
    write(
        root,
        "rasp.toml",
        "[tasks.good]\nrun = \"true\"\ncache = true\n\n[tasks.bad]\nrun = \"false\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"good\", \"bad\"]\n",
    );
    drop(exits(root, &["ci", "--job", "good"], 0));
    let shown = exits(root, &["ci", "--job", "good"], 0);
    assert!(shown.contains("task good: 1 passed (1 cached)"), "{shown}");
    assert!(!shown.contains("pipeline"), "{shown}");
    drop(exits(root, &["ci"], 1));
}

#[test]
fn changes_inside_a_nested_repository_are_seen() {
    let dir = shop();
    let root = dir.path();
    write(root, "sub/a.txt", "good\n");
    let sub = root.join("sub");
    drop(git(&sub, &["init", "-q"]));
    drop(git(&sub, &["config", "user.email", "dev@example.com"]));
    drop(git(&sub, &["config", "user.name", "Dev"]));
    drop(git(&sub, &["add", "."]));
    drop(git(&sub, &["commit", "-q", "-m", "sub"]));
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"grep -q good sub/a.txt\"\ninputs = [\"sub/**\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["ci"], 0));
    write(root, "sub/a.txt", "evil\n");
    drop(exits(root, &["ci"], 1));
}

#[test]
fn a_changed_variable_is_another_run() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"echo $MODE\"\ncache = true\npass_env = [\"MODE\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(git(root, &["add", "."]));
    drop(git(root, &["commit", "-q", "--allow-empty", "-m", "one"]));
    let is_known = |args: &[&str], mode: &str| {
        text(&rasp_env(root, args, &[("MODE", mode)]).stdout).contains("(1 cached)")
    };
    assert!(!is_known(&["ci"], "a"), "the first run");
    assert!(is_known(&["ci"], "a"), "the same run");
    assert!(!is_known(&["ci"], "b"), "another value");
    assert!(!is_known(&["ci", "--affected"], "c"), "a third value");
    assert!(is_known(&["ci", "--affected"], "c"), "the same value");
}

#[test]
fn a_whole_pass_counts_for_the_changed_files_too() {
    let dir = shop();
    let root = dir.path();
    drop(exits(root, &["ci"], 0));
    let shown = exits(root, &["ci", "--affected"], 0);
    assert!(shown.contains("(2 cached)"), "{shown}");
    assert_eq!(runs(root), 1, "one run");
}

#[cfg(unix)]
#[test]
fn a_reader_that_goes_away_does_not_hide_a_failure() {
    use std::process::Stdio;
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"sleep 1; seq 1 90000; exit 1\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("ci")
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(1), "the task failed");
    let out = Command::new("bash")
        .args([
            "-c",
            "set -o pipefail; \"$0\" run ci --report json=r.json | true",
        ])
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "rasp run");
    assert!(root.join("r.json").is_file(), "the report is written");
}

#[cfg(unix)]
#[test]
fn a_process_left_in_the_background_does_not_hold_the_run() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"(for i in $(seq 1 30000); do echo x; sleep 0.02; done) & sleep 600 & echo $! > left.id; echo ready\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let started = std::time::Instant::now();
    let shown = exits(root, &["ci", "--verbose"], 0);
    assert!(started.elapsed().as_secs() < 500, "it waited: {shown}");
    let left = Command::new("kill")
        .arg(read(root, "left.id").trim())
        .status();
    assert!(left.unwrap().success(), "nothing was left");
    assert!(shown.contains("still running"), "{shown}");
}

#[test]
fn a_file_edited_during_the_run_does_not_vouch_for_the_tasks_after_it() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.build]\nrun = \"if [ -f next ]; then mv next src.txt; fi; cp src.txt built.txt\"\ncache = true\ninputs = [\"src.txt\"]\n\n[tasks.unit]\nrun = \"grep -q new built.txt\"\ndeps = [\"build\"]\ncache = true\ninputs = [\"data.txt\"]\n\n[pipelines.ci]\ntasks = [\"build\", \"unit\"]\n",
    );
    write(root, "src.txt", "old\n");
    write(root, "next", "new\n");
    drop(exits(root, &["ci"], 0));
    write(root, "src.txt", "old\n");
    let out = exits(root, &["ci"], 1);
    assert!(!out.contains("unit cached"), "{out}");
}

#[test]
fn files_that_come_and_go_do_not_stop_the_run() {
    let dir = shop();
    let root = dir.path();
    let quick: Vec<String> = (0..12)
        .map(|n| format!("[tasks.quick{n}]\nrun = \"echo {n}\"\ncache = true\n\n"))
        .collect();
    let quick = quick.concat();
    let names: Vec<String> = (0..12).map(|n| format!("\"quick{n}\", ")).collect();
    let names = names.concat();
    write(
        root,
        "rasp.toml",
        &format!(
            "[tasks.busy]\nrun = \"for i in $(seq 1 400); do echo x > tmp$i; rm tmp$i; done\"\n\n{quick}[pipelines.ci]\ntasks = [{names}\"busy\"]\nparallel = 2\n"
        ),
    );
    let out = exits(root, &["ci", "--force"], 0);
    assert!(out.contains("13 passed"), "{out}");
}

#[test]
fn setup_tasks_that_share_what_they_need_are_looked_at_once() {
    let dir = shop();
    let root = dir.path();
    let mut config = String::new();
    for level in 0..30 {
        for side in ["a", "b"] {
            let below = level + 1;
            let needs = if below < 30 {
                format!("deps = [\"a{below}\", \"b{below}\"]\n")
            } else {
                String::new()
            };
            let task = format!(
                "[tasks.{side}{level}]\nrun = \"echo x\"\nsetup = true\ncache = true\ninputs = [\"data.txt\"]\n{needs}\n"
            );
            config.push_str(&task);
        }
    }
    config += "[tasks.unit]\nrun = \"echo x\"\ncache = true\ndeps = [\"a0\", \"b0\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";
    write(root, "rasp.toml", &config);
    let started = std::time::Instant::now();
    drop(exits(root, &["ci"], 0));
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn a_commit_of_all_changes_is_what_the_tasks_see() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"! git diff --cached | grep -q evil\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let bin = env!("CARGO_BIN_EXE_rasp").replace('\\', "/");
    let hook = root.join(".git/hooks/pre-commit");
    write(
        root,
        ".git/hooks/pre-commit",
        &format!("#!/bin/sh\nexec '{bin}' ci\n"),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    drop(git(root, &["commit", "--no-verify", "-aqm", "config"]));
    assert!(hook.is_file(), "the hook");
    write(root, "data.txt", "evil\n");
    let out = Command::new("git")
        .args(["commit", "-aqm", "evil"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(!out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn a_setup_behind_a_plain_task_is_left_alone_when_all_is_cached() {
    let dir = repo();
    let root = dir.path();
    write(root, ".gitignore", "*.log\n");
    write(
        root,
        "rasp.toml",
        "[tasks.gen]\nrun = \"echo gen\"\ncache = true\n\n[tasks.install]\nrun = \"echo x >> install.log\"\nsetup = true\ndeps = [\"gen\"]\n\n[tasks.unit]\nrun = \"echo unit\"\ncache = true\ndeps = [\"install\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["run", "ci"], 0));
    assert!(
        exits(root, &["plan", "ci"], 0).contains("0 would run"),
        "plan"
    );
    drop(exits(root, &["run", "ci"], 0));
    assert_eq!(read(root, "install.log").lines().count(), 1, "one install");
}

#[test]
fn a_setup_without_inputs_counts_every_file() {
    let dir = repo();
    let root = dir.path();
    write(root, "src/a.txt", "a\n");
    write(root, "lock.txt", "one\n");
    write(
        root,
        "rasp.toml",
        "[tasks.install]\nrun = \"cat lock.txt\"\nsetup = true\n\n[tasks.unit]\nrun = \"grep -q one lock.txt\"\ninputs = [\"src/**\"]\ndeps = [\"install\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["run", "ci"], 0));
    write(root, "lock.txt", "two\n");
    drop(exits(root, &["run", "ci"], 1));
}

#[test]
fn a_pipeline_of_many_tasks_can_start_them() {
    use std::fmt::Write as _;
    let dir = repo();
    let root = dir.path();
    let mut config = String::new();
    let mut names = Vec::new();
    for number in 0..1700 {
        let name = format!("{}{number:05}", "a-long-name-".repeat(7));
        let run = if number == 0 { "run = \"true\"\n" } else { "" };
        writeln!(config, "[tasks.{name}]\n{run}").unwrap();
        names.push(format!("\"{name}\""));
    }
    writeln!(config, "[pipelines.many]\ntasks = [{}]", names.join(", ")).unwrap();
    write(root, "rasp.toml", &config);
    drop(exits(root, &["run", "many", "--quiet"], 0));
}

#[test]
fn a_change_the_ignore_files_hide_is_seen_when_git_tracks_the_file() {
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", ".rasp/\n*.log\n");
    write(root, ".ignore", "listed.txt\n");
    write(root, "forced.log", "good\n");
    write(root, "listed.txt", "good\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"grep -q good forced.log && grep -q good listed.txt\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(git(root, &["add", "-Af", "forced.log", "listed.txt"]));
    drop(exits(root, &["ci"], 0));
    assert!(exits(root, &["ci"], 0).contains("cached"), "unchanged");
    for file in ["forced.log", "listed.txt"] {
        write(root, file, "bad\n");
        drop(exits(root, &["ci"], 1));
        write(root, file, "good\n");
        drop(exits(root, &["ci"], 0));
    }
}

#[test]
fn a_pass_over_files_that_changed_meanwhile_is_not_kept() {
    let dir = shop();
    let root = dir.path();
    write(root, "data.txt", "bad\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"if [ -e go ]; then echo good > data.txt; fi; grep -q good data.txt\"\ncache = true\ninputs = [\"data.txt\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    write(root, "go", "");
    drop(exits(root, &["ci"], 0));
    std::fs::remove_file(root.join("go")).unwrap();
    write(root, "data.txt", "bad\n");
    drop(exits(root, &["ci"], 1));
}

#[cfg(unix)]
#[test]
fn a_script_that_can_no_longer_run_is_not_a_cached_pass() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = shop();
    let root = dir.path();
    let mode = |mode: u32| {
        std::fs::set_permissions(root.join("t.sh"), std::fs::Permissions::from_mode(mode)).unwrap();
    };
    write(root, "t.sh", "#!/bin/sh\ntrue\n");
    mode(0o755);
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"./t.sh\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["ci"], 0));
    mode(0o644);
    drop(exits(root, &["ci"], 1));
}

#[cfg(unix)]
#[test]
fn a_task_that_leaves_a_process_behind_is_not_cached() {
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", "out/\nran.log\n");
    write(
        root,
        "rasp.toml",
        "[tasks.build]\nrun = \"echo ran >> ran.log; mkdir -p out; (sleep 4; echo x > out/x) &\"\ncache = true\ninputs = [\"rasp.toml\"]\noutputs = [\"out/**\"]\n\n[tasks.after]\ndeps = [\"build\"]\nrun = \"true\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"after\"]\n",
    );
    drop(exits(root, &["ci"], 0));
    let shown = exits(root, &["ci"], 0);
    assert!(shown.contains("(0 cached)"), "{shown}");
    assert_eq!(runs(root), 2, "it ran again");
}

#[test]
fn a_failure_of_the_changed_files_takes_back_the_whole_pass() {
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", "broken\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"test ! -e broken\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    drop(exits(root, &["ci"], 0));
    write(root, "broken", "");
    drop(exits(root, &["ci", "--affected", "--force"], 1));
    drop(exits(root, &["ci"], 1));
    drop(exits(root, &["ci", "--affected"], 1));
}

#[test]
fn a_built_in_step_can_be_picked_as_a_job() {
    let dir = shop();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"true\"\ndeps = [\"fmt\"]\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let shown = exits(root, &["ci", "--job", "fmt"], 0);
    assert!(shown.contains("fmt: 1 passed"), "{shown}");
}

#[test]
fn a_built_in_step_goes_before_a_hosted_job_of_the_same_name() {
    let dir = shop();
    let root = dir.path();
    write(root, "bad.json", "{ \"a\": 1, \"a\": 2 }\n");
    write(
        root,
        "rasp.toml",
        "[tasks.ci-check]\nrun = \"true\"\nsource = \".github/workflows/ci.yml#check\"\n\n[pipelines.ci]\ntasks = [\"check\", \"ci-check\"]\n",
    );
    let shown = exits(root, &["ci"], 1);
    assert!(shown.contains("rasp ci --job check"), "{shown}");
    let shown = exits(root, &["ci", "--job", "check"], 1);
    assert!(!shown.contains("ci-check"), "{shown}");
    let shown = exits(root, &["ci", "--job", "ci-check"], 0);
    assert!(shown.contains("ci-check: 1 passed"), "{shown}");
}

#[test]
fn a_step_that_looked_at_no_file_says_so() {
    let dir = repo();
    let root = dir.path();
    write(root, "A.cs", "class A { }\n");
    write(
        root,
        "rasp.toml",
        "[pipelines.ci]\ntasks = [\"check\", \"lint\"]\n",
    );
    let of = |shown: &str, step: &str| {
        let starts = |line: &&str| line.contains(&format!(" {step} "));
        shown.lines().find(starts).unwrap_or_default().to_owned()
    };
    for _ in 0..2 {
        let shown = exits(root, &["ci"], 0);
        let lint = of(&shown, "lint");
        assert!(lint.contains("no file was checked"), "{shown}");
        let check = of(&shown, "check");
        assert!(!check.contains("no file was checked"), "{shown}");
    }
    write(root, "a.js", "export const a = 1;\n");
    let shown = exits(root, &["ci"], 0);
    assert!(!shown.contains("no file was checked"), "{shown}");
}

#[test]
fn findings_in_affected_python_files_are_listed_like_all_others() {
    let dir = repo();
    let root = dir.path();
    write(root, "package.json", "{\"workspaces\":[\"a\"]}\n");
    write(root, "a/package.json", "{\"name\":\"a\"}\n");
    write(root, "a/a.js", "export const a = 1;\n");
    write(root, "a/t.py", "import os\n");
    write(root, "rasp.toml", "[pipelines.ci]\ntasks = [\"lint\"]\n");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    write(root, "a/t.py", "import os\n\n");
    for args in [&["run", "ci"][..], &["run", "ci", "--affected"]] {
        let shown = exits(root, args, 1);
        assert!(shown.contains("a/t.py:1:8: error [ruff/F401]"), "{shown}");
        assert!(!shown.contains("\"diagnostics\""), "{shown}");
        assert!(!shown.contains("-import os"), "{shown}");
    }
}

#[test]
fn a_run_inside_a_run_that_ends_is_fine() {
    let dir = repo();
    let root = dir.path();
    let config = format!(
        "[tasks.outer]\nrun = '\"{}\" run inner'\n\n[tasks.inner]\nrun = \"echo inside\"\n\n[pipelines.ci]\ntasks = [\"outer\"]\n",
        env!("CARGO_BIN_EXE_rasp").replace('\\', "/")
    );
    write(root, "rasp.toml", &config);
    let shown = exits(root, &["ci", "--verbose"], 0);
    assert!(shown.contains("inside"), "{shown}");
}

#[test]
fn a_second_run_waits_for_the_first() {
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::process::Stdio;
    let dir = shop();
    let root = dir.path();
    write(root, ".gitignore", "busy\ngo\nran.log\n");
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nshell = \"bash\"\nrun = \"echo ran >> ran.log; mkdir busy && until test -e go; do sleep 0.1; done && rmdir busy\"\n\n[pipelines.ci]\ntasks = [\"unit\"]\n",
    );
    let first = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("ci")
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while !root.join("busy").exists() {
        assert!(
            started.elapsed().as_secs() < 60,
            "the first run never began"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let apart = tempfile::tempdir().unwrap();
    let own = apart.path().to_str().unwrap();
    let cleaned = rasp_env(root, &["cache", "clean"], &[("RASP_CACHE_DIR", own)]);
    assert_eq!(cleaned.status.code(), Some(0), "{}", text(&cleaned.stderr));
    write(
        root,
        "rasp.toml",
        "[tasks.unit]\nrun = \"echo the new command\"\n\n[tasks.log]\nshell = \"bash\"\nrun = \"echo ran >> ran.log; test ! -e busy\"\n\n[pipelines.ci]\ntasks = [\"unit\", \"log\"]\n",
    );
    let mut second = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["ci", "--verbose"])
        .current_dir(root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut shown = String::new();
    let mut lines = BufReader::new(second.stdout.take().unwrap());
    let _ = lines.read_line(&mut shown).unwrap();
    assert!(shown.contains("another `rasp ci` is running"), "{shown}");
    write(root, "go", "");
    let _ = lines.read_to_string(&mut shown).unwrap();
    assert_eq!(second.wait().unwrap().code(), Some(0), "{shown}");
    assert!(shown.contains("the new command"), "{shown}");
    let first = first.wait_with_output().unwrap();
    assert_eq!(first.status.code(), Some(0), "{}", text(&first.stdout));
    assert_eq!(runs(root), 2, "one after the other");
}

#[cfg(unix)]
fn on_path(name: &str) -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap()).any(|dir| dir.join(name).is_file())
}

#[cfg(unix)]
#[test]
fn what_an_imported_job_leaves_running_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let task = |run: &str, source: &str| {
        format!("[tasks.e2e]\nrun = {run:?}\n{source}\n[pipelines.ci]\ntasks = [\"e2e\"]\n")
    };
    let run = "sleep 600 & echo $! > server.id; echo up";
    write(root, "rasp.toml", &task(run, "source = \"ci.yml#e2e\"\n"));
    let started = std::time::Instant::now();
    let shown = exits(root, &["ci", "--verbose"], 0);
    assert!(
        shown.contains("stopped what this task left running"),
        "{shown}"
    );
    assert!(started.elapsed().as_secs() < 500, "{shown}");
    assert!(ended::ends(&read(root, "server.id"), &["sleep 600"]));

    let apart = "timeout 600 sleep 600 > /dev/null 2>&1 & until pgrep -P $! > server.id; do sleep 0.1; done";
    write(root, "rasp.toml", &task(apart, "source = \"ci.yml#e2e\"\n"));
    if on_path("timeout") && on_path("pgrep") {
        drop(exits(root, &["ci"], 0));
        assert!(
            ended::ends(&read(root, "server.id"), &["sleep 600"]),
            "in a group of its own"
        );
    }

    let quiet = "echo nothing is left";
    write(root, "rasp.toml", &task(quiet, "source = \"ci.yml#e2e\"\n"));
    let shown = exits(root, &["ci", "--verbose"], 0);
    assert!(!shown.contains("stopped what"), "{shown}");
}

#[cfg(unix)]
#[test]
fn stopping_rasp_stops_an_imported_job_and_all_it_started() {
    signals::are_heard();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let run = "sleep 600 & echo $! > server.id; sleep 600";
    write(
        root,
        "rasp.toml",
        &format!(
            "[tasks.e2e]\nrun = {run:?}\nsource = \"ci.yml#e2e\"\n\n[pipelines.ci]\ntasks = [\"e2e\"]\n"
        ),
    );
    let mut rasp = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("ci")
        .current_dir(root)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    let id = loop {
        assert!(started.elapsed().as_secs() < 60, "the task never began");
        let id = std::fs::read_to_string(root.join("server.id")).unwrap_or_default();
        if id.ends_with('\n') {
            break id.trim().to_owned();
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let stopped = Command::new("kill")
        .args(["-TERM", &rasp.id().to_string()])
        .status()
        .unwrap();
    assert!(stopped.success());
    assert!(!rasp.wait().unwrap().success());
    assert!(ended::ends(&id, &["sleep 600"]));
}

#[test]
fn an_imported_job_never_writes_after_it_ended_and_keeps_its_last_words() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let run =
        "(sleep 4; echo late > late.txt) > /dev/null 2>&1 & (sleep 0.3; echo the reason) & exit 3";
    write(
        root,
        "rasp.toml",
        &format!(
            "[tasks.e2e]\nshell = \"bash\"\nrun = {run:?}\nsource = \"ci.yml#e2e\"\n\n[pipelines.ci]\ntasks = [\"e2e\"]\n"
        ),
    );
    let shown = exits(root, &["ci"], 1);
    assert!(shown.contains("the reason"), "{shown}");
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert!(!root.join("late.txt").exists(), "it was still running");
}

#[test]
fn work_an_imported_task_overwrites_is_kept() {
    let dir = repo();
    let root = dir.path();
    let config = "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo gone > notes.md && echo gone > 'new tea.md' && echo gone > plain.md\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n";
    write(root, "rasp.toml", config);
    write(root, "notes.md", "one\n");
    write(root, "plain.md", "one\n");
    write(root, "same.md", "one\n");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    write(root, "notes.md", "hours of work\n");
    write(root, "same.md", "other work\n");
    write(root, "new tea.md", "not added yet\n");
    let said = exits(root, &["ci"], 0);
    assert!(said.contains("3 files of your project changed"), "{said}");
    assert!(
        said.contains("plain.md (it was as committed"),
        "a clean file is named: {said}"
    );
    assert!(!said.contains("same.md"), "untouched: {said}");
    let kept: Vec<_> = std::fs::read_dir(root.join(".git/rasp-ci-work"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let [folder] = kept.as_slice() else {
        panic!("{kept:?}");
    };
    assert_eq!(read(folder, "notes.md.kept"), "hours of work\n");
    assert_eq!(read(folder, "new tea.md.kept"), "not added yet\n");
    assert!(!folder.join("same.md.kept").exists(), "only what changed");
    assert_eq!(git(root, &["status", "--porcelain", "--", ".rasp"]), "");
}

#[test]
fn files_git_was_told_to_overlook_are_kept_too() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo new > settings.txt\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n",
    );
    write(root, "settings.txt", "committed\n");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-q", "-m", "start"]));
    drop(git(
        root,
        &["update-index", "--skip-worktree", "settings.txt"],
    ));
    write(root, "settings.txt", "mine\n");
    let said = exits(root, &["ci"], 0);
    assert!(said.contains("settings.txt (as it was before:"), "{said}");
}

#[test]
fn work_in_a_submodule_is_kept_too() {
    let dir = repo();
    let root = dir.path();
    let config = "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo gone > lib/tea.md && echo gone > lib/milk.md\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n";
    write(root, "rasp.toml", config);
    let lib = repo();
    write(lib.path(), "tea.md", "one\n");
    write(lib.path(), "milk.md", "one\n");
    drop(git(lib.path(), &["add", "-A"]));
    drop(git(lib.path(), &["commit", "-qm", "lib"]));
    let from = lib.path().to_string_lossy().replace('\\', "/");
    let allow = "protocol.file.allow=always";
    drop(git(
        root,
        &["-c", allow, "submodule", "add", "-q", &from, "lib"],
    ));
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    let hide = ["-C", "lib", "update-index", "--skip-worktree", "tea.md"];
    drop(git(root, &hide));
    write(root, "lib/tea.md", "hours of work\n");
    let said = exits(root, &["ci"], 0);
    assert!(said.contains("lib/tea.md (as it was before:"), "{said}");
    assert!(said.contains("lib/milk.md (it was as committed"), "{said}");
    let first = said;
    let commit = git(root, &["-C", "lib", "rev-parse", "HEAD"]);
    let removes = "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"git -C lib checkout -q --orphan other\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n";
    write(root, "rasp.toml", removes);
    let said = exits(root, &["ci"], 0);
    let way_back = "restore --staged --worktree milk.md";
    assert!(first.contains(way_back), "{first}");
    let wanted = format!("lib/ (a submodule that was at commit {})", commit.trim());
    assert!(said.contains(&wanted), "{said}");
}

#[test]
fn a_submodule_git_cannot_read_does_not_stop_the_other_copies() {
    let dir = repo();
    let root = dir.path();
    let config = "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo gone > notes.md\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n";
    write(root, "rasp.toml", config);
    let lib = repo();
    write(lib.path(), "tea.md", "one\n");
    drop(git(lib.path(), &["add", "-A"]));
    drop(git(lib.path(), &["commit", "-qm", "lib"]));
    let from = lib.path().to_string_lossy().replace('\\', "/");
    let allow = "protocol.file.allow=always";
    drop(git(
        root,
        &["-c", allow, "submodule", "add", "-q", &from, "lib"],
    ));
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    write(root, "lib/.git", "gitdir: ../nowhere\n");
    write(root, "notes.md", "hours of work\n");
    let said = exits(root, &["ci"], 0);
    assert!(said.contains("git cannot read lib/"), "{said}");
    assert!(said.contains("notes.md (as it was before:"), "{said}");
}

#[test]
fn work_that_cannot_be_kept_is_said_before_the_run() {
    let dir = tempfile::tempdir().expect("a folder");
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo fine\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n",
    );
    let said = exits(root, &["ci"], 0);
    assert!(
        said.contains("rasp cannot keep copies of your files here"),
        "{said}"
    );
}

fn with_a_task(root: &Path, run: &str) {
    let config = format!(
        "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nshell = \"bash\"\nrun = {run:?}\n\n[pipelines.ci]\ntasks = [\"docs\"]\n"
    );
    write(root, "rasp.toml", &config);
}

#[test]
fn a_task_that_edits_every_file_it_finds_does_not_edit_the_copies() {
    let dir = repo();
    let root = dir.path();
    with_a_task(
        root,
        "find . -name '*.ts' -not -path './.git/*' | while read -r file; do echo x > \"$file\"; done",
    );
    write(root, "a.ts", "one();\n");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    write(root, "a.ts", "hours();\n");
    write(root, "b.ts", "new();\n");
    let said = exits(root, &["ci"], 0);
    for (name, text) in [("a.ts", "hours();\n"), ("b.ts", "new();\n")] {
        let line = said.lines().find(|line| line.trim().starts_with(name));
        let copy = line
            .and_then(|line| line.split_once("as it was before: "))
            .map(|(_, path)| path.trim_end_matches(')'))
            .expect("the copy is named");
        assert_eq!(std::fs::read_to_string(copy).unwrap(), text, "{said}");
    }
}

#[test]
fn a_file_too_big_to_keep_is_said_before_the_run_and_costs_no_other_copy() {
    let dir = repo();
    let root = dir.path();
    with_a_task(root, "echo started && echo gone > small.txt && rm big.bin");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    let big = std::fs::File::create(root.join("big.bin")).unwrap();
    big.set_len(64 * 1024 * 1024).unwrap();
    drop(big);
    write(root, "small.txt", "hours of work\n");
    let said = exits(root, &["ci"], 0);
    let note = said.find("and none of big.bin").expect("a warning");
    assert!(note < said.find("started").unwrap_or(usize::MAX), "{said}");
    assert!(said.contains("small.txt (as it was before:"), "{said}");
    assert!(said.contains("big.bin (no copy of it was kept)"), "{said}");
}

#[test]
fn settings_git_ignores_and_deletions_and_commits_are_seen() {
    let dir = repo();
    let root = dir.path();
    with_a_task(
        root,
        "echo gone > .env && git checkout -q -- old.txt && git commit -q --allow-empty -m more",
    );
    write(root, ".gitignore", ".env\n");
    write(root, "old.txt", "old\n");
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-qm", "start"]));
    let commit = git(root, &["rev-parse", "HEAD"]);
    write(root, ".env", "KEY=mine\n");
    std::fs::remove_file(root.join("old.txt")).unwrap();
    let said = exits(root, &["ci"], 0);
    assert!(said.contains(".env (as it was before:"), "{said}");
    assert!(said.contains("old.txt (it was deleted before)"), "{said}");
    let wanted = format!("the checked out commit (it was {})", commit.trim());
    assert!(said.contains(&wanted), "{said}");
}

#[cfg(unix)]
#[test]
fn a_lost_permission_is_a_change() {
    let dir = repo();
    let root = dir.path();
    with_a_task(root, "chmod -x run.sh");
    write(root, "run.sh", "true\n");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(root.join("run.sh"), mode).unwrap();
    let said = exits(root, &["ci"], 0);
    assert!(said.contains("run.sh (as it was before:"), "{said}");
}

#[test]
fn work_that_no_task_touches_leaves_no_copies() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.docs]\nsource = \".github/workflows/ci.yml#docs\"\nrun = \"echo fine\"\n\n[pipelines.ci]\ntasks = [\"docs\"]\n",
    );
    write(root, "notes.md", "work\n");
    let said = exits(root, &["ci"], 0);
    assert!(!said.contains("of your project changed"), "{said}");
    let folder = root.join(".git/rasp-ci-work");
    assert!(
        std::fs::read_dir(folder).map_or(0, Iterator::count) == 0,
        "nothing kept"
    );
}
