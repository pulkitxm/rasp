use std::sync::{LazyLock, Mutex, PoisonError};

use win32job::{ExtendedLimitInfo, Job};

const DEEPEST: usize = 32;

#[derive(Debug)]
struct Cradle {
    jobs: Vec<Job>,
    protects: bool,
    starting: usize,
    renew: bool,
}

static CRADLE: LazyLock<Mutex<Cradle>> = LazyLock::new(|| {
    Mutex::new(Cradle {
        jobs: Vec::new(),
        protects: false,
        starting: 0,
        renew: true,
    })
});

impl Cradle {
    fn change(change: impl FnOnce(&mut Self)) {
        change(&mut CRADLE.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn enter(&mut self) {
        if self.starting == 0 {
            if self.renew {
                self.renew = false;
                let next = (self.jobs.len() < DEEPEST).then(holding_rasp).flatten();
                self.protects = next.is_some();
                self.jobs.extend(next);
            }
            self.end_with_rasp(true);
        }
        self.starting += 1;
    }

    fn leave(&mut self) {
        self.starting = self.starting.saturating_sub(1);
        if self.starting == 0 {
            self.end_with_rasp(false);
        }
    }

    fn end_with_rasp(&self, end: bool) {
        if let Some(job) = self.jobs.last().filter(|_| self.protects) {
            let mut limits = ExtendedLimitInfo::new();
            if end {
                _ = limits.limit_kill_on_job_close();
            }
            drop(job.set_extended_limit_info(&limits));
        }
    }
}

fn holding_rasp() -> Option<Job> {
    let job = Job::create().ok()?;
    job.assign_current_process().ok()?;
    Some(job)
}

#[derive(Debug)]
pub(crate) struct Starting(());

impl Starting {
    pub(crate) fn new() -> Self {
        Cradle::change(Cradle::enter);
        Self(())
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        Cradle::change(Cradle::leave);
    }
}

pub(crate) fn spare_the_started() {
    Cradle::change(|cradle| cradle.renew = true);
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    use super::{Starting, spare_the_started};

    const FOLDER: &str = "RASP_TEST_CRADLE_FOLDER";
    const HELPER: &str = "cradle::tests::a_rasp_that_waits_to_be_killed";

    fn long_lived() -> u32 {
        Command::new("ping")
            .args(["-n", "300", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
            .id()
    }

    fn runs(id: u32) -> bool {
        let id = Pid::from_u32(id);
        let mut system = System::new();
        _ = system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[id]),
            true,
            ProcessRefreshKind::nothing().without_tasks(),
        );
        system.process(id).is_some()
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(120), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_rasp_that_waits_to_be_killed() {
        let Some(folder) = std::env::var_os(FOLDER) else {
            return;
        };
        let first = Starting::new();
        let spared = long_lived();
        drop(first);
        spare_the_started();
        let _second = Starting::new();
        let ids = format!("{spared} {}", long_lived());
        let folder = Path::new(&folder);
        std::fs::write(folder.join("new"), ids).unwrap();
        std::fs::rename(folder.join("new"), folder.join("ids")).unwrap();
        std::thread::sleep(Duration::from_secs(300));
    }

    #[test]
    fn a_kill_ends_what_is_starting_and_spares_what_was_started() {
        let folder = tempfile::tempdir().unwrap();
        let mut rasp = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", HELPER])
            .env(FOLDER, folder.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let ids = folder.path().join("ids");
        wait_until("the helper starts both", || ids.is_file());
        let ids: Vec<u32> = std::fs::read_to_string(ids)
            .unwrap()
            .split(' ')
            .map(|id| id.parse().unwrap())
            .collect();
        let &[spared, starting] = ids.as_slice() else {
            panic!("{ids:?}");
        };
        let ran = [runs(spared), runs(starting)];
        rasp.kill().unwrap();
        drop(rasp.wait());
        wait_until("the one that was starting ends", || !runs(starting));
        std::thread::sleep(Duration::from_secs(1));
        let lives_on = runs(spared);
        drop(
            Command::new("taskkill")
                .args(["/F", "/PID", &spared.to_string()])
                .output(),
        );
        assert_eq!(ran, [true, true]);
        assert!(lives_on, "the one that was started before was killed");
    }
}
