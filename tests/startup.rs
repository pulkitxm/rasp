use std::path::Path;
use std::process::{Command, Output, Stdio};

fn rasp(root: &Path, home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GIT_CONFIG_SYSTEM", home.join("no system file"))
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("XDG_CONFIG_HOME");
    command
}

fn shown(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn project(folder: &Path) -> std::path::PathBuf {
    let root = folder.join("a project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("kept.rs"), "fn main() {}\n").unwrap();
    std::fs::write(root.join("hidden.py"), "main = 1\n").unwrap();
    root
}

const FAST: [&[&str]; 3] = [
    &["files"],
    &["loc", "--files"],
    &["grep", "-l", "main", "."],
];

#[test]
fn a_broken_configuration_does_not_stop_the_commands_that_never_read_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path());
    std::fs::write(root.join("rasp.toml"), "[fmt\nlint = \n").unwrap();
    std::fs::write(root.join("biome.json"), "{ \"formatter\": ").unwrap();
    for args in FAST.iter().filter(|args| args[0] != "loc") {
        let text = shown(&rasp(&root, dir.path(), args).output().unwrap());
        assert!(text.contains("kept.rs"), "{args:?} {text}");
    }
    let output = rasp(&root, dir.path(), &["fmt", "--check"])
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0), "{output:?}");
}

#[test]
fn files_that_git_is_told_to_ignore_everywhere_stay_hidden() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path());
    let list = dir.path().join("list");
    std::fs::write(&list, "hidden.py\n").unwrap();
    let config = format!(
        "[core]\n\tExcludesFile = {}\n",
        list.display().to_string().replace('\\', "/")
    );
    let homes = [
        ("home", ".gitconfig", config.as_str()),
        ("config", ".config/git/config", config.as_str()),
        ("default", ".config/git/ignore", "hidden.py\n"),
    ];
    for (home, file, text) in homes {
        let home = dir.path().join(home);
        let file = home.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        for args in FAST {
            let text = shown(&rasp(&root, &home, args).output().unwrap());
            assert!(text.contains("kept.rs"), "{file:?} {args:?} {text}");
            assert!(!text.contains("hidden.py"), "{file:?} {args:?} {text}");
        }
    }
    let moved = dir.path().join("moved");
    std::fs::create_dir_all(moved.join("git")).unwrap();
    std::fs::write(moved.join("git/ignore"), "hidden.py\n").unwrap();
    for args in FAST {
        let empty = dir.path();
        let text = shown(&rasp(&root, empty, args).output().unwrap());
        assert!(text.contains("hidden.py"), "{args:?} {text}");
        let output = rasp(&root, empty, args)
            .env("XDG_CONFIG_HOME", &moved)
            .output()
            .unwrap();
        let text = shown(&output);
        assert!(!text.contains("hidden.py"), "{args:?} {text}");
    }
}

#[cfg(unix)]
#[test]
fn a_git_configuration_that_can_be_read_only_once_still_counts() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path());
    let list = dir.path().join("list");
    std::fs::write(&list, "hidden.py\n").unwrap();
    for args in FAST {
        let words: Vec<String> = std::iter::once(env!("CARGO_BIN_EXE_rasp"))
            .chain(args.iter().copied())
            .map(|word| format!("'{word}'"))
            .collect();
        let script = format!(
            "printf '[core]\\nexcludesFile = %s\\n' \"$LIST\" | GIT_CONFIG_GLOBAL=/dev/fd/3 {} 3<&0 </dev/null",
            words.join(" ")
        );
        let output = Command::new("sh")
            .args(["-c", &script])
            .current_dir(&root)
            .env("LIST", &list)
            .env("HOME", dir.path())
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap();
        let text = shown(&output);
        assert!(text.contains("kept.rs"), "{args:?} {text}");
        assert!(!text.contains("hidden.py"), "{args:?} {text}");
    }
}

#[test]
fn grep_knows_every_file_type_when_one_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path());
    let run = |args: &[&str]| shown(&rasp(&root, dir.path(), args).output().unwrap());
    assert_eq!(run(&["grep", "-l", "-trust", "main"]), "kept.rs\n");
    assert_eq!(run(&["grep", "-l", "-Trust", "main"]), "hidden.py\n");
    let types = run(&["grep", "--type-list"]);
    assert!(types.contains("rust: *.rs\n"), "{types}");
}

#[cfg(target_os = "linux")]
fn pages_touched(mut command: Command) -> u64 {
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stat = format!("/proc/{}/stat", child.id());
    let pages = loop {
        let text = std::fs::read_to_string(&stat).unwrap();
        let fields: Vec<&str> = text
            .rsplit_once(')')
            .unwrap()
            .1
            .split_whitespace()
            .collect();
        if fields[0] == "Z" {
            break fields[7].parse().unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    _ = child.wait().unwrap();
    pages
}

#[cfg(target_os = "linux")]
fn on_one_processor(command: &Command) -> Command {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let allowed = status
        .lines()
        .find_map(|line| line.strip_prefix("Cpus_allowed_list:"))
        .unwrap()
        .trim();
    let first = allowed.split(['-', ',']).next().unwrap();
    let mut pinned = Command::new("taskset");
    _ = pinned
        .args(["-c", first])
        .arg(command.get_program())
        .args(command.get_args())
        .current_dir(command.get_current_dir().unwrap())
        .stdin(Stdio::null());
    for (name, value) in command.get_envs() {
        _ = match value {
            Some(value) => pinned.env(name, value),
            None => pinned.env_remove(name),
        };
    }
    pinned
}

#[cfg(target_os = "linux")]
#[test]
fn the_fast_commands_do_not_load_the_formatters_and_the_linters() {
    const PARTS_OF_FMT: u64 = 4;
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path());
    let least = |args: &[&str]| {
        (0..3)
            .map(|_| pages_touched(on_one_processor(&rasp(&root, dir.path(), args))))
            .min()
            .unwrap()
    };
    let mut seen = Vec::new();
    let is_light = (0..8).any(|_| {
        let version = least(&["--version"]);
        let more = |args: &[&str]| least(args).saturating_sub(version);
        let formatted = more(&["fmt", "--check", "kept.rs", "hidden.py"]);
        let pages = [&["files"][..], &["loc"], &["grep", "-l", "main", "."]].map(more);
        seen.push((version, formatted, pages));
        pages.iter().all(|more| more * PARTS_OF_FMT < formatted)
    });
    assert!(
        is_light,
        "pages of --version, and how many more fmt and [files, loc, grep] touched: {seen:?}"
    );
}
