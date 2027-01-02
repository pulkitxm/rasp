#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

fn run(dir: &Path, program: &str, args: &[&str]) -> Output {
    let mut command = Command::new(program);
    _ = command.args(args).current_dir(dir).env("RASP_BIN", RASP);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            _ = command.env_remove(key);
        }
    }
    command
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "protocol.file.allow")
        .env("GIT_CONFIG_VALUE_0", "always")
        .env_remove("RASP_HOOK")
        .env_remove("RASP_SKIP_HOOKS")
        .output()
        .unwrap()
}

fn told(out: &Output) -> String {
    [&out.stdout, &out.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .concat()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, "git", args);
    assert!(out.status.success(), "git {args:?}: {}", told(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn passes(out: &Output) -> String {
    let said = told(out);
    assert!(out.status.success(), "{said}");
    said
}

fn start(dir: &Path, args: &[&str]) {
    std::fs::create_dir_all(dir).unwrap();
    drop(git(dir, &[&["init", "-q", "-b", "main"], args].concat()));
    for (key, value) in [
        ("user.email", "dev@example.com"),
        ("user.name", "dev"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
        ("core.symlinks", "true"),
    ] {
        drop(git(dir, &["config", key, value]));
    }
}

struct Project {
    room: tempfile::TempDir,
    dir: PathBuf,
}

impl Project {
    fn path(&self) -> &Path {
        &self.dir
    }

    fn put(&self, file: &str, text: &str) {
        let path = self.dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn get(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.dir, args)
    }

    fn commit(&self) -> Output {
        run(&self.dir, "git", &["commit", "-q", "-m", "next"])
    }

    fn save(&self) {
        drop(self.git(&["add", "-A"]));
        drop(self.git(&["commit", "-q", "--no-verify", "-m", "base"]));
    }

    fn nothing_left(&self) {
        let folder = self.git(&["rev-parse", "--absolute-git-dir"]);
        let left: Vec<String> = std::fs::read_dir(folder.trim())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("rasp") || name.contains(".lock"))
            .collect();
        assert!(left.is_empty(), "left in the git directory: {left:?}");
    }
}

fn project_with(config: &str, args: &[&str]) -> Project {
    let room = tempfile::tempdir().unwrap();
    let dir = room.path().join("project");
    start(&dir, args);
    let project = Project { room, dir };
    project.put("rasp.toml", config);
    project.save();
    drop(passes(&run(&project.dir, RASP, &["hooks", "install"])));
    project
}

fn project(hook: &str, command: &str) -> Project {
    project_with(
        &format!("[[hooks.{hook}.commands]]\nname = 'own'\nrun = '''{command}'''\n"),
        &[],
    )
}

const FIX: &str = r#"for f in {staged_files}; do sed "s/bad/good/" "$f" > "$f.new" && cat "$f.new" > "$f" && rm "$f.new"; done"#;

#[cfg(unix)]
#[test]
fn a_file_that_takes_the_place_of_a_link_is_checked_as_it_is_staged() {
    let project = project("pre-commit", "cat {staged_files} > ../seen");
    std::os::unix::fs::symlink("rasp.toml", project.dir.join("a.txt")).unwrap();
    project.save();
    std::fs::remove_file(project.dir.join("a.txt")).unwrap();
    project.put("a.txt", "staged\n");
    drop(project.git(&["add", "a.txt"]));
    project.put("a.txt", "unstaged\n");
    let said = passes(&project.commit());
    let seen = std::fs::read_to_string(project.room.path().join("seen"));
    assert_eq!(seen.unwrap_or_default(), "staged\n", "{said}");
    assert_eq!(project.get("a.txt"), "unstaged\n");
    assert_eq!(project.git(&["show", "HEAD:a.txt"]), "staged\n");
    project.nothing_left();
}

#[cfg(unix)]
#[test]
fn a_hook_never_follows_a_staged_link_to_a_file_that_is_not_staged() {
    let project = project("pre-commit", "echo {files} >> ../seen");
    project.put("real.txt", "not staged\n");
    std::os::unix::fs::symlink("real.txt", project.dir.join("link.txt")).unwrap();
    drop(project.git(&["add", "link.txt"]));
    let said = passes(&project.commit());
    assert!(said.contains("no matching files"), "{said}");
    project.put("b.txt", "b\n");
    std::fs::remove_file(project.dir.join("link.txt")).unwrap();
    std::os::unix::fs::symlink("b.txt", project.dir.join("link.txt")).unwrap();
    drop(project.git(&["add", "link.txt", "b.txt"]));
    let args = ["hooks", "run", "pre-commit"];
    drop(passes(&run(project.path(), RASP, &args)));
    let args = ["hooks", "run", "pre-commit", "--all-files"];
    drop(passes(&run(project.path(), RASP, &args)));
    let seen = std::fs::read_to_string(project.room.path().join("seen")).unwrap();
    assert_eq!(seen, "b.txt\nb.txt rasp.toml\n");
}

#[test]
fn a_hook_leaves_the_files_of_a_staged_submodule_alone() {
    let project = project("pre-commit", "echo {files} >> ../seen");
    let other = project.room.path().join("other");
    start(&other, &[]);
    std::fs::write(other.join("x.yaml"), "a:   1\n").unwrap();
    drop(git(&other, &["add", "-A"]));
    drop(git(&other, &["commit", "-q", "-m", "one"]));
    drop(project.git(&["submodule", "add", "-q", "../other", "mod"]));
    let said = passes(&project.commit());
    let args = ["hooks", "run", "pre-commit", "--all-files"];
    drop(passes(&run(project.path(), RASP, &args)));
    let seen = std::fs::read_to_string(project.room.path().join("seen")).unwrap();
    assert_eq!(seen, ".gitmodules\n.gitmodules rasp.toml\n", "{said}");
}

#[cfg(unix)]
#[test]
fn scoped_runs_do_not_follow_a_link_to_a_file_outside_their_scope() {
    let project = project("pre-commit", "true");
    project.put("package.json", "{ \"workspaces\": [\"packages/*\"] }\n");
    project.put("packages/a/package.json", "{ \"name\": \"a\" }\n");
    project.put("packages/b/package.json", "{ \"name\": \"b\" }\n");
    project.put("packages/b/real.yaml", "a:   1\n");
    project.save();
    let link = project.dir.join("packages/a/link.yaml");
    std::os::unix::fs::symlink("../b/real.yaml", link).unwrap();
    for scope in ["--changed", "--affected", "--staged"] {
        drop(passes(&run(project.path(), RASP, &["fmt", scope])));
        assert_eq!(project.get("packages/b/real.yaml"), "a:   1\n", "{scope}");
        drop(project.git(&["add", "-A"]));
    }
}

#[test]
fn a_folder_in_the_place_of_a_staged_file_is_left_alone() {
    let project = project("pre-commit", "touch ../ran");
    project.put("a.txt", "staged\n");
    project.put("conf", "staged\n");
    drop(project.git(&["add", "-A"]));
    project.put("a.txt", "unstaged\n");
    std::fs::remove_file(project.dir.join("conf")).unwrap();
    project.put("conf/x", "not staged\n");
    let out = project.commit();
    let said = told(&out);
    assert!(!out.status.success(), "{said}");
    let reason = "conf is staged as a file, but a folder is in its place; move the folder away or unstage conf";
    assert!(said.contains(reason), "{said}");
    assert!(!project.room.path().join("ran").exists(), "{said}");
    assert_eq!(project.get("a.txt"), "unstaged\n");
    assert_eq!(project.get("conf/x"), "not staged\n");
    project.nothing_left();
}

#[cfg(target_os = "linux")]
#[test]
fn names_that_are_not_unicode_reach_the_commands_and_come_back() {
    use std::os::unix::ffi::OsStrExt as _;
    let project = project("pre-commit", FIX);
    let name = std::ffi::OsStr::from_bytes(b"it's \xe9\xff\n.txt");
    let path = project.dir.join(name);
    std::fs::write(&path, "bad\n2\n3\n4\n5\n").unwrap();
    drop(project.git(&["add", "-A"]));
    std::fs::write(&path, "bad\n2\n3\n4\nfive\n").unwrap();
    drop(passes(&project.commit()));
    let now = std::fs::read_to_string(&path).unwrap();
    assert_eq!(now, "good\n2\n3\n4\nfive\n");
    let files = project.git(&["ls-tree", "-r", "HEAD"]);
    let blob = files.split_whitespace().nth(2).unwrap();
    assert_eq!(project.git(&["show", blob]), "good\n2\n3\n4\n5\n");
    project.nothing_left();
}

#[cfg(target_os = "linux")]
#[test]
fn a_linked_worktree_of_a_folder_that_is_not_unicode_leaves_no_folder() {
    use std::os::unix::ffi::OsStrExt as _;
    let room = tempfile::tempdir().unwrap();
    let odd = std::ffi::OsStr::from_bytes(b"a\xe9 ");
    let main = room.path().join(odd);
    start(&main, &[]);
    let config = "[[hooks.pre-commit.commands]]\nrun = 'true'\n";
    std::fs::write(main.join("rasp.toml"), config).unwrap();
    drop(git(&main, &["add", "-A"]));
    drop(git(&main, &["commit", "-q", "-m", "base"]));
    drop(git(&main, &["worktree", "add", "-q", "../linked"]));
    let linked = room.path().join("linked");
    std::fs::write(linked.join("a.txt"), "staged\n").unwrap();
    drop(git(&linked, &["add", "-A"]));
    std::fs::write(linked.join("a.txt"), "unstaged\n").unwrap();
    drop(passes(&run(&linked, RASP, &["hooks", "run", "pre-commit"])));
    let text = std::fs::read_to_string(linked.join("a.txt")).unwrap();
    assert_eq!(text, "unstaged\n");
    let folders = std::fs::read_dir(room.path()).unwrap();
    let mut names: Vec<_> = folders.map(|entry| entry.unwrap().file_name()).collect();
    names.sort_unstable();
    assert_eq!(names, [odd, std::ffi::OsStr::new("linked")]);
}

#[test]
fn a_repository_with_long_object_names_can_delete_a_branch() {
    let room = tempfile::tempdir().unwrap();
    let there = room.path().join("there.git");
    let sha256 = "--object-format=sha256";
    start(&there, &["--bare", sha256]);
    let config = "[[hooks.pre-push.commands]]\nrun = 'echo files: {push_files}'\n";
    let project = project_with(config, &[sha256]);
    let there = there.to_string_lossy().replace('\\', "/");
    drop(project.git(&["remote", "add", "origin", &there]));
    let pushed = run(project.path(), "git", &["push", "origin", "HEAD:x"]);
    let said = passes(&pushed);
    assert!(said.contains("files: rasp.toml"), "{said}");
    let deleted = run(project.path(), "git", &["push", "origin", ":x"]);
    let said = passes(&deleted);
    assert!(said.contains("no matching files"), "{said}");
}

#[test]
fn a_push_checks_what_only_a_merge_changed() {
    let project = project("pre-push", "echo files: {push_files}");
    let there = project.room.path().join("there.git");
    start(&there, &["--bare"]);
    project.put("a.txt", "1\n");
    project.put("b.txt", "1\n");
    project.save();
    drop(project.git(&["checkout", "-q", "-b", "one"]));
    project.put("a.txt", "2\n");
    project.save();
    drop(project.git(&["checkout", "-q", "main"]));
    project.put("b.txt", "2\n");
    project.save();
    drop(project.git(&["remote", "add", "origin", "../there.git"]));
    let args = ["push", "-q", "--no-verify", "origin", "main", "one"];
    drop(project.git(&args));
    drop(project.git(&["merge", "-q", "--no-commit", "one"]));
    project.put("c.txt", "only in the merge\n");
    project.save();
    let pushed = run(project.path(), "git", &["push", "origin", "HEAD:new"]);
    let said = passes(&pushed);
    assert!(said.contains("files: c.txt\n"), "{said}");
}

#[test]
fn an_amended_commit_names_the_files_that_it_changed() {
    let project = project("post-rewrite", "echo files: {files}");
    project.put("a.txt", "1\n");
    project.save();
    project.put("b.txt", "1\n");
    drop(project.git(&["add", "b.txt"]));
    let amend = ["commit", "-q", "--amend", "-m", "next"];
    let said = passes(&run(project.path(), "git", &amend));
    assert!(said.contains("files: b.txt\n"), "{said}");
    project.put("d.txt", "1\n");
    project.save();
    drop(project.git(&["reset", "-q", "--hard", "HEAD^"]));
    project.put("c.txt", "1\n");
    drop(project.git(&["add", "c.txt"]));
    let said = passes(&run(project.path(), "git", &amend));
    assert!(said.contains("files: c.txt\n"), "{said}");
}

#[test]
fn a_hook_that_git_runs_for_a_command_of_a_hook_runs_too() {
    let config = "[[hooks.pre-commit.commands]]\nrun = 'git checkout -q HEAD -- a.txt'\n[[hooks.post-checkout.commands]]\nrun = 'touch ../ran'\n";
    let project = project_with(config, &[]);
    project.put("a.txt", "1\n");
    project.save();
    project.put("b.txt", "staged\n");
    drop(project.git(&["add", "b.txt"]));
    project.put("b.txt", "unstaged\n");
    let said = passes(&project.commit());
    assert!(project.room.path().join("ran").exists(), "{said}");
    assert_eq!(project.get("b.txt"), "unstaged\n");
    project.nothing_left();
}

#[cfg(unix)]
#[test]
fn a_hook_for_changes_of_the_index_is_not_started_by_its_own_fixes() {
    let config = "[hooks.post-index-change]\nstage_fixed = true\n[[hooks.post-index-change.commands]]\nrun = 'echo fixed >> a.txt; echo ran >> ../ran; test $(wc -l < ../ran) -lt 9'\n";
    let project = project_with(config, &[]);
    project.put("a.txt", "1\n");
    drop(project.git(&["-c", "core.hooksPath=/dev/null", "add", "a.txt"]));
    project.put("b.txt", "2\n");
    let before = std::fs::read_to_string(project.room.path().join("ran")).unwrap_or_default();
    drop(project.git(&["add", "b.txt"]));
    let ran = std::fs::read_to_string(project.room.path().join("ran")).unwrap();
    assert_eq!(ran.lines().count(), before.lines().count() + 1);
}

#[test]
fn a_commit_of_named_files_leaves_its_fixes_staged() {
    let project = project("pre-commit", FIX);
    project.put("a.txt", "1\n");
    project.save();
    project.put("a.txt", "bad\n");
    project.put("b.txt", "bad\n");
    drop(project.git(&["add", "b.txt"]));
    let args = ["commit", "-q", "-m", "next", "--", "a.txt"];
    drop(passes(&run(project.path(), "git", &args)));
    assert_eq!(project.git(&["show", "HEAD:a.txt"]), "good\n");
    assert_eq!(project.git(&["show", ":a.txt"]), "good\n");
    assert_eq!(project.git(&["status", "--short"]), "A  b.txt\n");
    assert_eq!(project.git(&["show", ":b.txt"]), "bad\n");
    project.nothing_left();
}

#[test]
fn a_fix_outside_a_sparse_checkout_is_staged() {
    let project = project("pre-commit", FIX);
    project.put("out/a.txt", "1\n");
    project.save();
    let sparse = ["sparse-checkout", "set", "--no-cone", "/*", "!/out/"];
    drop(project.git(&sparse));
    project.put("out/a.txt", "bad\n");
    drop(project.git(&["add", "--sparse", "out/a.txt"]));
    drop(passes(&project.commit()));
    assert_eq!(project.git(&["show", "HEAD:out/a.txt"]), "good\n");
    assert_eq!(project.get("out/a.txt"), "good\n");
}

#[test]
fn a_fix_of_a_tracked_file_in_an_ignored_folder_is_staged() {
    let project = project("pre-commit", FIX);
    project.put(".gitignore", "/.vscode/\n");
    project.put(".vscode/a.txt", "1\n");
    drop(project.git(&["add", "-f", ".vscode/a.txt"]));
    project.save();
    project.put(".vscode/a.txt", "bad\n");
    project.put("b.txt", "bad\n");
    drop(project.git(&["add", "-A"]));
    drop(passes(&project.commit()));
    assert_eq!(project.git(&["show", "HEAD:.vscode/a.txt"]), "good\n");
    assert_eq!(project.git(&["show", "HEAD:b.txt"]), "good\n");
    assert_eq!(project.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_file_with_the_name_of_an_argument_is_passed_as_it_is() {
    let project = project("pre-commit", "cat {staged_files} {1} > ../seen");
    project.put("a{1}.txt", "text\n");
    drop(project.git(&["add", "-A"]));
    drop(passes(&project.commit()));
    let seen = std::fs::read_to_string(project.room.path().join("seen")).unwrap();
    assert_eq!(seen, "text\n");
}

#[test]
fn a_migration_can_delete_the_old_hooks_in_a_second_run_as_it_says() {
    let room = tempfile::tempdir().unwrap();
    let dir = room.path().to_path_buf();
    start(&dir, &[]);
    let project = Project { room, dir };
    project.put(".husky/pre-commit", "echo hi\n");
    project.put("lefthook.yml", "# pre-commit:\n#   parallel: true\n");
    let migrate = |more: &[&str]| {
        let args = [&["hooks", "migrate"], more].concat();
        run(project.path(), RASP, &args)
    };
    let said = passes(&migrate(&[]));
    assert!(said.contains("rerun with --remove-sources"), "{said}");
    let written = project.get("rasp.toml");
    let said = passes(&migrate(&["--remove-sources"]));
    assert_eq!(project.get("rasp.toml"), written, "{said}");
    assert!(!project.dir.join(".husky").exists(), "{said}");
    project.put(".husky/pre-commit", "echo other\n");
    let out = migrate(&["--remove-sources"]);
    assert!(told(&out).contains("already has [hooks]"), "{out:?}");
    assert!(project.dir.join(".husky/pre-commit").exists());
}

const MANY: usize = 1500;

fn many(parallel: bool, command: &str) -> Project {
    let project = project_with(
        &format!(
            "[hooks.pre-commit]\nparallel = {parallel}\ncommands = [{{ name = 'own', run = '''{command}''' }}]\n"
        ),
        &[],
    );
    let long = "a-name-that-is-long".repeat(5);
    for number in 0..MANY {
        project.put(&format!("{long}-{number}"), "bad\n");
    }
    drop(project.git(&["add", "-A"]));
    project
}

#[test]
fn a_commit_of_more_files_than_fit_in_one_command_runs_it_in_parts() {
    let command = "echo {staged_files} >> ../seen; for f in {staged_files}; do case $f in *-1499) echo good > $f;; esac; done; echo part";
    for parallel in [true, false] {
        let project = many(parallel, command);
        let said = passes(&project.commit());
        assert!(said.contains("restaged 1 fixed file"), "{said}");
        let seen = std::fs::read_to_string(project.room.path().join("seen")).unwrap();
        assert!(seen.lines().count() > 1, "one part, parallel = {parallel}");
        assert_eq!(said.matches("part\n").count(), seen.lines().count());
        let mut names: Vec<&str> = seen.split_whitespace().collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), MANY, "parallel = {parallel}");
        let last = names.iter().find(|name| name.ends_with("-1499")).unwrap();
        assert_eq!(project.git(&["show", &format!("HEAD:{last}")]), "good\n");
    }
}

#[test]
fn a_failure_in_one_part_of_a_long_list_blocks_the_commit() {
    for parallel in [true, false] {
        let command = "for f in {staged_files}; do case $f in *-0) exit 3;; esac; done";
        let project = many(parallel, command);
        let out = project.commit();
        let said = told(&out);
        assert!(!out.status.success(), "parallel = {parallel}: {said}");
        assert!(said.contains("fail own exit 3"), "{said}");
    }
}

#[cfg(unix)]
fn stopped(parallel: bool, signal: rustix::process::Signal) {
    use std::os::unix::process::CommandExt as _;
    let command =
        "touch ../began; for turn in $(seq 600); do [ -e ../over ] && exit 0; sleep 0.1; done";
    let project = project_with(
        &format!(
            "[hooks.pre-commit]\nparallel = {parallel}\ncommands = [{{ name = \"slow\", run = \"{command}\" }}]\n"
        ),
        &[],
    );
    project.put("a.txt", "staged\n");
    drop(project.git(&["add", "a.txt"]));
    project.put("a.txt", "unstaged\n");
    let mut child = Command::new(RASP)
        .args(["hooks", "run", "pre-commit"])
        .current_dir(project.path())
        .process_group(0)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let began = std::time::Instant::now();
    while !project.room.path().join("began").exists() {
        assert!(began.elapsed().as_secs() < 60, "it never began");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let group = rustix::process::Pid::from_child(&child);
    rustix::process::kill_process_group(group, signal).unwrap();
    let status = child.wait().unwrap();
    std::fs::write(project.room.path().join("over"), "").unwrap();
    let what = format!("{signal:?}, parallel = {parallel}");
    assert_eq!(status.code(), Some(1), "{what}");
    assert_eq!(project.get("a.txt"), "unstaged\n", "{what}");
    assert_eq!(project.git(&["show", ":a.txt"]), "staged\n", "{what}");
    project.nothing_left();
}

#[cfg(unix)]
#[test]
fn a_hook_that_is_stopped_fails_and_puts_unstaged_work_back() {
    use rustix::process::Signal;
    signals::are_heard();
    for (name, signal) in [
        ("INT", Signal::INT),
        ("TERM", Signal::TERM),
        ("HUP", Signal::HUP),
    ] {
        let script = format!("trap 'exit 3' {name}; kill -{name} $$; exit 0");
        let heard = run(Path::new("."), "sh", &["-c", &script]);
        if heard.status.code() != Some(3) {
            continue;
        }
        for parallel in [true, false] {
            stopped(parallel, signal);
        }
    }
}

#[cfg(unix)]
#[test]
fn a_signal_while_unstaged_work_is_put_back_does_not_stop_that() {
    signals::are_heard();
    let project = project("pre-commit", FIX);
    for file in ["a.txt", "b.txt"] {
        project.put(file, "bad\n2\n3\n4\n5\n");
    }
    drop(project.git(&["add", "-A"]));
    for file in ["a.txt", "b.txt"] {
        project.put(file, "bad\n2\n3\n4\nfive\n");
    }
    let real = told(&run(project.path(), "sh", &["-c", "command -v git"]));
    let folder = project.room.path().join("bin");
    std::fs::create_dir_all(&folder).unwrap();
    let ran = project.room.path().join("ran");
    let script = format!(
        "#!/bin/sh\nfor arg; do case $arg in merge-file) touch '{0}'; kill -TERM $PPID; sleep 0.2;; rasp-kept) [ ! -e '{0}' ] || exit 130;; esac; done\nexec '{1}' \"$@\"\n",
        ran.display(),
        real.trim()
    );
    std::fs::write(folder.join("text"), script).unwrap();
    let args = ["-c", "cat text > git && chmod +x git"];
    drop(passes(&run(&folder, "sh", &args)));
    let path = std::env::var("PATH").unwrap();
    let out = Command::new(RASP)
        .args(["hooks", "run", "pre-commit"])
        .current_dir(project.path())
        .env("PATH", format!("{}:{path}", folder.display()))
        .output()
        .unwrap();
    let said = told(&out);
    assert!(ran.exists(), "{said}");
    for file in ["a.txt", "b.txt"] {
        assert_eq!(project.get(file), "good\n2\n3\n4\nfive\n", "{said}");
    }
    project.nothing_left();
}
