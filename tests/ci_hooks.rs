use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn path_with_rasp() -> std::ffi::OsString {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let dirs = std::iter::once(bin.parent().unwrap().to_path_buf());
    let known = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(dirs.chain(std::env::split_paths(&known))).unwrap()
}

fn start(program: &str, dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .env("PATH", path_with_rasp())
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .env_remove("RASP_SKIP_HOOKS")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("RASP_CACHE_DIR")
        .envs(env.iter().copied())
        .output()
        .unwrap()
}

fn shown(out: &Output) -> String {
    format!("{}{}", text(&out.stdout), text(&out.stderr))
}

fn rasp(dir: &Path, args: &[&str]) -> String {
    let out = start(env!("CARGO_BIN_EXE_rasp"), dir, args, &[]);
    assert!(out.status.success(), "rasp {args:?}: {}", shown(&out));
    shown(&out)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = start("git", dir, args, &[]);
    assert!(out.status.success(), "git {args:?}: {}", shown(&out));
    shown(&out)
}

fn refused(dir: &Path, args: &[&str]) -> String {
    let out = start("git", dir, args, &[]);
    assert!(!out.status.success(), "git {args:?}: {}", shown(&out));
    shown(&out)
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

const CONFIG: &str = "# tea shop\n[tasks.unit]\nrun = \"echo ran >> ran.log && ! grep -q cold tea.txt\"\ncache = true\n\n[pipelines.ci]\ntasks = [\"unit\"]\n";

fn shop(config: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("ci hooks ")
        .tempdir()
        .unwrap();
    let top = dir.path();
    drop(git(top, &["init", "-q", "--bare", "remote.git"]));
    drop(git(top, &["init", "-q", "-b", "main", "shop"]));
    let root = top.join("shop");
    for (name, value) in [
        ("user.email", "dev@example.com"),
        ("user.name", "Dev"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("core.hooksPath", ".git/hooks"),
    ] {
        drop(git(&root, &["config", name, value]));
    }
    drop(git(&root, &["remote", "add", "origin", "../remote.git"]));
    write(&root, "rasp.toml", config);
    write(&root, "tea.txt", "hot\n");
    write(&root, ".gitignore", "*.log\n");
    dir
}

fn commit(root: &Path, message: &str) {
    drop(git(root, &["add", "-A"]));
    drop(git(root, &["commit", "-q", "-m", message]));
}

fn runs(root: &Path) -> usize {
    std::fs::read_to_string(root.join("ran.log")).map_or(0, |text| text.lines().count())
}

#[test]
fn installs_and_uninstalls_without_a_trace() {
    for config in [
        CONFIG.to_owned(),
        CONFIG.replace('\n', "\r\n"),
        format!("\u{feff}{CONFIG}"),
        format!(
            "{CONFIG}\n[hooks.pre-commit]\nparallel = true\n\n[[hooks.pre-commit.commands]]\nrun = \"echo own\" # mine\n"
        ),
        "hooks.pre-push.commands = [{ run = \"echo own\" }]\n".to_owned(),
    ] {
        let dir = shop(&config);
        let root = dir.path().join("shop");
        drop(rasp(&root, &["hooks", "install", "--local-ci"]));
        let installed = read(&root, "rasp.toml");
        for run in [
            "rasp fmt --check --staged",
            "rasp lint --staged",
            "rasp ci --push",
        ] {
            assert!(installed.contains(run), "{run}:\n{installed}");
        }
        assert!(root.join(".git/hooks/pre-push").is_file(), "pre-push");
        drop(rasp(&root, &["hooks", "install", "--local-ci"]));
        assert_eq!(read(&root, "rasp.toml"), installed, "a second install");
        drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
        assert_eq!(read(&root, "rasp.toml"), config, "after uninstall");
        assert_eq!(
            root.join(".git/hooks/pre-push").is_file(),
            config.contains("pre-push"),
            "pre-push after uninstall:\n{config}"
        );
        assert_eq!(
            root.join(".git/hooks/pre-commit").is_file(),
            config.contains("pre-commit"),
            "pre-commit after uninstall:\n{config}"
        );
    }
}

#[test]
fn a_config_made_for_the_hooks_goes_with_them() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    assert!(root.join("rasp.toml").is_file(), "made");
    drop(rasp(&root, &["hooks", "uninstall", "--local-ci"]));
    assert!(!root.join("rasp.toml").exists(), "gone");
}

#[test]
fn checks_only_staged_files_before_a_commit() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    commit(&root, "start");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    write(&root, "loose.json", "{\"a\":1}\n");
    write(&root, "good.json", "{ \"a\": 1 }\n");
    drop(git(&root, &["add", "good.json", "rasp.toml"]));
    drop(git(&root, &["commit", "-q", "-m", "good"]));
    drop(git(&root, &["add", "loose.json"]));
    let out = refused(&root, &["commit", "-q", "-m", "bad"]);
    assert!(out.contains("loose.json"), "{out}");
    write(&root, "loose.json", "{ \"a\": 1 }\n");
    let out = refused(&root, &["commit", "-q", "-m", "still bad"]);
    assert!(
        out.contains("loose.json"),
        "the staged version counts: {out}"
    );
}

#[test]
fn a_second_push_of_the_same_files_comes_from_the_cache() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    let out = git(&root, &["push", "-q", "-u", "origin", "main"]);
    assert!(out.contains("1 passed (0 cached)"), "{out}");
    assert_eq!(runs(&root), 1, "first push");
    let out = git(&root, &["push", "-q", "origin", "main:copy"]);
    assert!(out.contains("1 passed (1 cached)"), "{out}");
    drop(git(
        &root,
        &["commit", "-q", "--allow-empty", "-m", "same files"],
    ));
    drop(git(&root, &["push", "-q"]));
    assert_eq!(runs(&root), 1, "nothing new to run");

    write(&root, "tea.txt", "cold\n");
    commit(&root, "bad tea");
    let out = refused(&root, &["push", "-q"]);
    assert!(out.contains("the push is stopped"), "{out}");
    let out = start(
        "git",
        &root,
        &["push", "-q"],
        &[("RASP_SKIP_HOOKS", "pre-push")],
    );
    assert!(out.status.success(), "skipped: {}", shown(&out));
}

#[test]
fn a_tag_runs_the_release_pipeline_and_a_deletion_runs_nothing() {
    let release = format!(
        "{CONFIG}\n[tasks.notes]\nrun = \"echo notes >> notes.log\"\n\n[pipelines.release]\ntasks = [\"notes\"]\n"
    );
    let dir = shop(&release);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["push", "-q", "origin", "main"]));
    assert!(!root.join("notes.log").exists(), "a branch is no release");
    drop(git(&root, &["tag", "v1"]));
    drop(git(&root, &["push", "-q", "origin", "v1"]));
    assert!(root.join("notes.log").exists(), "the release pipeline ran");
    let before = runs(&root);
    let out = git(&root, &["push", "-q", "origin", ":v1"]);
    assert!(out.contains("only deletes"), "{out}");
    assert_eq!(runs(&root), before, "nothing ran");
}

#[test]
fn commits_that_are_not_checked_out_are_named_and_not_called_passed() {
    let dir = shop(CONFIG);
    let root = dir.path().join("shop");
    drop(rasp(&root, &["hooks", "install", "--local-ci"]));
    commit(&root, "start");
    drop(git(&root, &["branch", "other"]));
    write(&root, "tea.txt", "warm\n");
    commit(&root, "warm");
    let out = git(&root, &["push", "-q", "origin", "other"]);
    assert!(out.contains("refs/heads/other is not checked out"), "{out}");
    assert!(!out.contains("1 passed"), "{out}");
}

#[test]
fn init_sets_up_the_import_and_the_hooks() {
    let dir = shop("");
    let root = dir.path().join("shop");
    std::fs::remove_file(root.join("rasp.toml")).unwrap();
    write(
        &root,
        ".github/workflows/ci.yml",
        "on: push\njobs:\n  unit:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo unit\n",
    );
    drop(rasp(&root, &["init", "--local-ci"]));
    let config = read(&root, "rasp.toml");
    assert!(config.contains("[tasks.unit]"), "{config}");
    assert!(config.contains("rasp ci --push"), "{config}");
    commit(&root, "start");
    let out = git(&root, &["push", "-q", "origin", "main"]);
    assert!(out.contains("unit"), "{out}");
}
