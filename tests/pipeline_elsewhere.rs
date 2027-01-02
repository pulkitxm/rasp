use std::path::Path;
use std::process::Command;

const TASKS: &str = "[tasks.check]\nstep = \"check\"\n\n[tasks.fmt]\nstep = \"fmt\"\n\n[tasks.lint]\nstep = \"lint\"\n\n[tasks.own]\nrun = \"true\"\ncache = true\n\n[tasks.spell]\nstep = \"spell\"\n";

const PAGE: &str = concat!("# Title\n\nWe rec", "ieve mail.\n");
const WRONG: &str = concat!("rec", "ieve");

fn write(top: &Path, name: &str, text: &str) {
    let path = top.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn place(files: &[(&str, &str)]) -> tempfile::TempDir {
    let top = tempfile::tempdir().unwrap();
    write(top.path(), "home/kept", "");
    write(top.path(), "above/shop/.git/HEAD", "ref: refs/heads/main\n");
    write(top.path(), "above/shop/rasp.toml", TASKS);
    for (name, text) in files {
        write(top.path(), &format!("above/shop/{name}"), text);
    }
    top
}

fn run(top: &Path, task: &str) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["run", task])
        .current_dir(top.join("above/shop"))
        .env("RASP_OFFLINE", "1")
        .env("HOME", top.join("home"))
        .env("USERPROFILE", top.join("home"))
        .env("CARGO_HOME", top.join("cargo"))
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("RASP_CACHE_DIR")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let shown = [output.stdout, output.stderr].concat();
    (
        output.status.code(),
        String::from_utf8_lossy(&shown).into_owned(),
    )
}

fn passes(top: &Path, task: &str, is_cached: bool, when: &str) {
    let (code, shown) = run(top, task);
    assert_eq!(code, Some(0), "{when} {task}: {shown}");
    assert_eq!(
        shown.contains("(1 cached)"),
        is_cached,
        "{when} {task}: {shown}"
    );
}

fn fails(top: &Path, task: &str, with: &str) {
    let (code, shown) = run(top, task);
    assert_eq!(code, Some(1), "{task}: {shown}");
    assert!(shown.contains(with), "{task}: {shown}");
}

#[test]
fn settings_outside_of_the_repository_are_part_of_the_key_of_a_step() {
    let top = place(&[("a.json", "{ \"a\": 1 }\n")]);
    let top = top.path();
    passes(top, "fmt", false, "at first");
    passes(top, "fmt", true, "again");
    let text = "nothing-of-this-name\n";
    for name in [
        "above/.ignore",
        "above/.swift-format-ignore",
        "above/.tokeignore",
        "home/.config/git/ignore",
        "home/.hadolint/hadolint.yaml",
        "home/hadolint/config.yml",
        "home/.config/go/env",
        "home/.tokeirc",
        "cargo/config.toml",
    ] {
        write(top, name, text);
        passes(top, "fmt", false, name);
        passes(top, "fmt", true, name);
        write(top, name, "");
        passes(top, "fmt", false, name);
    }
}

#[test]
fn a_file_that_the_settings_above_stop_hiding_is_looked_at_again() {
    let top = place(&[("web/page.md", PAGE)]);
    let top = top.path();
    write(top, "above/.ignore", "web\n");
    for task in ["spell", "check"] {
        passes(top, task, false, "hidden");
        passes(top, task, true, "hidden");
    }
    write(top, "above/.ignore", "");
    fails(top, "spell", WRONG);
    write(
        top,
        "above/typos.toml",
        &format!("[default.extend-words]\n{WRONG} = \"{WRONG}\"\n"),
    );
    passes(top, "spell", false, "allowed");
    passes(top, "spell", true, "allowed");
    std::fs::remove_file(top.join("above/typos.toml")).unwrap();
    fails(top, "spell", WRONG);
}

#[test]
fn a_file_that_only_the_ignore_file_of_the_user_names_counts_for_the_steps() {
    let top = place(&[
        (".vscode/settings.json", "{ \"a\": 1 }\n"),
        ("a.json", "{ \"a\": 1 }\n"),
    ]);
    let top = top.path();
    write(top, "home/.config/git/ignore", ".vscode/\n");
    for task in ["check", "fmt", "own"] {
        passes(top, task, false, "at first");
        passes(top, task, true, "again");
    }
    write(
        top,
        "above/shop/.vscode/settings.json",
        "<<<<<<< ours\n=======\n>>>>>>> theirs\n",
    );
    passes(top, "own", true, "git ignores it");
    fails(top, "check", "settings.json");
    fails(top, "fmt", "settings.json");
}

#[test]
fn a_step_in_a_folder_counts_the_whole_project_that_it_reads() {
    let steps = ["check", "fmt", "lint", "loc", "schema", "spell"];
    let tasks = steps.map(|step| format!("[tasks.{step}]\nstep = \"{step}\"\ncwd = \"web\"\n"));
    let top = place(&[("web/a.json", "{ \"a\": 1 }\n"), ("b.md", "# Title\n")]);
    let top = top.path();
    write(top, "above/shop/rasp.toml", &tasks.join("\n"));
    for task in steps {
        passes(top, task, false, "at first");
        passes(top, task, true, "again");
    }
    write(
        top,
        "above/shop/b.md",
        &format!("{PAGE}<<<<<<< ours\n=======\n>>>>>>> theirs\n"),
    );
    fails(top, "spell", WRONG);
    fails(top, "check", "b.md");
    passes(top, "fmt", true, "a file that it does not read");
}

#[test]
fn a_folder_that_stops_being_a_repository_is_looked_at_again() {
    let tasks = "[tasks.check]\nstep = \"check\"\ncwd = \"web\"\n";
    let top = place(&[
        ("web/.git/HEAD", "ref: refs/heads/main\n"),
        ("web/a.txt", "x\n"),
        ("b.txt", "<<<<<<< ours\n=======\n>>>>>>> theirs\n"),
    ]);
    let top = top.path();
    write(top, "above/shop/rasp.toml", tasks);
    passes(top, "check", false, "at first");
    passes(top, "check", true, "again");
    std::fs::remove_dir_all(top.join("above/shop/web/.git")).unwrap();
    fails(top, "check", "b.txt");
}

#[cfg(unix)]
#[test]
fn an_environment_file_that_leads_nowhere_is_not_passed_over() {
    let top = place(&[("web/a.txt", "x\n"), (".env", "A=1\n")]);
    let top = top.path();
    write(
        top,
        "above/shop/rasp.toml",
        "[tasks.env]\nstep = \"env\"\ncwd = \"web\"\n",
    );
    passes(top, "env", false, "at first");
    passes(top, "env", true, "again");
    std::os::unix::fs::symlink("gone", top.join("above/shop/.env.local")).unwrap();
    let (code, shown) = run(top, "env");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains(".env.local"), "{shown}");
}
