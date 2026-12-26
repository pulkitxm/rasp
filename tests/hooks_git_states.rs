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
    _room: tempfile::TempDir,
    dir: PathBuf,
}

impl Project {
    fn put(&self, file: &str, text: &str) {
        let path = self.dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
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
    let project = Project { _room: room, dir };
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
    let odd = std::ffi::OsStr::from_bytes(b"caf\xe9 ");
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
