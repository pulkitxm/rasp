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

const CONFIG: &str = "[tasks.unit]\nrun = \"echo ran >> ran.log && cat data.txt\"\nsource = \".github/workflows/ci.yml#tests\"\n\n[tasks.docs]\nrun = \"echo docs\"\n\n[pipelines.ci]\ntasks = [\"unit\", \"docs\"]\nfail_fast = false\n";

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
    write(root, "caf\u{e9} menu.txt", "tea\n");
    drop(exits(root, &["ci"], 0));
    assert_eq!(runs(root), 1, "first run");
    let out = exits(root, &["ci"], 0);
    assert!(out.contains("passed for exactly these files"), "{out}");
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
    assert!(out.contains("the ci pipeline has unit, docs"), "{out}");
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
