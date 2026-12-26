use std::path::Path;
use std::process::Command;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn run_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    let _ = command
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .env_remove("RASP_CACHE_DIR");
    for (key, value) in env {
        let _ = command.env(key, value);
    }
    let out = command.output().unwrap();
    text(&out.stdout) + &text(&out.stderr)
}

fn run(dir: &Path, args: &[&str]) -> String {
    run_env(dir, args, &[])
}

fn write(dir: &Path, path: &str, content: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.email=dev@example.com",
            "-c",
            "user.name=Dev",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    dir
}

fn line_for<'a>(stdout: &'a str, id: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some(id))
        .unwrap_or_else(|| panic!("no line for {id} in:\n{stdout}"))
}

fn is_cached(stdout: &str, id: &str) -> bool {
    line_for(stdout, id).ends_with("cached")
}

fn runs_again(dir: &Path, id: &str, change: impl FnOnce()) {
    let task = id.split('#').next().unwrap();
    let first = run(dir, &["run", task]);
    assert!(!is_cached(&first, id), "{first}");
    let second = run(dir, &["run", task]);
    assert!(is_cached(&second, id), "{second}");
    change();
    let third = run(dir, &["run", task]);
    assert!(!is_cached(&third, id), "{third}");
}

#[test]
fn an_input_that_names_a_folder_covers_what_is_in_it() {
    for input in [
        "src",
        "./src",
        "src/",
        "./src/",
        ".",
        "s*c",
        "src/*/deep",
        "src/x/../a/deep",
    ] {
        let dir = repo();
        let root = dir.path();
        write(
            root,
            "rasp.toml",
            &format!("[tasks.show]\nrun = \"cat src/a/deep/b\"\ninputs = [\"{input}\"]\n"),
        );
        write(root, "src/a/deep/b", "one");
        runs_again(root, "show", || write(root, "src/a/deep/b", "two"));
    }
}

#[test]
fn an_excluded_folder_may_end_with_a_slash() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        "rasp.toml",
        "[tasks.show]\nrun = \"cat src/a\"\ninputs = [\"**\", \"!drafts/\"]\n",
    );
    write(root, "src/a", "one");
    write(root, "drafts/a", "one");
    drop(run(root, &["run", "show"]));
    write(root, "drafts/a", "two");
    let after = run(root, &["run", "show"]);
    assert!(is_cached(&after, "show"), "{after}");
}
