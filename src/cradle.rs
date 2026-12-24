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
    use std::fs::{File, TryLockError};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use super::{Starting, spare_the_started};

    const FOLDER: &str = "RASP_TEST_CRADLE_FOLDER";
    const PART: &str = "RASP_TEST_CRADLE_PART";
    const PARTS: &str = "cradle::tests::a_part_of_the_test_below";

    fn start(part: &str, folder: &Path) -> Child {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", PARTS])
            .env(FOLDER, folder)
            .env(PART, part)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn runs(part: &str, folder: &Path) -> bool {
        File::open(folder.join(part))
            .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(120), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_part_of_the_test_below() {
        let Some(folder) = std::env::var_os(FOLDER) else {
            return;
        };
        let folder = Path::new(&folder);
        let part = std::env::var(PART).unwrap();
        if part == "rasp" {
            let first = Starting::new();
            drop(start("spared", folder));
            drop(first);
            spare_the_started();
            let _second = Starting::new();
            drop(start("starting", folder));
            wait_for_the_end(folder);
        } else {
            let file = File::create(folder.join(&part)).unwrap();
            file.lock().unwrap();
            wait_for_the_end(folder);
        }
    }

    fn wait_for_the_end(folder: &Path) {
        let started = Instant::now();
        while folder.is_dir()
            && !folder.join("end").exists()
            && started.elapsed() < Duration::from_mins(5)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_kill_ends_what_is_starting_and_spares_what_was_started() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let mut rasp = start("rasp", folder);
        wait_until("both run", || {
            runs("spared", folder) && runs("starting", folder)
        });
        rasp.kill().unwrap();
        drop(rasp.wait());
        wait_until("the one that was starting ends", || {
            !runs("starting", folder)
        });
        std::thread::sleep(Duration::from_secs(1));
        let lives_on = runs("spared", folder);
        drop(File::create(folder.join("end")));
        assert!(lives_on, "the one that was started before was killed");
        wait_until("the other one ends", || !runs("spared", folder));
    }
}
