use std::path::Path;
use std::process::{Command, Output};

const LINES: usize = 12;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn hook(dir: &Path) -> Output {
    hook_command(dir).output().unwrap()
}

fn hook_command(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["hooks", "run", "pre-commit"])
        .current_dir(dir)
        .env("RASP_BIN", env!("CARGO_BIN_EXE_rasp"))
        .env("NO_COLOR", "1")
        .env_remove("RASP_SKIP_HOOKS")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE");
    command
}

fn project(run: &str, settings: &[(&str, &str)], attributes: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    drop(git(dir.path(), &["init", "-q", "-b", "main"]));
    for (key, value) in [
        ("user.email", "dev@example.com"),
        ("user.name", "dev"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("core.safecrlf", "false"),
    ]
    .iter()
    .chain(settings)
    {
        drop(git(dir.path(), &["config", key, value]));
    }
    std::fs::write(dir.path().join(".gitattributes"), attributes).unwrap();
    std::fs::write(
        dir.path().join("rasp.toml"),
        format!("[[hooks.pre-commit.commands]]\nrun = '{run}'\n"),
    )
    .unwrap();
    dir
}

fn lines() -> String {
    (1..=LINES)
        .flat_map(|n| ["line ".to_owned(), n.to_string(), "\n".to_owned()])
        .collect()
}

fn put(dir: &Path, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).unwrap();
}

fn get(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

fn commit_all(dir: &Path) {
    drop(git(dir, &["add", "-A"]));
    drop(git(dir, &["commit", "-q", "--no-verify", "-m", "base"]));
}

fn stage(dir: &Path, file: &str) {
    drop(git(dir, &["--literal-pathspecs", "add", "--", file]));
}

fn nothing_left(dir: &Path) {
    let left: Vec<String> = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("rasp"))
        .collect();
    assert!(left.is_empty(), "left in the git directory: {left:?}");
}

const STRIP: (&str, &str) = ("filter.strip.clean", "sed /^output/d");
const SHORT: (&str, &str) = ("diff.short.textconv", "head -n 1");

#[test]
fn a_hook_that_changes_nothing_leaves_every_byte_of_unstaged_work() {
    let cases = [
        ("textconv", vec![SHORT], "*.txt diff=short\n", "\n"),
        ("clean filter", vec![STRIP], "*.txt filter=strip\n", "\n"),
        (
            "both",
            vec![STRIP, SHORT],
            "*.txt filter=strip diff=short\n",
            "\n",
        ),
        ("no context", vec![("diff.context", "0")], "", "\n"),
        ("crlf", vec![], "* text=auto\n", "\r\n"),
        ("lf in a crlf file", vec![], "*.txt text eol=crlf\n", "\n"),
    ];
    for (name, settings, attributes, end) in cases {
        let dir = project("true", &settings, attributes);
        let dir = dir.path();
        let write = |text: &str| put(dir, "a.txt", &text.replace('\n', end));
        let base = format!("{}output 1\n", lines());
        write(&base);
        commit_all(dir);
        let staged = base.replace("line 3\n", "line three\n");
        write(&staged);
        stage(dir, "a.txt");
        write(&staged.replace("line 9\n", "line nine\n"));
        let before = get(dir, "a.txt");
        let index = git(dir, &["ls-files", "-s"]);
        let out = hook(dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{name}: {stderr}");
        assert_eq!(get(dir, "a.txt"), before, "{name}");
        assert_eq!(git(dir, &["ls-files", "-s"]), index, "{name}");
        nothing_left(dir);
    }
}

#[test]
fn fixes_join_unstaged_work_that_a_filter_hides_from_git() {
    let dir = project(
        "\"$RASP_BIN\" check --fix --rule trailing-whitespace {staged_files}",
        &[STRIP, SHORT],
        "*.txt filter=strip diff=short\n",
    );
    let dir = dir.path();
    let base = format!("{}output 1\n", lines());
    put(dir, "a.txt", &base);
    commit_all(dir);
    let staged = base.replace("line 2\n", "line two  \n");
    put(dir, "a.txt", &staged);
    stage(dir, "a.txt");
    put(
        dir,
        "a.txt",
        &staged
            .replace("line 7\n", "line seven\n")
            .replace("output 1", "output 2"),
    );
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let fixed = lines().replace("line 2\n", "line two\n");
    assert_eq!(git(dir, &["show", ":a.txt"]), fixed);
    assert_eq!(
        get(dir, "a.txt"),
        format!("{fixed}output 2\n").replace("line 7\n", "line seven\n")
    );
    nothing_left(dir);
}

#[test]
fn a_file_name_with_brackets_does_not_stage_its_neighbour() {
    let dir = project(
        "\"$RASP_BIN\" check --fix --rule trailing-whitespace {staged_files}",
        &[],
        "",
    );
    let dir = dir.path();
    put(dir, "[id].txt", &lines());
    put(dir, "i.txt", &lines());
    commit_all(dir);
    put(
        dir,
        "[id].txt",
        &lines().replace("line 2\n", "line two  \n"),
    );
    stage(dir, "[id].txt");
    put(dir, "i.txt", "not ready\n");
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(git(dir, &["show", ":i.txt"]), lines());
    assert_eq!(
        git(dir, &["show", ":./[id].txt"]),
        lines().replace("line 2\n", "line two\n")
    );
    assert_eq!(get(dir, "i.txt"), "not ready\n");
}

#[test]
fn unstaged_work_next_to_a_fix_stays_as_it_was() {
    let dir = project(
        "\"$RASP_BIN\" check --fix --rule trailing-whitespace {staged_files}",
        &[],
        "",
    );
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    commit_all(dir);
    put(dir, "a.txt", &lines().replace("line 2\n", "line two  \n"));
    stage(dir, "a.txt");
    let mine = lines().replace("line 2\n", "line two  and more\n");
    put(dir, "a.txt", &mine);
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("a.txt is as you left it"),
        "says what happened: {stderr}"
    );
    assert_eq!(get(dir, "a.txt"), mine);
    assert_eq!(
        git(dir, &["show", ":a.txt"]),
        lines().replace("line 2\n", "line two\n")
    );
    nothing_left(dir);
    let again = hook(dir);
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert_eq!(again.status.code(), Some(0), "{stderr}");
    assert_eq!(get(dir, "a.txt"), mine);
}

#[test]
fn a_file_deleted_after_staging_stays_deleted() {
    let dir = project("true", &[], "");
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    commit_all(dir);
    put(dir, "a.txt", "new\n");
    stage(dir, "a.txt");
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!dir.join("a.txt").exists());
    assert_eq!(git(dir, &["show", ":a.txt"]), "new\n");
}

#[test]
fn unstaged_work_comes_back_when_the_fixes_cannot_be_staged() {
    let dir = project(
        "\"$RASP_BIN\" check --fix --rule trailing-whitespace {staged_files} && : > .git/index.lock",
        &[],
        "",
    );
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    put(dir, "b.txt", &lines());
    commit_all(dir);
    let staged = lines().replace("line 2\n", "line two  \n");
    put(dir, "a.txt", &staged);
    put(dir, "b.txt", &staged);
    stage(dir, "a.txt");
    stage(dir, "b.txt");
    put(dir, "a.txt", &staged.replace("line 9\n", "line nine\n"));
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("index.lock"), "{stderr}");
    let fixed = lines().replace("line 2\n", "line two\n");
    assert_eq!(
        get(dir, "a.txt"),
        fixed.replace("line 9\n", "line nine\n"),
        "{stderr}"
    );
    nothing_left(dir);
}

fn kept(dir: &Path) -> Vec<String> {
    let mut texts = Vec::new();
    let mut left = vec![dir.join(".git/rasp-kept")];
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(
                std::fs::read_dir(path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        } else if let Ok(text) = std::fs::read_to_string(path) {
            texts.push(text);
        }
    }
    texts
}

#[test]
fn a_save_while_a_hook_runs_is_never_lost() {
    let typed = "line 9 typed while the hook ran\n";
    for run in ["exit 1", "true"] {
        let dir = project("sh ./hook.sh", &[], "");
        let dir = dir.path();
        put(dir, "a.txt", &lines());
        commit_all(dir);
        let staged = lines().replace("line 2\n", "line two\n");
        put(dir, "a.txt", &staged);
        stage(dir, "a.txt");
        let unstaged = staged.replace("line 9\n", "line nine\n");
        put(dir, "a.txt", &unstaged);
        let saved = staged.replace("line 9\n", typed);
        put(dir, "typed.txt", &saved);
        put(dir, "hook.sh", &format!("cp typed.txt a.txt\n{run}\n"));
        let out = hook(dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{stderr}");
        assert_eq!(get(dir, "a.txt"), unstaged, "{stderr}");
        if run == "true" {
            assert!(
                stderr.contains("the staged version has the changes"),
                "{stderr}"
            );
            assert_eq!(git(dir, &["show", ":a.txt"]), saved);
        } else {
            assert_eq!(kept(dir), [saved.as_str()], "{stderr}");
            drop(hook(dir));
            assert_eq!(kept(dir), [saved.as_str()], "the same text again");
            assert_eq!(git(dir, &["show", ":a.txt"]), staged);
        }
    }
}

#[test]
fn a_save_far_from_the_unstaged_work_is_joined_with_it() {
    let dir = project("sh ./hook.sh", &[], "");
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    commit_all(dir);
    let staged = lines().replace("line 2\n", "line two\n");
    put(dir, "a.txt", &staged);
    stage(dir, "a.txt");
    put(dir, "a.txt", &staged.replace("line 9\n", "line nine\n"));
    put(dir, "typed.txt", &staged.replace("line 5\n", "line five\n"));
    put(dir, "hook.sh", "cp typed.txt a.txt\nexit 1\n");
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert_eq!(
        get(dir, "a.txt"),
        staged
            .replace("line 9\n", "line nine\n")
            .replace("line 5\n", "line five\n")
    );
    nothing_left(dir);
}

#[test]
fn a_save_while_the_files_are_set_aside_is_never_lost() {
    let dir = project(
        "sh ./hook.sh",
        &[("filter.slow.smudge", "sh ./slow.sh")],
        "*.nb filter=slow\n",
    );
    let dir = dir.path();
    put(dir, "slow.sh", "cat\n");
    for file in ["a.txt", "b.nb"] {
        put(dir, file, &lines());
    }
    commit_all(dir);
    let staged = lines().replace("line 2\n", "line two\n");
    let unstaged = staged.replace("line 9\n", "line nine\n");
    for file in ["a.txt", "b.nb"] {
        put(dir, file, &staged);
        stage(dir, file);
        put(dir, file, &unstaged);
    }
    put(dir, "slow.sh", "cat\necho typed > a.txt\n");
    put(dir, "hook.sh", "touch ran\n");
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(!dir.join("ran").exists(), "{stderr}");
    assert_eq!(get(dir, "a.txt"), unstaged, "{stderr}");
    assert_eq!(get(dir, "b.nb"), unstaged, "{stderr}");
    assert_eq!(git(dir, &["show", ":a.txt"]), staged);
    assert_eq!(kept(dir), ["typed\n"], "{stderr}");
    assert!(stderr.contains("rasp-kept"), "{stderr}");
}

#[test]
fn unstaged_work_comes_back_when_git_cannot_compare_the_files() {
    let dir = project(
        "sh ./hook.sh",
        &[
            ("filter.json.clean", "sh ./clean.sh"),
            ("filter.json.smudge", "cat"),
            ("filter.json.required", "true"),
        ],
        "*.nb filter=json\n",
    );
    let dir = dir.path();
    put(dir, "clean.sh", "cat\n");
    let unstaged = lines().replace("line 9\n", "line nine\n");
    for file in ["a.txt", "b.nb"] {
        put(dir, file, &lines());
    }
    commit_all(dir);
    for file in ["a.txt", "b.nb"] {
        put(dir, file, &lines().replace("line 2\n", "line two\n"));
        stage(dir, file);
        put(dir, file, &unstaged);
    }
    put(
        dir,
        "hook.sh",
        "echo broken > b.nb\necho 'exit 1' > clean.sh\nexit 1\n",
    );
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert_eq!(get(dir, "a.txt"), unstaged, "{stderr}");
    assert_eq!(get(dir, "b.nb"), unstaged, "{stderr}");
    assert!(!dir.join(".git/rasp-unstaged").exists(), "{stderr}");
    assert_eq!(kept(dir), ["broken\n"], "{stderr}");
}

#[test]
fn a_staged_file_that_was_deleted_leaves_nothing_behind() {
    let dir = project(
        "\"$RASP_BIN\" check --fix --rule trailing-whitespace {staged_files}",
        &[],
        "",
    );
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    commit_all(dir);
    put(dir, "b.txt", "one  \n");
    stage(dir, "b.txt");
    std::fs::remove_file(dir.join("b.txt")).unwrap();
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!dir.join("b.txt").exists(), "{stderr}");
    assert_eq!(git(dir, &["show", ":b.txt"]), "one\n");
    nothing_left(dir);
}

#[test]
fn a_save_that_a_filter_hides_from_git_is_kept() {
    for (hook_ends, unstaged) in [("exit 1", "line 13\n"), ("exit 0", "line 13\noutput OLD\n")] {
        let dir = project("sh ./hook.sh", &[STRIP], "*.nb filter=strip -text\n");
        let dir = dir.path();
        put(dir, "a.nb", &lines());
        commit_all(dir);
        let staged = lines().replace("line 12\n", "line twelve\n");
        put(dir, "a.nb", &staged);
        stage(dir, "a.nb");
        let unstaged = [&staged, unstaged].concat();
        put(dir, "a.nb", &unstaged);
        let typed = [&staged, "output HOURS\n"].concat();
        put(dir, "typed", &typed);
        put(dir, "hook.sh", &format!("cp typed a.nb\n{hook_ends}\n"));
        let out = hook(dir);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(get(dir, "a.nb"), unstaged, "{stderr}");
        assert_eq!(kept(dir), [typed], "{stderr}");
        assert!(stderr.contains("rasp-kept"), "{stderr}");
        assert!(!out.status.success(), "{stderr}");
    }
}

#[test]
fn a_save_while_the_files_are_set_aside_that_a_filter_hides_is_kept() {
    let dir = project(
        "touch ran",
        &[STRIP, ("filter.slow.smudge", "sh ./slow.sh")],
        "*.nb filter=strip -text\n*.z filter=slow -text\n",
    );
    let dir = dir.path();
    put(dir, "slow.sh", "cat\n");
    let staged = lines().replace("line 2\n", "line two\n");
    let unstaged = [&staged, "line 13\n"].concat();
    for text in [&lines(), &staged] {
        for file in ["a.nb", "b.z"] {
            put(dir, file, text);
        }
        commit_or_stage(dir, *text == staged);
    }
    for file in ["a.nb", "b.z"] {
        put(dir, file, &unstaged);
    }
    let typed = [&staged, "output HOURS\n"].concat();
    put(dir, "typed", &typed);
    put(dir, "slow.sh", "cat\ncp typed a.nb\n");
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(!dir.join("ran").exists(), "{stderr}");
    assert_eq!(get(dir, "a.nb"), unstaged, "{stderr}");
    assert_eq!(get(dir, "b.z"), unstaged, "{stderr}");
    assert_eq!(kept(dir), [typed], "{stderr}");
}

fn commit_or_stage(dir: &Path, only_stage: bool) {
    if only_stage {
        stage(dir, ".");
    } else {
        commit_all(dir);
    }
}

#[cfg(unix)]
#[test]
fn a_partly_staged_link_and_a_name_like_a_git_stage_come_back() {
    use std::os::unix::fs::symlink;

    let dir = project("true", &[], "*.txt text eol=crlf\n");
    let dir = dir.path();
    put(dir, "a.txt", "other\n");
    put(dir, "0:a.txt", &lines());
    symlink("one", dir.join("link")).unwrap();
    commit_all(dir);
    put(dir, "0:a.txt", &lines().replace("line 2\n", "line two\n"));
    std::fs::remove_file(dir.join("link")).unwrap();
    symlink("two", dir.join("link")).unwrap();
    stage(dir, "0:a.txt");
    stage(dir, "link");
    let unstaged = lines().replace("line 9\n", "line nine\n");
    put(dir, "0:a.txt", &unstaged);
    std::fs::remove_file(dir.join("link")).unwrap();
    symlink("three", dir.join("link")).unwrap();
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(get(dir, "0:a.txt"), unstaged);
    let link = std::fs::read_link(dir.join("link")).unwrap();
    assert_eq!(link.to_str(), Some("three"));
    nothing_left(dir);
}

#[test]
fn a_staged_file_in_a_folder_that_was_deleted_leaves_no_folder() {
    let dir = project("true", &[], "");
    let dir = dir.path();
    std::fs::create_dir_all(dir.join("sub/deep")).unwrap();
    put(dir, "sub/deep/b.txt", "one\n");
    stage(dir, "sub/deep/b.txt");
    std::fs::remove_dir_all(dir.join("sub")).unwrap();
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!dir.join("sub").exists(), "{stderr}");
    nothing_left(dir);
}

#[test]
fn a_file_in_the_place_of_a_staged_folder_is_left_alone() {
    let dir = project("touch ran", &[], "");
    let dir = dir.path();
    put(dir, "a.txt", &lines());
    commit_all(dir);
    put(dir, "a.txt", "staged\n");
    std::fs::create_dir_all(dir.join("d")).unwrap();
    put(dir, "d/x", "hi\n");
    stage(dir, "a.txt");
    stage(dir, "d/x");
    put(dir, "a.txt", "unstaged\n");
    std::fs::remove_dir_all(dir.join("d")).unwrap();
    put(dir, "d", "file\n");
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("d is no folder any more"), "{stderr}");
    assert!(!dir.join("ran").exists(), "{stderr}");
    assert_eq!(get(dir, "d"), "file\n");
    assert_eq!(get(dir, "a.txt"), "unstaged\n");
    nothing_left(dir);
}

#[test]
fn a_filter_that_answers_differently_each_time_does_not_stop_a_commit() {
    let dir = project(
        "true",
        &[
            ("filter.stamp.clean", "sed s/@.*@/@@/"),
            ("filter.stamp.smudge", "sh ./stamp.sh"),
        ],
        "*.nb filter=stamp\n",
    );
    let dir = dir.path();
    put(
        dir,
        "stamp.sh",
        "echo >> .git/calls\nsed \"s/@@/@$(wc -l < .git/calls | tr -d ' ')@/\"\n",
    );
    let text = ["@@\n", &lines()].concat();
    put(dir, "a.nb", &text);
    commit_all(dir);
    put(dir, "a.nb", &text.replace("line 2\n", "line two\n"));
    stage(dir, "a.nb");
    let unstaged = text.replace("line 9\n", "line nine\n");
    put(dir, "a.nb", &unstaged);
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(get(dir, "a.nb"), unstaged, "{stderr}");
    nothing_left(dir);
}

#[test]
fn a_fix_in_a_file_with_an_id_is_not_taken_for_a_save() {
    let dir = project(
        "sed \"s/^line 9$/line fixed/\" {staged_files} > out && cp out {staged_files}",
        &[],
        "*.txt ident\n",
    );
    let dir = dir.path();
    let text = ["$Id$ $$Id$$\n", &lines()].concat();
    put(dir, "a.txt", &text);
    commit_all(dir);
    put(dir, "a.txt", &text.replace("line 2\n", "line two\n"));
    stage(dir, "a.txt");
    let unstaged = text.replace("line 9\n", "line nine\n");
    put(dir, "a.txt", &unstaged);
    let out = hook(dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("only the staged version has the changes"),
        "{stderr}"
    );
    assert_eq!(get(dir, "a.txt"), unstaged, "{stderr}");
    assert!(git(dir, &["show", ":a.txt"]).contains("line fixed"));
    nothing_left(dir);
}

#[test]
fn a_fix_next_to_unstaged_work_reaches_every_name_of_the_file() {
    let check = "run = 'rasp check --fix {staged_files}'\n";
    let command = "[[hooks.pre-commit.commands]]\n";
    for (settings, code) in [
        (format!("{command}{check}"), 0),
        (format!("{command}{check}stage_fixed = false\n"), 0),
        (format!("{command}{check}{command}run = 'exit 3'\n"), 1),
    ] {
        let dir = project("", &[], "");
        let dir = dir.path();
        put(dir, "rasp.toml", &settings);
        put(dir, "a.txt", &lines());
        commit_all(dir);
        let other = tempfile::tempdir_in(dir.parent().unwrap()).unwrap();
        let link = other.path().join("link.txt");
        std::fs::hard_link(dir.join("a.txt"), &link).unwrap();
        let staged = lines().replace("line 1\n", "line 1   \n");
        put(dir, "a.txt", &staged);
        stage(dir, "a.txt");
        put(
            dir,
            "a.txt",
            &staged.replace("line 12\n", "line 12 unstaged\n"),
        );
        let out = hook(dir);
        let expected = lines().replace("line 12\n", "line 12 unstaged\n");
        assert_eq!(out.status.code(), Some(code), "{settings}: {out:?}");
        assert_eq!(get(dir, "a.txt"), expected, "{settings}: {out:?}");
        assert_eq!(std::fs::read_to_string(&link).unwrap(), expected);
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("next to"),
            "{settings}: {out:?}"
        );
        nothing_left(dir);
    }
}

#[test]
fn hook_runs_at_the_same_time_lose_no_unstaged_edits() {
    for round in 0..8 {
        let dir = project("git --version", &[], "");
        let dir = dir.path();
        let names: Vec<String> = (0..8).map(|at| format!("{at}.txt")).collect();
        for text in ["one\n", "two\n"] {
            for name in &names {
                put(dir, name, text);
            }
            drop(git(dir, &["add", "-A"]));
            if text == "one\n" {
                commit_all(dir);
            }
        }
        for name in &names {
            put(dir, name, &format!("mine in {name}\n"));
        }
        let runs = [(); 3].map(|()| {
            hook_command(dir)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        });
        let ended = runs.map(|run| run.wait_with_output().unwrap());
        for name in &names {
            let text = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
            assert_eq!(
                text,
                format!("mine in {name}\n"),
                "round {round}: {ended:?}"
            );
        }
        nothing_left(dir);
        for out in &ended {
            let told = String::from_utf8_lossy(&out.stderr);
            assert!(
                out.status.success() || told.contains("commit again"),
                "{told}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_look_at_the_files_while_another_run_has_them_stages_no_unstaged_edit() {
    use std::os::unix::fs::PermissionsExt as _;

    let wait = |file: &str| {
        format!("n=0; while [ ! -e ../{file} ] && [ $n -lt 75 ]; do sleep 0.02; n=$((n+1)); done")
    };
    let first = format!(
        "if [ -n \"$FIRST\" ]; then touch ../held; {}; fi",
        wait("looked")
    );
    let top = tempfile::tempdir().unwrap();
    let room = project(&first, &[], "");
    let dir = &top.path().join("repo");
    std::fs::rename(room.path(), dir).unwrap();
    put(dir, "a.txt", "old\n");
    commit_all(dir);
    put(dir, "a.txt", "staged\n");
    stage(dir, "a.txt");
    put(dir, "a.txt", "staged\nnot staged\n");

    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap()
        .stdout;
    let slow = format!(
        "#!/bin/sh\ncase \"$*\" in *\"diff --name-only -z\") ;; *) exec {real} \"$@\";; esac\nmkdir ../once 2>/dev/null || exec {real} \"$@\"\ntouch ../asked\n{}\n{real} \"$@\"\ntouch ../looked\n{}\n",
        wait("held"),
        wait("ended"),
        real = String::from_utf8(real).unwrap().trim(),
    );
    let bin = top.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("git"), slow).unwrap();
    std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let second = std::thread::spawn({
        let mut second = hook_command(dir);
        _ = second.env("PATH", path);
        move || second.output().unwrap()
    });
    while !top.path().join("asked").exists() && !second.is_finished() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let first = hook_command(dir).env("FIRST", "1").output().unwrap();
    std::fs::write(top.path().join("ended"), "").unwrap();
    let second = second.join().unwrap();
    let said = [first.stderr, second.stderr].map(|said| String::from_utf8(said).unwrap());
    assert!(top.path().join("looked").exists(), "{said:?}");
    assert_eq!(git(dir, &["show", ":a.txt"]), "staged\n", "{said:?}");
    assert_eq!(get(dir, "a.txt"), "staged\nnot staged\n", "{said:?}");
    nothing_left(dir);
}
