#![cfg(unix)]

#[path = "support/fake_formatter.rs"]
mod fake_formatter;
#[path = "support/project.rs"]
mod project;
#[path = "support/signals.rs"]
mod signals;

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::{Pid, getpgid};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use project::Project;

const PATIENCE: Duration = Duration::from_secs(30);
const CTRL_C: &str = "\u{3}";
const CTRL_Z: &str = "\u{1a}";

fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    let asked = Instant::now();
    while !is_so() {
        assert!(asked.elapsed() < PATIENCE, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Terminal {
    shell: Box<dyn Child + Send + Sync>,
    keys: Option<Box<dyn std::io::Write + Send>>,
    master: Option<Box<dyn MasterPty + Send>>,
    shown: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    closes: Arc<AtomicBool>,
}

impl Terminal {
    fn open(project: &Project) -> Self {
        Self::with(project, |_| ())
    }

    fn with(project: &Project, set: impl FnOnce(&mut CommandBuilder)) -> Self {
        signals::are_heard();
        let pty = native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: 200,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let mut shell = CommandBuilder::new("bash");
        shell.args(["--norc", "--noprofile", "-i"]);
        shell.cwd(project.root());
        let command = project.command(&[]);
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => shell.env(name, value),
                None => shell.env_remove(name),
            }
        }
        shell.env("RASP", env!("CARGO_BIN_EXE_rasp"));
        shell.env("PS1", "ready> ");
        shell.env("HISTFILE", "");
        set(&mut shell);
        let shell = pty.slave.spawn_command(shell).unwrap();
        drop(pty.slave);
        let mut reader = pty.master.try_clone_reader().unwrap();
        let shown = Arc::new(Mutex::new(Vec::new()));
        let closes = Arc::new(AtomicBool::new(false));
        let (heard, is_closing) = (Arc::clone(&shown), Arc::clone(&closes));
        let reader = std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                heard.lock().unwrap().extend_from_slice(&buffer[..read]);
                if is_closing.load(Ordering::SeqCst) {
                    return;
                }
            }
        });
        let terminal = Self {
            shell,
            keys: Some(pty.master.take_writer().unwrap()),
            master: Some(pty.master),
            shown,
            reader: Some(reader),
            closes,
        };
        until("the shell starts", || terminal.text().contains("ready> "));
        terminal
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.shown.lock().unwrap()).into_owned()
    }

    fn press(&mut self, keys: &str) {
        let pressed = self.keys.as_mut().unwrap();
        pressed.write_all(keys.as_bytes()).unwrap();
        pressed.flush().unwrap();
    }

    fn foreground(&self) -> Option<i32> {
        self.master.as_ref()?.process_group_leader()
    }

    fn close(&mut self) {
        let Some(reader) = self.reader.take() else {
            return;
        };
        self.closes.store(true, Ordering::SeqCst);
        until("the reader lets go of the terminal", || {
            self.press("x");
            reader.is_finished()
        });
        reader.join().unwrap();
        drop(self.keys.take());
        drop(self.master.take());
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.close();
        drop(self.shell.kill());
        drop(self.shell.wait());
    }
}

fn beats(path: &Path) -> usize {
    std::fs::read_to_string(path).map_or(0, |text| text.lines().count())
}

fn is_there(id: i32) -> bool {
    kill(Pid::from_raw(id), None).is_ok()
}

fn stands_still(id: i32) -> bool {
    let state = Command::new("ps")
        .args(["-o", "stat=", "-p", &id.to_string()])
        .output()
        .unwrap();
    project::text(&state.stdout).trim().starts_with('T')
}

struct Hearts<'a> {
    project: &'a Project,
    names: &'a [&'a str],
}

impl Hearts<'_> {
    fn counts(&self) -> Vec<usize> {
        let count = |name: &&str| beats(&self.project.beside(name));
        self.names.iter().map(count).collect()
    }

    fn beat(&self, when: &str) {
        let before = self.counts();
        until(when, || {
            let now = self.counts();
            now.iter()
                .zip(&before)
                .all(|(now, before)| *now > before + 2)
        });
    }

    fn stand_still(&self, when: &str) {
        let asked = Instant::now();
        loop {
            let before = self.counts();
            std::thread::sleep(Duration::from_millis(700));
            let now = self.counts();
            if now == before {
                return;
            }
            let all: Vec<_> = self.names.iter().zip(before.iter().zip(&now)).collect();
            assert!(asked.elapsed() < Duration::from_secs(5), "{when}: {all:?}");
        }
    }

    fn ids(&self) -> Vec<i32> {
        let id = |name: &&str| {
            let text = std::fs::read_to_string(self.project.beside(name)).unwrap();
            text.lines().next().unwrap().parse().unwrap()
        };
        self.names.iter().map(id).collect()
    }

    fn are_gone(&self, when: &str) {
        let ids = self.ids();
        let left = || -> Vec<&str> {
            let all = self.names.iter().zip(&ids);
            let left = all.filter(|(_, id)| is_there(**id));
            left.map(|(name, _)| *name).collect()
        };
        let asked = Instant::now();
        while !left().is_empty() {
            assert!(asked.elapsed() < PATIENCE, "{when}: {:?} go on", left());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

const BEAT: &str = r#"#!/bin/sh
trap '' HUP
echo $$ >> "$1"
while :; do echo beat >> "$1"; sleep 0.1; done
"#;

const TASKS: &str = r#"
[tasks.plain]
run = "sh ../beat ../plain"
[tasks.behind]
run = "sh ../beat ../behind & sh ../beat ../before"
[tasks.hosted]
run = "sh ../beat ../below & sh ../beat ../hosted"
source = "ci.yml"
[tasks.nested]
run = '"$RASP" run inner'
[tasks.inner]
run = "sh ../beat ../inner"
source = "ci.yml"
[pipelines.all]
tasks = ["plain", "behind", "hosted", "nested"]
parallel = 8
"#;

const ALL: [&str; 6] = ["plain", "behind", "before", "hosted", "below", "inner"];

fn beating() -> Project {
    let project = Project::new(TASKS);
    std::fs::write(project.beside("beat"), BEAT).unwrap();
    project
}

fn started(project: &Project) -> (Terminal, Hearts<'_>) {
    let hearts = Hearts {
        project,
        names: &ALL,
    };
    let mut terminal = Terminal::open(project);
    terminal.press("\"$RASP\" run all\n");
    until("every task starts", || {
        ALL.iter().all(|name| beats(&project.beside(name)) > 0)
    });
    hearts.beat("the tasks run");
    (terminal, hearts)
}

#[test]
fn ctrl_z_stops_every_task_and_fg_lets_all_go_on() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    for turn in 0..2 {
        terminal.press(CTRL_Z);
        hearts.stand_still("after Ctrl-Z");
        until("the shell is back", || {
            terminal.text().matches("ready> ").count() > turn + 1
        });
        terminal.press("fg\n");
        hearts.beat("after fg");
    }
    terminal.press(CTRL_C);
    hearts.are_gone("after Ctrl-C");
}

#[test]
fn ctrl_c_ends_every_task_and_what_it_started() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    terminal.press(CTRL_C);
    hearts.are_gone("after Ctrl-C");
}

#[test]
fn a_closed_terminal_ends_every_task_and_what_it_started() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    terminal.close();
    hearts.are_gone("after the terminal closed");
}

#[test]
fn a_closed_terminal_ends_the_tasks_that_ctrl_z_stopped() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    terminal.press(CTRL_Z);
    hearts.stand_still("after Ctrl-Z");
    terminal.close();
    hearts.are_gone("after the terminal closed");
}

#[test]
fn a_signal_to_the_whole_group_stops_every_task_and_lets_all_go_on() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    until("the tasks run for a while", || {
        hearts.counts().iter().all(|count| *count > 15)
    });
    let plain = Pid::from_raw(hearts.ids()[0]);
    let group = getpgid(Some(plain)).unwrap();
    for signal in [Signal::SIGSTOP, Signal::SIGTSTP, Signal::SIGSTOP] {
        killpg(group, signal).unwrap();
        hearts.stand_still(signal.as_str());
        killpg(group, Signal::SIGCONT).unwrap();
        hearts.beat("after SIGCONT");
    }
    terminal.press("fg\n");
    hearts.beat("after fg");
    terminal.press(CTRL_C);
    hearts.are_gone("after Ctrl-C");
}

#[test]
fn a_killed_rasp_leaves_no_task_that_stands_still() {
    let project = beating();
    let (mut terminal, hearts) = started(&project);
    until("the tasks run for a while", || {
        hearts.counts().iter().all(|count| *count > 15)
    });
    let rasp = getpgid(Some(Pid::from_raw(hearts.ids()[0]))).unwrap();
    terminal.press(CTRL_Z);
    hearts.stand_still("after Ctrl-Z");
    kill(rasp, Signal::SIGKILL).unwrap();
    until("no task stands still", || {
        hearts.ids().iter().all(|id| !stands_still(*id))
    });
    for id in hearts.ids() {
        _ = kill(Pid::from_raw(id), Signal::SIGKILL);
    }
}

#[test]
fn a_program_that_the_same_script_started_is_left_alone() {
    let project = beating();
    project.write(
        "both.sh",
        "trap '' INT\n\"$RASP\" run plain &\nsleep 1.5\n(sh ../beat ../foreign &)\nwait\n",
    );
    let mut script = Command::new("sh");
    _ = script
        .arg("both.sh")
        .current_dir(project.root())
        .env("RASP", env!("CARGO_BIN_EXE_rasp"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut script = script.spawn().unwrap();
    let hearts = |names| Hearts {
        project: &project,
        names,
    };
    until("both run", || {
        let both = ["plain", "foreign"];
        both.iter().all(|name| beats(&project.beside(name)) > 0)
    });
    let task = Pid::from_raw(hearts(&["plain"]).ids()[0]);
    let parents = Command::new("ps")
        .args(["-o", "ppid=", "-p", &task.to_string()])
        .output()
        .unwrap();
    let rasp = project::text(&parents.stdout).trim().parse().unwrap();
    kill(Pid::from_raw(rasp), Signal::SIGTERM).unwrap();
    hearts(&["plain"]).are_gone("after SIGTERM");
    _ = script.wait().unwrap();
    hearts(&["foreign"]).beat("the foreign program goes on");
    let foreign = Pid::from_raw(hearts(&["foreign"]).ids()[0]);
    kill(foreign, Signal::SIGKILL).unwrap();
}

#[test]
fn a_request_to_end_reaches_every_task_and_what_it_started() {
    for signal in [Signal::SIGTERM, Signal::SIGHUP, Signal::SIGINT] {
        let project = beating();
        let hearts = Hearts {
            project: &project,
            names: &ALL,
        };
        let mut rasp = project.command(&["run", "all"]);
        _ = rasp
            .env("RASP", env!("CARGO_BIN_EXE_rasp"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null());
        let mut rasp = rasp.spawn().unwrap();
        until("every task starts", || {
            ALL.iter().all(|name| beats(&project.beside(name)) > 0)
        });
        let id = Pid::from_raw(i32::try_from(rasp.id()).unwrap());
        kill(id, signal).unwrap();
        assert!(!rasp.wait().unwrap().success());
        hearts.are_gone(signal.as_str());
    }
}

#[test]
fn ctrl_z_stops_a_tool_in_a_group_of_its_own_and_ctrl_c_ends_it() {
    let project = Project::new("");
    std::fs::write(project.beside("beat"), BEAT).unwrap();
    project.write("a.rb", "a = 1\n");
    let (beat, tool) = (project.beside("beat"), project.beside("tool"));
    let body = format!("exec sh '{}' '{}'", beat.display(), tool.display());
    let formatter = fake_formatter::that_prints(&project.beside("bin"), &body);
    let mut terminal = Terminal::with(&project, |shell| {
        shell.env(fake_formatter::VARIABLE, &formatter);
    });
    terminal.press("\"$RASP\" fmt --no-cache\n");
    until("the formatter starts", || beats(&tool) > 0);
    let hearts = Hearts {
        project: &project,
        names: &["tool"],
    };
    let group = getpgid(Some(Pid::from_raw(hearts.ids()[0]))).unwrap();
    assert_ne!(Some(group.as_raw()), terminal.foreground());
    terminal.press(CTRL_Z);
    hearts.stand_still("after Ctrl-Z");
    terminal.press("fg\n");
    hearts.beat("after fg");
    terminal.press(CTRL_C);
    hearts.are_gone("after Ctrl-C");
}

#[test]
fn the_daemon_that_a_task_started_goes_on_through_a_stop_and_an_end() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let project = Project::new(
        "[tasks.tea]\nrun = '\"$RASP\" check && sh ../beat ../plain'\nsource = \"ci.yml\"\n",
    );
    std::fs::write(project.beside("beat"), BEAT).unwrap();
    project.write("a.ts", "export const a = 1;\n");
    let own = [
        ("HOME", home.path().to_str().unwrap()),
        ("XDG_CACHE_HOME", home.path().to_str().unwrap()),
        ("TMPDIR", home.path().to_str().unwrap()),
        ("RASP_DAEMON_AFTER_MS", "0"),
        ("RASP_DAEMON_WAIT_MS", "20000"),
    ];
    let daemon = |args: &[&str]| {
        let mut command = project.command(&["daemon"]);
        _ = command.args(args).envs(own).env_remove("RASP_NO_DAEMON");
        project::text(&command.output().unwrap().stdout)
    };
    let mut terminal = Terminal::with(&project, |shell| {
        for (name, value) in own {
            shell.env(name, value);
        }
        shell.env_remove("RASP_NO_DAEMON");
    });
    terminal.press("\"$RASP\" run tea\n");
    let hearts = Hearts {
        project: &project,
        names: &["plain"],
    };
    until("the task starts", || hearts.counts()[0] > 0);
    let number = || {
        let status: serde_json::Value =
            serde_json::from_str(&daemon(&["status", "--json"])).unwrap();
        i32::try_from(status["daemon"]["pid"].as_i64()?).ok()
    };
    until("the daemon starts", || number().is_some());
    let id = number().unwrap();
    terminal.press(CTRL_Z);
    hearts.stand_still("after Ctrl-Z");
    assert!(is_there(id) && !stands_still(id), "the daemon stands still");
    terminal.press("fg\n");
    hearts.beat("after fg");
    terminal.press(CTRL_C);
    hearts.are_gone("after Ctrl-C");
    assert!(is_there(id), "the daemon ended with the task");
    drop(daemon(&["stop"]));
}
