#[cfg(unix)]
#[path = "../../tests/support/signals.rs"]
mod signals;

use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
use super::group_usage;
use super::{Busy, Limits, RUNNING, Watch, admit, release, start, supervise};
#[cfg(unix)]
use super::{GRACE_FOR_TASKS, end, kill_families};
use crate::process_tree::{ProcessTree, runs};
#[cfg(unix)]
use crate::process_tree::{ask_to_end, kill_group};

#[test]
fn a_tool_that_ends_while_rasp_looks_at_its_limits_is_not_called_too_slow() {
    use std::process::Stdio;
    use std::sync::{Mutex, PoisonError};
    let mut sort = Command::new("sort");
    _ = sort.stdin(Stdio::piped()).stdout(Stdio::null());
    let slot = admit("sort", false, 0);
    let mut child = start(&mut sort, None, slot).unwrap();
    let (number, input) = (child.id(), child.take_stdin().unwrap());
    let started = Instant::now();
    let heard = Mutex::new(started + Duration::from_hours(1));
    let limits = Limits {
        time: Some(Duration::from_millis(1)),
        memory: None,
        since_output: true,
        leaves_nothing: false,
    };
    let is_measured = || {
        let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        running.get(&slot).is_some_and(|running| running.rss > 0)
    };
    let ended = std::thread::scope(|scope| {
        let (heard, child) = (&heard, &mut child);
        let watching = scope.spawn(move || {
            let watch = Watch {
                answered: None,
                heard: Some(heard),
                output: None,
            };
            supervise(child, limits, slot, "sort", watch, &mut Busy::default())
        });
        while !is_measured() {
            assert!(!watching.is_finished(), "it ended before it was measured");
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut since = heard.lock().unwrap();
        *since = started;
        std::thread::sleep(Duration::from_millis(500));
        drop(input);
        while runs(number) {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(since);
        watching.join().unwrap()
    });
    release(slot);
    assert!(matches!(ended, Ok(Ok(status)) if status.success()));
}

#[cfg(windows)]
#[test]
fn a_job_answers_for_all_that_a_tool_started() {
    let mut tree = Command::new("cmd");
    let tree = tree.args(["/d", "/c", "ping -n 60 127.0.0.1 > nul"]);
    let mut tree = ProcessTree::spawn(tree).unwrap();
    let started = Instant::now();
    while tree.members().unwrap().len() < 2 {
        assert!(started.elapsed() < Duration::from_secs(30), "no child");
        std::thread::sleep(Duration::from_millis(10));
    }
    let usage = group_usage(&tree, started);
    assert!(usage.rss > 0);
    let [(leader, time)] = usage.times[..] else {
        panic!("{:?}", usage.times);
    };
    assert_eq!(leader, tree.id());
    assert!(time <= tree.processor_time().unwrap());
    tree.kill();
    assert!(tree.members().unwrap().is_empty(), "it still runs");
}

#[cfg(windows)]
#[test]
fn what_a_dying_tool_still_holds_is_removed_once_it_is_let_go() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let folder = tempfile::tempdir().unwrap();
    let left = folder.path().join("left");
    for path in [left.clone(), left.join("report")] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "").unwrap();
        let mut options = std::fs::File::options();
        let held = options.read(true).share_mode(0).open(&path).unwrap();
        std::thread::scope(|scope| {
            let removing = scope.spawn(|| super::remove(&left));
            std::thread::sleep(Duration::from_millis(50));
            assert!(path.exists(), "nothing held it");
            drop(held);
            removing.join().unwrap();
        });
        assert!(!left.exists(), "{}", path.display());
    }
}

#[cfg(windows)]
#[test]
fn what_a_killed_tool_had_started_holds_no_file_any_more() {
    let folder = tempfile::tempdir().unwrap();
    let held = folder.path().join("held");
    for _ in 0..30 {
        let mut shell = Command::new("cmd");
        _ = shell
            .args(["/d", "/c", "ping -n 60 127.0.0.1 > held"])
            .current_dir(folder.path());
        let mut tree = ProcessTree::spawn(&mut shell).unwrap();
        let asked = Instant::now();
        while tree.members().unwrap().len() < 2 || !held.exists() {
            assert!(asked.elapsed() < Duration::from_secs(30), "no child");
            std::thread::sleep(Duration::from_millis(1));
        }
        tree.kill();
        assert!(tree.members().unwrap().is_empty(), "it still runs");
        std::fs::remove_file(&held).unwrap();
    }
}

#[cfg(unix)]
fn wait_for_the_end(tree: &mut ProcessTree) {
    while tree.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(unix)]
#[test]
fn a_number_that_is_no_child_of_rasp_is_never_signalled() {
    use std::io::BufRead as _;
    let mut shell = Command::new("sh");
    _ = shell
        .args(["-c", "sleep 60 & echo $!; wait"])
        .stdout(std::process::Stdio::piped());
    let mut shell = ProcessTree::spawn(&mut shell).unwrap();
    let mut said = String::new();
    let mut heard = std::io::BufReader::new(shell.take_stdout().unwrap());
    _ = heard.read_line(&mut said).unwrap();
    let other: u32 = said.trim().parse().unwrap();
    kill_group(other);
    ask_to_end(other);
    kill_families(&[other].into());
    assert!(!runs(other));
    std::thread::sleep(Duration::from_millis(100));
    let other = nix::unistd::Pid::from_raw(other.cast_signed());
    assert_eq!(
        nix::sys::signal::kill(other, None),
        Ok(()),
        "it was signalled"
    );
    shell.kill();
}

#[cfg(target_os = "linux")]
#[test]
fn a_group_is_killed_again_only_until_rasp_lets_go_of_its_number() {
    let mut child = ProcessTree::spawn(Command::new("sleep").arg("60")).unwrap();
    let number = child.id();
    let (done, killed) = std::sync::mpsc::channel();
    let killing = std::thread::spawn(move || {
        crate::process_tree::kill_group_until_it_is_gone(number, u32::MAX);
        done.send(()).unwrap();
    });
    wait_for_the_end(&mut child);
    let early = killed.recv_timeout(Duration::from_millis(100));
    assert!(early.is_err(), "it was not killed again");
    drop(child);
    killed.recv_timeout(Duration::from_secs(30)).unwrap();
    killing.join().unwrap();
}

#[cfg(unix)]
#[test]
fn a_tree_ends_as_soon_as_its_last_process_does() {
    signals::are_heard();
    let mut tree = Command::new("sh");
    let mut tree = ProcessTree::spawn(tree.args(["-c", "sleep 60 & exit 3"])).unwrap();
    wait_for_the_end(&mut tree);
    let asked = Instant::now();
    end(&mut tree).unwrap();
    assert!(asked.elapsed() < GRACE_FOR_TASKS);
    assert_eq!(tree.wait().unwrap().code(), Some(3));
}

#[cfg(unix)]
#[test]
fn a_family_ends_down_to_its_last_member() {
    use std::io::Read as _;
    let mut shell = Command::new("sh");
    let script = "sh -c 'sleep 60 & sleep 60 & echo ready; wait' & sleep 60 & wait";
    _ = shell
        .args(["-c", script])
        .stdout(std::process::Stdio::piped());
    let mut shell = ProcessTree::foreground(&mut shell).unwrap();
    let mut said = shell.take_stdout().unwrap();
    let mut ready = [0; 6];
    said.read_exact(&mut ready).unwrap();
    kill_families(&[shell.id()].into());
    let ended = std::thread::spawn(move || std::io::copy(&mut said, &mut std::io::sink()));
    let asked = Instant::now();
    while !ended.is_finished() {
        assert!(
            asked.elapsed() < Duration::from_secs(30),
            "a member still runs"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!shell.wait().unwrap().success());
}

#[cfg(unix)]
#[test]
fn nobody_beside_a_family_is_hung_up_when_it_ends() {
    use std::io::Read as _;
    const FAMILIES: usize = 100;
    let script = "sh -c 'sleep 60 & sleep 60 & echo ready; wait' & sleep 60 & wait";
    for _ in 0..FAMILIES {
        let mut shell = Command::new("sh");
        _ = shell
            .args(["-c", script])
            .stdout(std::process::Stdio::piped());
        let mut shell = ProcessTree::foreground(&mut shell).unwrap();
        let mut ready = [0; 6];
        let mut said = shell.take_stdout().unwrap();
        said.read_exact(&mut ready).unwrap();
        kill_families(&[shell.id()].into());
        _ = std::io::copy(&mut said, &mut std::io::sink()).unwrap();
        assert!(!shell.wait().unwrap().success());
    }
}

#[cfg(target_os = "linux")]
mod given_out_again {
    use std::process::{Command, Stdio};

    use super::super::{Session, end, group_usage};
    use super::wait_for_the_end;
    use crate::process_tree::{ProcessTree, ask_to_end, kill_group};

    const LAST: &str = "/proc/sys/kernel/ns_last_pid";
    const APART: &str = "RASP_TEST_APART";
    const NAMESPACE: [&str; 6] = [
        "--user",
        "--map-root-user",
        "--pid",
        "--fork",
        "--mount-proc",
        "--kill-child",
    ];

    fn apart(more: &[&str], test: impl FnOnce()) {
        if std::env::var_os(APART).is_some() {
            test();
            return;
        }
        let inside = || {
            let mut command = Command::new("unshare");
            _ = command.args(more).args(["sh", "-c"]);
            command
        };
        let can_choose = inside()
            .arg(format!("echo 200 > {LAST}"))
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !can_choose {
            return;
        }
        let thread = std::thread::current();
        let ran = inside()
            .args(["\"$0\" \"$@\""])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", thread.name().unwrap(), "--nocapture"])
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

    fn next_is(number: u32) {
        std::fs::write(LAST, (number - 1).to_string()).unwrap();
    }

    fn stranger(number: u32) -> ProcessTree {
        next_is(number);
        ProcessTree::spawn(Command::new("sleep").arg("60")).unwrap()
    }

    #[test]
    fn a_child_keeps_its_number_until_rasp_lets_go_of_it() {
        apart(&NAMESPACE, || {
            let mut child = ProcessTree::spawn(&mut Command::new("true")).unwrap();
            let number = child.id();
            wait_for_the_end(&mut child);
            assert_eq!(
                child.try_wait_unless_asked().unwrap(),
                child.try_wait().unwrap()
            );
            let mut other = stranger(number);
            assert_ne!(other.id(), number);
            child.kill();
            kill_group(number);
            ask_to_end(number);
            assert!(child.wait().unwrap().success());
            assert!(other.try_wait().unwrap().is_none());
            drop(child);
            let mut next = stranger(number);
            assert_eq!(next.id(), number, "this test cannot choose a number");
            other.kill();
            next.kill();
        });
    }

    #[test]
    fn a_session_that_ended_is_not_mistaken_for_a_later_one() {
        apart(&NAMESPACE, || {
            let mut task = Session::start(Command::new("setsid").arg("true"), true).unwrap();
            let number = task.tree.id();
            wait_for_the_end(&mut task.tree);
            next_is(number);
            let mut other = Session::start(Command::new("setsid").args(["sleep", "60"]), false);
            let other = other.as_mut().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert!(!task.end());
            assert!(other.try_wait().unwrap().is_none());
            other.tree.kill();
        });
    }

    #[test]
    fn numbers_of_another_namespace_are_not_measured() {
        let without_its_own_proc =
            Vec::from_iter(NAMESPACE.into_iter().filter(|part| *part != "--mount-proc"));
        apart(&without_its_own_proc, || {
            let started = std::time::Instant::now();
            let mut child = ProcessTree::spawn(Command::new("sleep").arg("60")).unwrap();
            let usage = group_usage(&child, started);
            assert_eq!((usage.rss, usage.times.len()), (0, 0));
            child.kill();
        });
    }

    #[test]
    fn a_tree_whose_members_cannot_be_listed_is_ended_too() {
        let without_its_own_proc =
            Vec::from_iter(NAMESPACE.into_iter().filter(|part| *part != "--mount-proc"));
        apart(&without_its_own_proc, || {
            let mut tree = Command::new("sh");
            let script = "trap '' TERM; sleep 60 & exit 3";
            let tree = tree.args(["-c", script]).stdout(Stdio::piped());
            let most = std::fs::read_to_string("/proc/sys/kernel/pid_max").unwrap();
            next_is(most.trim().parse::<u32>().unwrap() - 1000);
            let mut tree = ProcessTree::spawn(tree).unwrap();
            let mut said = tree.take_stdout().unwrap();
            wait_for_the_end(&mut tree);
            end(&mut tree).unwrap();
            let ended = std::thread::spawn(move || std::io::copy(&mut said, &mut std::io::sink()));
            let asked = std::time::Instant::now();
            while !ended.is_finished() {
                assert!(asked.elapsed().as_secs() < 20, "a member still runs");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
    }
}
