#![cfg(target_os = "linux")]

use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const APART: &str = "RASP_TEST_APART";
const FEW: &str = "echo 640 > /proc/sys/kernel/pid_max";
const NAMESPACE: [&str; 6] = [
    "--user",
    "--map-root-user",
    "--pid",
    "--fork",
    "--mount-proc",
    "--kill-child",
];
const FIRST_LINUX_WITH_ITS_OWN_LIMIT: (u32, u32) = (6, 14);
const RUNS: usize = 5;
const MOST_RUNS: usize = 60;
const STRANGERS: usize = 100;

fn inside(script: &str) -> Command {
    let mut command = Command::new("unshare");
    _ = command.args(NAMESPACE).args(["sh", "-c", script]);
    command
}

fn a_namespace_has_its_own_limit() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let mut parts = release.split(['.', '-']).map(str::parse::<u32>);
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => (major, minor) >= FIRST_LINUX_WITH_ITS_OWN_LIMIT,
        _ => false,
    }
}

fn among_few_numbers(test: impl FnOnce()) {
    if std::env::var_os(APART).is_some() {
        test();
        return;
    }
    if !a_namespace_has_its_own_limit() {
        return;
    }
    let every_process = std::fs::read_to_string("/proc/sys/kernel/pid_max").unwrap();
    let is_possible = inside(FEW)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let now = std::fs::read_to_string("/proc/sys/kernel/pid_max").unwrap();
    assert_eq!(now, every_process, "the limit of the whole machine changed");
    if !is_possible {
        return;
    }
    let ran = inside(&format!("{FEW} && \"$0\" \"$@\""))
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .arg("--nocapture")
        .env(APART, "1")
        .output()
        .unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert!(ran.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
}

fn stranger(own_session: bool) -> Child {
    let mut command = Command::new(if own_session { "setsid" } else { "sleep" });
    if own_session {
        _ = command.arg("sleep");
    } else {
        _ = command.process_group(0);
    }
    command.arg("0.5").spawn().unwrap()
}

fn come_and_go(done: &AtomicBool, came_round: &AtomicBool) -> (usize, Vec<Option<i32>>) {
    let mut numbers = std::collections::BTreeSet::new();
    let mut signals = Vec::new();
    let mut running = std::collections::VecDeque::new();
    let mut started = 0;
    while !done.load(Ordering::Acquire) || !running.is_empty() {
        if !done.load(Ordering::Acquire) && running.len() < STRANGERS {
            let child = stranger(started % 2 == 0);
            started += 1;
            if !numbers.insert(child.id()) {
                came_round.store(true, Ordering::Release);
            }
            running.push_back(child);
            for _ in 0..2 {
                _ = Command::new("true").status().unwrap();
            }
            continue;
        }
        let mut oldest: Child = running.pop_front().unwrap();
        let status = oldest.wait().unwrap();
        if !status.success() {
            signals.push(status.signal());
        }
    }
    (started, signals)
}

fn write(root: &Path, name: &str, text: &str) {
    std::fs::write(root.join(name), text).unwrap();
}

#[test]
fn no_stranger_is_signalled_when_numbers_come_round_quickly() {
    among_few_numbers(|| {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let task = |name: &str, run: &str| {
            format!("[tasks.{name}]\nrun = {run:?}\nsource = \"ci.yml#{name}\"\n")
        };
        let escapes = "setsid sleep 0.7 & true";
        let rest = "sleep 30 > /dev/null 2>&1 & true";
        let config = [
            task("one", escapes),
            task("two", escapes),
            task("three", escapes),
            task("rest", rest),
        ];
        let pipeline = "[pipelines.ci]\ntasks = [\"one\", \"two\", \"three\", \"rest\"]\n";
        write(root, "rasp.toml", &(config.concat() + pipeline));
        let done = AtomicBool::new(false);
        let came_round = AtomicBool::new(false);
        let (started, signals) = std::thread::scope(|scope| {
            let strangers = scope.spawn(|| come_and_go(&done, &came_round));
            for run in 0..MOST_RUNS {
                if run >= RUNS && came_round.load(Ordering::Acquire) {
                    break;
                }
                let ran = Command::new(env!("CARGO_BIN_EXE_rasp"))
                    .args(["ci", "--verbose"])
                    .current_dir(root)
                    .env("RAYON_NUM_THREADS", "2")
                    .output();
                let ran = ran.unwrap();
                let said = String::from_utf8_lossy(&ran.stdout);
                if !ran.status.success() || said.matches("stopped what").count() != 1 {
                    done.store(true, Ordering::Release);
                    panic!("{said}{}", String::from_utf8_lossy(&ran.stderr));
                }
            }
            std::thread::sleep(Duration::from_millis(100));
            done.store(true, Ordering::Release);
            strangers.join().unwrap()
        });
        assert!(
            came_round.load(Ordering::Acquire),
            "the numbers did not come round: {started}"
        );
        assert_eq!(signals, [], "of {started}");
    });
}
