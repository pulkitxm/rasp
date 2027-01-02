use std::io::Read as _;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;
use std::time::{Duration, Instant};

use crate::running::runs;
use crate::watching::Project;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn fake(project: &Project, name: &str, body: &str) -> PathBuf {
    let path = project.outside().join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn wait_for(path: &Path) -> String {
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.ends_with('\n')
        {
            return text;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{} never came", path.display())
}

#[test]
fn the_exit_code_says_whether_findings_remain() {
    for (text, args, code) in [
        ("debugger;\n", &["--only", "check"][..], 0),
        ("debugger;\n", &["--only", "check", "--exit-code"], 1),
        ("let a;\n", &["--only", "check", "--exit-code"], 0),
    ] {
        let project = Project::new(&[("a.js", text)]);
        let mut watch = project.watch(args);
        drop(watch.next());
        assert_eq!(watch.interrupt().code(), Some(code), "{args:?}");
    }
}

#[test]
fn ctrl_c_leaves_no_process_behind() {
    for signal in ["INT", "TERM"] {
        for body in ["sleep 300", "trap '' TERM INT\nsleep 300"] {
            let project = Project::new(&[("a.sh", "echo 1\n")]);
            let pid = project.outside().join("pid");
            let tool = fake(
                &project,
                "shellcheck",
                &format!("echo $$ > \"{}\"\n{body}", pid.display()),
            );
            let mut watch = project.watch_with(&["--only", "lint"], &[("RASP_SHELLCHECK", &tool)]);
            let pid = wait_for(&pid).trim().to_owned();
            let alive = || runs(&pid, &[tool.to_str().unwrap()]);
            assert!(alive());
            let started = Instant::now();
            watch.signal(signal);
            assert_eq!(watch.wait().code(), Some(0));
            assert!(started.elapsed() < Duration::from_secs(20));
            let end = Instant::now() + Duration::from_secs(3);
            while alive() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(!alive(), "{signal} left {pid} running");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_first_process_of_a_container_stops_in_order() {
    let alone = [
        "--user",
        "--map-root-user",
        "--pid",
        "--fork",
        "--kill-child",
    ];
    if !Command::new("unshare")
        .args(alone)
        .args(["pgrep", "--version"])
        .stdout(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    {
        return;
    }
    let project = Project::new(&[("a.js", "debugger;\n")]);
    let rasp = project.rasp(&["watch", "--only", "check", "--exit-code"]);
    let mut inside = Command::new("unshare");
    _ = inside
        .args(alone)
        .arg(rasp.get_program())
        .args(rasp.get_args())
        .current_dir(rasp.get_current_dir().unwrap());
    for (name, value) in rasp.get_envs() {
        _ = match value {
            Some(value) => inside.env(name, value),
            None => inside.env_remove(name),
        };
    }
    let mut watch = crate::watching::Watch::start(inside);
    drop(watch.next());
    let found = Command::new("pgrep")
        .args(["-x", "rasp", "-P", &watch.pid().to_string()])
        .output()
        .unwrap();
    let pid = String::from_utf8(found.stdout).unwrap();
    let sent = Command::new("kill")
        .args(["-TERM", pid.trim()])
        .status()
        .unwrap();
    assert!(sent.success());
    assert_eq!(watch.wait().code(), Some(1), "{:?}", watch.seen);
}

#[test]
fn ctrl_c_during_a_burst_stops() {
    for round in 0..5 {
        let project = Project::new(&[("a.py", "import os\n")]);
        let mut watch = project.watch(&[]);
        drop(watch.next());
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for index in 0..200 {
                    project.write(&format!("gen/f{index}.py"), "import os\n");
                    std::thread::sleep(Duration::from_millis(3));
                }
            });
            std::thread::sleep(Duration::from_millis(100 + 90 * round));
            assert_eq!(watch.interrupt().code(), Some(0));
            writer.join().unwrap();
        });
    }
}

#[test]
fn a_check_that_has_not_finished_is_not_a_success() {
    let project = Project::new(&[("a.sh", "echo 1\n")]);
    let started = project.outside().join("started");
    let tool = fake(
        &project,
        "shellcheck",
        &format!("echo run > \"{}\"\nsleep 60", started.display()),
    );
    let mut watch = project.watch_with(&["--exit-code"], &[("RASP_SHELLCHECK", &tool)]);
    drop(wait_for(&started));
    assert_eq!(watch.interrupt().code(), Some(2));
}

#[test]
fn a_fix_that_could_not_be_taken_out_is_named() {
    let source = |number| format!("pub fn one() -> i32 {{\n    return {number};\n}}\n");
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        ("src/lib.rs", &source(1)),
    ]);
    let tool = fake(
        &project,
        "cargo",
        "if [ \"$1\" = clippy ] && ! grep -q return src/lib.rs && [ ! -e \"$0.ran\" ]; then\n: > \"$0.ran\"\necho '// mine' >> src/lib.rs\nsleep 1\nexit 1\nfi\nexec cargo \"$@\"",
    );
    let mut watch = project.watch_with(&["--fix", "--only", "lint"], &[("RASP_CARGO", &tool)]);
    drop(watch.whole_project());
    project.write("src/lib.rs", &source(2));
    watch.until_said("its fix could not be taken out");
    assert!(project.read("src/lib.rs").ends_with("// mine\n"));
}

const IN_BETWEEN: &str = r#"{"comments":[{"file":"a.sh","line":1,"endLine":1,"column":1,"endColumn":2,"level":"warning","code":2034,"message":"in between","fix":null}]}"#;

#[test]
fn a_file_that_a_run_saw_in_between_two_equal_saves_is_checked_again() {
    let project = Project::new(&[("a.sh", "echo 1\n")]);
    let tool = fake(
        &project,
        "shellcheck",
        &format!(
            "if grep -q 2 a.sh && [ ! -e \"$0.ran\" ]; then\nsleep 1\n: > \"$0.ran\"\necho '{IN_BETWEEN}'\nexit 1\nfi\necho '{{\"comments\":[]}}'"
        ),
    );
    let mut watch = project.watch_with(
        &["--only", "lint"],
        &[
            ("RASP_SHELLCHECK", &tool),
            ("RASP_NO_CACHE", Path::new("1")),
        ],
    );
    drop(watch.whole_project());
    project.write("a.sh", "echo 2\n");
    drop(watch.until(|summary| summary.names("in between")));
    project.write("a.sh", "echo 2\n");
    let again = watch.until(|summary| summary.has(" 0 remaining"));
    assert!(again.has(" 1 fixed"), "{again:?}");
    let nothing = watch.quiet(Duration::from_secs(1));
    assert!(nothing.is_empty(), "{nothing:?}");
}

#[test]
fn a_file_saved_again_with_the_same_text_during_a_run_is_checked_again() {
    let project = Project::new(&[("a.sh", "echo 1\n")]);
    let tool = fake(
        &project,
        "shellcheck",
        &format!(
            "if grep -q 2 a.sh && [ ! -e \"$0.ran\" ]; then\nsleep 1\n: > \"$0.ran\"\nsleep 5\necho '{IN_BETWEEN}'\nexit 1\nfi\necho '{{\"comments\":[]}}'"
        ),
    );
    let ran = project.outside().join("shellcheck.ran");
    let mut watch = project.watch_with(&["--only", "lint"], &[("RASP_SHELLCHECK", &tool)]);
    drop(watch.whole_project());
    project.write("a.sh", "echo 2\n");
    let end = Instant::now() + Duration::from_secs(30);
    while !ran.exists() {
        assert!(Instant::now() < end, "the linter never ran");
        std::thread::sleep(Duration::from_millis(10));
    }
    let copy = project.outside().join("copy.sh");
    std::fs::write(&copy, "echo 2\n").unwrap();
    std::fs::rename(&copy, project.path("a.sh")).unwrap();
    let after = watch.until(|summary| !summary.has("still linting"));
    assert!(after.has(" 0 remaining"), "{after:?}");
    let nothing = watch.quiet(Duration::from_secs(1));
    assert!(nothing.is_empty(), "{nothing:?}");
}

#[test]
fn a_change_during_a_run_is_not_missed() {
    let project = Project::new(&[("a.sh", "echo 1\n"), ("b.js", "let b;\n")]);
    let started = project.outside().join("started");
    let tool = fake(
        &project,
        "shellcheck",
        &format!("echo run >> \"{}\"\nsleep 1\necho '[]'", started.display()),
    );
    let mut watch = project.watch_with(&["--only", "check,lint"], &[("RASP_SHELLCHECK", &tool)]);
    drop(watch.whole_project());
    std::fs::remove_file(&started).unwrap();
    project.write("a.sh", "echo 2\n");
    drop(wait_for(&started));
    project.write("b.js", "debugger;\n");
    project.write("c.js", "debugger;\n");
    let both = watch.until(|summary| {
        summary.names("b.js:1:1 warn debug") && summary.names("c.js:1:1 warn debug")
    });
    assert!(both.has("remaining"), "{both:?}");
}

#[test]
fn a_slow_linter_does_not_hold_up_the_summary() {
    let project = Project::new(&[("a.sh", "echo 1\n")]);
    let tool = fake(&project, "shellcheck", "sleep 4\necho '[]'");
    let mut watch = project.watch_with(&["--only", "check,lint"], &[("RASP_SHELLCHECK", &tool)]);
    drop(watch.next());
    drop(watch.next());
    let saved = Instant::now();
    project.write("a.sh", "echo 2 \n");
    let quick = watch.next();
    let waited = saved.elapsed();
    assert!(quick.has("still linting"), "{quick:?}");
    assert!(quick.names("a.sh"), "{quick:?}");
    assert!(waited < Duration::from_secs(4), "{waited:?}");
    let slow = watch.next();
    assert!(!slow.has("still linting"), "{slow:?}");
    assert!(saved.elapsed() > Duration::from_secs(4), "{slow:?}");
}

#[test]
fn the_screen_is_cleared_on_a_terminal_only() {
    let project = Project::new(&[("a.js", "debugger;\n")]);
    let mut piped = project.watch(&["--only", "check"]);
    drop(piped.next());
    project.write("a.js", "debugger;\ndebugger;\n");
    drop(piped.next());
    assert!(!piped.seen.concat().contains('\u{1b}'));

    let pty = native_pty_system()
        .openpty(PtySize {
            rows: 40,
            cols: 200,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_rasp"));
    command.args(["watch", "--only", "check"]);
    command.cwd(&project.root);
    command.env("RASP_NO_CACHE", "1");
    let mut child = pty.slave.spawn_command(command).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut text = Vec::new();
    let mut buffer = [0; 4096];
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end && !String::from_utf8_lossy(&text).contains("remaining") {
        let count = reader.read(&mut buffer).unwrap();
        text.extend_from_slice(&buffer[..count]);
    }
    child.kill().unwrap();
    drop(child.wait());
    assert!(String::from_utf8_lossy(&text).contains("\u{1b}[2J"));
}

#[test]
fn links_are_followed_like_rasp_check_follows_them() {
    let project = Project::new(&[("real/a.js", "debugger;\n")]);
    std::fs::write(project.outside().join("far.js"), "debugger;\n").unwrap();
    symlink(project.outside().join("far.js"), project.path("far.js")).unwrap();
    symlink(project.path("real"), project.path("alias")).unwrap();
    symlink(project.path("nowhere"), project.path("dangling.js")).unwrap();
    symlink(&project.root, project.path("real/loop")).unwrap();
    let mut watch = project.watch(&["--only", "check"]);
    let first = watch.next();
    let output = project
        .rasp(&["check", "--format", "compact"])
        .output()
        .unwrap();
    let count = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains("debug-leftovers"))
        .count();
    assert!(
        first.has(&format!(" {count} remaining")),
        "{first:?} {output:?}"
    );
}

#[test]
fn a_read_only_file_is_kept_and_reported() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = project.watch(&["--fmt", "--only", "check"]);
    drop(watch.next());
    let text = "export   const a=1\n";
    let new = project.outside().join("new.js");
    std::fs::write(&new, text).unwrap();
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o444)).unwrap();
    let may_write = std::fs::File::options().write(true).open(&new).is_ok();
    std::fs::rename(&new, project.path("a.js")).unwrap();
    if may_write {
        drop(watch.next());
        assert_eq!(project.read("a.js"), "export const a = 1;\n");
    } else {
        let is_denied = |error: &String| error.starts_with("a.js: Permission denied");
        drop(watch.until(|summary| summary.errors.iter().any(is_denied)));
        assert_eq!(project.read("a.js"), text);
    }
    let nothing = watch.quiet(Duration::from_secs(1));
    assert!(nothing.is_empty(), "{nothing:?}");
}

const WRITES: &[&str] = &["--fix", "--fmt", "--only", "check"];
const UNTIDY: &str = "const  a = 1;\n";

#[test]
fn new_rights_or_a_new_time_are_not_a_save() {
    let project = Project::new(&[("a.js", UNTIDY), ("b.js", UNTIDY)]);
    let mut watch = project.watch(WRITES);
    drop(watch.next());
    let mode = std::fs::Permissions::from_mode(0o664);
    std::fs::set_permissions(project.path("a.js"), mode).unwrap();
    let later = std::time::SystemTime::now() - Duration::from_secs(9);
    let touched = std::fs::File::options()
        .append(true)
        .open(project.path("b.js"))
        .unwrap();
    touched.set_modified(later).unwrap();
    drop(touched);
    assert_eq!(watch.quiet(Duration::from_millis(700)).len(), 0);
    project.write("c.js", "debugger;\n");
    let next = watch.next();
    assert!(next.names("c.js:1:1"), "{next:?}");
    assert!(next.has("1 new, 0 fixed, 1 remaining"), "{next:?}");
    assert_eq!(project.read("a.js"), UNTIDY);
    assert_eq!(project.read("b.js"), UNTIDY);
}

#[test]
fn a_file_that_is_no_longer_ignored_is_checked_and_not_rewritten() {
    let project = Project::new(&[
        ("a.js", "export const a = 1;\n"),
        (".gitignore", "gen/\n"),
        ("gen/b.js", "debugger;\nlet  b;\n"),
    ]);
    let mut watch = project.watch(WRITES);
    drop(watch.next());
    project.write("sub/.gitignore", "c.js\n");
    project.write("sub/c.js", UNTIDY);
    project.write("a.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    project.write("a.js", "export const a = 2;\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
    project.remove("sub/.gitignore");
    let folder = std::fs::File::open(project.path("sub")).unwrap();
    folder.set_modified(std::time::SystemTime::now()).unwrap();
    project.write(".gitignore", "\n");
    drop(watch.until(|summary| summary.names("gen/b.js")));
    assert_eq!(project.read("sub/c.js"), UNTIDY);
    assert_eq!(project.read("gen/b.js"), "debugger;\nlet  b;\n");
    project.write("gen/b.js", "let  b;\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
    crate::until_it_reads(&project, &mut watch, "gen/b.js", "let b;\n");
    drop(watch.quiet(Duration::from_secs(1)));
    assert_eq!(project.read("sub/c.js"), UNTIDY);
    assert_eq!(project.read("gen/b.js"), "let b;\n");
}

#[test]
fn a_script_is_linted_together_with_what_it_sources() {
    let project = Project::new(&[
        ("lib.sh", "export foo=1\n"),
        ("main.sh", ". ./lib.sh\necho \"$foo\"\n"),
    ]);
    let runs = project.outside().join("runs");
    let tool = fake(
        &project,
        "shellcheck",
        &format!(
            "case \"$*\" in *--version*) echo 'version: 0.11.0'; exit;; esac\necho \"$*\" >> \"{}\"\necho '{{\"comments\":[]}}'",
            runs.display()
        ),
    );
    let mut watch = project.watch_with(&["--only", "lint"], &[("RASP_SHELLCHECK", &tool)]);
    drop(watch.whole_project());
    std::fs::write(&runs, "").unwrap();
    project.write("main.sh", ". ./lib.sh\necho \"$foo\"\necho 2\n");
    drop(watch.next());
    let run = wait_for(&runs);
    assert!(run.contains("main.sh") && run.contains("lib.sh"), "{run}");
}

#[test]
fn a_project_that_is_deleted_and_made_again_is_watched_again() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = project.watch(&["--only", "check"]);
    drop(watch.next());
    std::fs::remove_dir_all(&project.root).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::create_dir_all(project.root.join(".git")).unwrap();
    project.write("b.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("b.js:1:1")));
    project.write("c.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("c.js:1:1") && summary.has(" 2 remaining")));
}

#[test]
fn findings_of_a_link_are_those_of_its_file() {
    let project = Project::new(&[("a.py", "import os\n")]);
    symlink("a.py", project.path("link.py")).unwrap();
    let mut watch = project.watch(&["--only", "lint"]);
    let whole = watch.whole_project();
    assert!(whole.names("a.py:1:8"), "{whole:?}");
    project.write("a.py", "x = 1\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
}

#[test]
#[cfg(not(target_os = "macos"))]
fn a_config_above_the_project_counts() {
    let project = Project::new(&[("a.py", "import os\n")]);
    let mut watch = project.watch(&["--only", "lint"]);
    assert!(watch.whole_project().names("ruff/F401"));
    std::fs::write(
        project.outside().join("ruff.toml"),
        "lint.ignore = [\"F401\"]\n",
    )
    .unwrap();
    drop(watch.until(|summary| summary.has(" 0 remaining")));
}

#[test]
fn a_folder_that_cannot_be_read_does_not_end_the_watch() {
    let project = Project::new(&[("a.js", "export const a = 1;\n"), ("closed/b.js", "")]);
    let closed = project.path("closed");
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o0)).unwrap();
    let mut watch = project.watch(&["--only", "check"]);
    drop(watch.next());
    project.write("a.js", "debugger;\n");
    drop(watch.until(|summary| summary.names("a.js:1:1")));
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(watch.interrupt().code(), Some(0), "{:?}", watch.seen);
    drop(watch.quiet(Duration::from_secs(60)));
    let repeated = |line: &String| line.starts_with("stderr warning: cannot read closed");
    assert!(!watch.seen.iter().any(repeated), "{:?}", watch.seen);
}

#[test]
fn a_save_while_files_are_fixed_and_formatted_is_never_lost() {
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let mut watch = project.watch(WRITES);
    drop(watch.next());
    let filler = "call( [1,2,3] );\n".repeat(200);
    for round in 0..60_u64 {
        for save in 0..2 {
            let text = format!("export const  round = \"{round} {save}\";\n{filler}");
            project.write("a.js", &text);
            std::thread::sleep(Duration::from_millis(15 + round * 3 % 90));
        }
        let wanted = format!("export const round = \"{round} 1\";\n");
        let end = Instant::now() + Duration::from_secs(20);
        while !project.read("a.js").starts_with(&wanted) {
            let now = project.read("a.js");
            let now = now.lines().next().unwrap_or_default();
            if Instant::now() > end {
                let check = project.rasp(&["fmt", "--check"]).output().unwrap();
                drop(watch.quiet(Duration::from_millis(200)));
                let last = watch.seen.len().saturating_sub(8);
                panic!(
                    "round {round} ended with {now}\n{check:?}\n{}",
                    watch.seen[last..].join("\n")
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
#[cfg(feature = "python")]
fn a_new_link_to_a_file_outside_the_project_is_linted() {
    let project = Project::new(&[("a.py", "x = 1\n")]);
    let outside = project.outside().join("o.py");
    std::fs::write(&outside, "import os\n").unwrap();
    let mut watch = project.watch(&["--only", "lint"]);
    drop(watch.whole_project());
    symlink(&outside, project.path("link.py")).unwrap();
    drop(watch.until(|summary| summary.names("link.py:1:8")));
    project.remove("link.py");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
}

#[test]
#[cfg(feature = "python")]
fn a_config_that_is_a_link_follows_its_target() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("shared/base.toml", "lint.ignore = [\"F401\"]\n"),
    ]);
    symlink("shared/base.toml", project.path("ruff.toml")).unwrap();
    let mut watch = project.watch(&["--only", "lint"]);
    assert!(watch.whole_project().has(" 0 remaining"));
    project.write("shared/base.toml", "lint.ignore = []\n");
    drop(watch.until(|summary| summary.names("ruff/F401")));
    project.write("shared/base.toml", "lint.ignore = [\"F401\"]\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
    project.write("shared/ignored", "a.py\n");
    symlink("shared/ignored", project.path(".raspignore")).unwrap();
    drop(watch.until(|summary| summary.has("removed 1 file")));
    project.write("shared/ignored", "b.py\n");
    project.write("shared/base.toml", "lint.ignore = []\n");
    drop(watch.until(|summary| summary.names("ruff/F401")));
    project.write("v1/ruff.toml", "lint.ignore = [\"F401\"]\n");
    project.write("v2/ruff.toml", "");
    symlink("v1", project.path("now")).unwrap();
    std::fs::create_dir_all(project.path("sub")).unwrap();
    symlink("../now/ruff.toml", project.path("sub/ruff.toml")).unwrap();
    project.write("sub/c.py", "import os\n");
    project.write("z.py", "import os\n");
    drop(watch.until(|summary| summary.names("z.py:1:8")));
    drop(watch.quiet(Duration::from_secs(2)));
    assert!(!watch.seen.concat().contains("sub/c.py"));
    project.remove("now");
    symlink("v2", project.path("now")).unwrap();
    drop(watch.until(|summary| summary.names("sub/c.py")));
    project.write("v2/more.toml", "");
    project.remove("v2/ruff.toml");
    symlink("../now/more.toml", project.path("v2/ruff.toml")).unwrap();
    drop(watch.quiet(Duration::from_secs(1)));
    project.write("v2/more.toml", "lint.ignore = [\"F401\"]\n");
    drop(watch.until(|summary| summary.fixed.iter().any(|line| line.contains("sub/c.py"))));
}

#[test]
fn a_crate_without_a_lockfile_is_quiet_when_nothing_changes() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"p\"\nversion = \"0.1.0\"\n",
        ),
        ("src/main.rs", "fn main() {}\n"),
        (".gitignore", "target\n"),
    ]);
    let mut watch = project.watch(&[]);
    drop(watch.whole_project());
    let summaries = watch.quiet(Duration::from_secs(3));
    assert!(summaries.is_empty(), "{:#?}", watch.seen);
}

#[test]
fn what_a_link_leads_to_can_move_and_come_back() {
    let project = Project::new(&[
        ("a.py", "import os\n"),
        ("v1/base.toml", "lint.ignore = [\"F401\"]\n"),
        ("v2/base.toml", ""),
    ]);
    symlink("v1/base.toml", project.path("ruff.toml")).unwrap();
    symlink("late.py", project.path("early.py")).unwrap();
    let mut watch = project.watch(&["--only", "lint"]);
    assert!(watch.whole_project().names("early.py"));
    project.write("late.py", "x = 1\n");
    drop(watch.until(|summary| summary.has(" 0 remaining")));
    std::fs::rename(project.path("v1"), project.path("v0")).unwrap();
    std::fs::rename(project.path("v2"), project.path("v1")).unwrap();
    drop(watch.until(|summary| summary.names("ruff/F401")));
}

#[test]
fn a_cancelled_go_tool_leaves_nothing_in_the_temp_folder() {
    let project = Project::new(&[("go.mod", "module a\n"), ("a.go", "package a\n")]);
    let scratch = tempfile::tempdir().unwrap();
    let go = fake(
        &project,
        "go",
        "mkdir \"$GOTMPDIR/build\" && echo \"$TMPDIR\" > \"$0.part\" && mv \"$0.part\" \"$0.ran\"\nsleep 60",
    );
    let mut watch = project.watch_with(
        &["--only", "lint"],
        &[
            ("RASP_GO", &go),
            ("TMPDIR", scratch.path()),
            ("GOTMPDIR", Path::new("")),
        ],
    );
    let ran = go.with_extension("ran");
    let end = Instant::now() + Duration::from_secs(60);
    while !ran.exists() {
        assert!(Instant::now() < end, "go never ran");
        std::thread::sleep(Duration::from_millis(20));
    }
    watch.signal("INT");
    assert!(watch.wait().success());
    assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 0);
    let given = std::fs::read_to_string(ran).unwrap();
    assert_eq!(Path::new(given.trim()), scratch.path());
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
const NO_FILE_IS_FREE: &str = r#"
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <string.h>
static int seen;
int open64(const char *name, int flags, ...) {
    int (*real)(const char *, int, ...) = dlsym(RTLD_NEXT, "open64");
    const char *last = strrchr(name, '/');
    va_list rest;
    va_start(rest, flags);
    mode_t mode = va_arg(rest, mode_t);
    va_end(rest);
    if (last && !strcmp(last, "/refused.js") && __sync_add_and_fetch(&seen, 1) < 3) {
        errno = EMFILE;
        return -1;
    }
    return real(name, flags, mode);
}
"#;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn a_file_that_is_saved_while_no_file_can_be_opened_is_fixed() {
    let tools = tempfile::tempdir().unwrap();
    let source = tools.path().join("refuse.c");
    let library = tools.path().join("refuse.so");
    std::fs::write(&source, NO_FILE_IS_FREE).unwrap();
    let built = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .args([&library, &source])
        .arg("-ldl")
        .status()
        .unwrap();
    assert!(built.success());
    let project = Project::new(&[("a.js", "export const a = 1;\n")]);
    let args = ["--fix", "--fmt", "--only", "check"];
    let mut watch = project.watch_with(&args, &[("LD_PRELOAD", &library)]);
    drop(watch.next());
    project.write("refused.js", "export  const b = 1;\n");
    crate::until_it_reads(&project, &mut watch, "refused.js", "export const b = 1;\n");
}

#[test]
fn a_page_is_linted_again_when_a_symlink_in_its_link_comes_or_leads_elsewhere() {
    let project = Project::new(&[
        ("a.md", "[x](leads.md#fresh)\n"),
        ("b.md", "[x](folder/c.md#fresh)\n"),
        ("c.md", "[x](late.md)\n"),
        ("lychee.toml", "include_fragments = true\n"),
        ("one/c.md", "# Fresh\n"),
        ("two/c.md", "# Old\n"),
    ]);
    symlink("one/c.md", project.path("leads.md")).unwrap();
    symlink("one", project.path("folder")).unwrap();
    let mut watch = project.watch(&["--only", "lint"]);
    let first = watch.whole_project();
    assert!(first.has("1 remaining"), "{first:?}");
    let lead = |name: &str, to: &str| {
        let new = project.outside().join("a link");
        symlink(to, &new).unwrap();
        std::fs::rename(new, project.path(name)).unwrap();
    };
    lead("leads.md", "two/c.md");
    drop(watch.until(|summary| summary.names("a.md:1:1")));
    lead("folder", "two");
    drop(watch.until(|summary| summary.names("b.md:1:1")));
    symlink("one/c.md", project.path("late.md")).unwrap();
    drop(watch.until(|summary| summary.has("1 fixed, 2 remaining")));
}
