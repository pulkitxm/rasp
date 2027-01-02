use std::time::Duration;

use rasp_write::watched_time;

const CHECK_EVERY: u32 = 1024;
const LEAST_MEMORY_PER_BYTE: usize = 16;

#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub time: Option<Duration>,
    pub memory: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Time,
    Memory,
    Depth,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Budget {
    deadline: Option<Duration>,
    memory: Option<usize>,
    held: usize,
    steps: u32,
    exceeded: Option<Limit>,
}

impl Budget {
    pub fn new(limits: Limits) -> Self {
        Self {
            deadline: limits
                .time
                .and_then(|time| watched_time().checked_add(time)),
            memory: limits.memory,
            ..Self::default()
        }
    }

    pub const fn holding(self, bytes: usize) -> Self {
        Self {
            held: self.held.saturating_add(bytes),
            ..self
        }
    }

    pub fn allows_source(&mut self, bytes: usize) -> Result<(), Limit> {
        self.check(bytes.saturating_mul(LEAST_MEMORY_PER_BYTE))
    }

    fn find_exceeded(&self, memory: usize) -> Option<Limit> {
        let needed = memory.saturating_add(self.held);
        if self.memory.is_some_and(|most| needed > most) {
            return Some(Limit::Memory);
        }
        self.deadline
            .filter(|deadline| watched_time() >= *deadline)
            .map(|_| Limit::Time)
    }

    const fn result(&self) -> Result<(), Limit> {
        match self.exceeded {
            Some(limit) => Err(limit),
            None => Ok(()),
        }
    }

    pub fn check(&mut self, memory: usize) -> Result<(), Limit> {
        if self.exceeded.is_none() {
            self.exceeded = self.find_exceeded(memory);
        }
        self.result()
    }

    pub fn join(&mut self, other: &Self) -> Result<(), Limit> {
        self.exceeded = self.exceeded.or(other.exceeded);
        self.result()
    }

    #[inline]
    pub fn step(&mut self, memory: impl FnOnce() -> usize) -> Result<(), Limit> {
        self.steps = self.steps.wrapping_add(1);
        if self.steps.is_multiple_of(CHECK_EVERY) {
            self.check(memory())
        } else {
            self.result()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Duration;

    use super::{Budget, Limit, Limits};

    const ALONE: &str = "RASP_TEST_KOTLIN_PAUSE";
    const NAME: &str =
        "budget::tests::a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit";

    #[test]
    fn a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit() {
        if std::env::var_os(ALONE).is_none() {
            let mut alone = Command::new(std::env::current_exe().unwrap());
            let run = alone.args(["--exact", NAME]).env(ALONE, "1").output();
            let run = run.unwrap();
            let shown = String::from_utf8_lossy(&run.stdout);
            assert!(shown.contains("1 passed"), "{shown}");
            return;
        }
        let limit = Duration::from_secs(1);
        let mut budget = Budget::new(Limits {
            time: Some(limit),
            memory: None,
        });
        std::thread::sleep(limit * 2);
        assert_eq!(budget.check(0), Ok(()));
        while budget.check(0).is_ok() {
            std::hint::spin_loop();
        }
        assert_eq!(budget.check(0), Err(Limit::Time));
        std::thread::sleep(limit);
        let mut after_idle_time = Budget::new(Limits {
            time: Some(limit / 4),
            memory: None,
        });
        assert_eq!(after_idle_time.check(0), Ok(()));
    }
}
