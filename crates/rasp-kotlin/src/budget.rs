use std::time::{Duration, Instant};

use crate::tree::Tree;

const CHECK_EVERY: u32 = 64;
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
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Budget {
    deadline: Option<Instant>,
    memory: Option<usize>,
    calls: u32,
}

impl Budget {
    pub fn new(limits: Limits) -> Self {
        Self {
            deadline: limits
                .time
                .and_then(|time| Instant::now().checked_add(time)),
            memory: limits.memory,
            calls: 0,
        }
    }

    pub fn allows_source(&self, bytes: usize) -> Result<(), Limit> {
        self.allows_memory(bytes.saturating_mul(LEAST_MEMORY_PER_BYTE))
    }

    fn allows_memory(&self, bytes: usize) -> Result<(), Limit> {
        if self.memory.is_some_and(|memory| bytes > memory) {
            Err(Limit::Memory)
        } else {
            Ok(())
        }
    }

    pub fn check(&self, tree: &Tree, findings: usize) -> Result<(), Limit> {
        self.allows_memory(tree.memory().saturating_add(findings))?;
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Limit::Time);
        }
        Ok(())
    }

    #[inline]
    pub fn spend(&mut self, tree: &Tree, findings: usize) -> Result<(), Limit> {
        self.calls = self.calls.wrapping_add(1);
        if self.calls.is_multiple_of(CHECK_EVERY) {
            self.check(tree, findings)
        } else {
            Ok(())
        }
    }
}
