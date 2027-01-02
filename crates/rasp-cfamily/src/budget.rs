use std::cell::Cell;
use std::fmt;
use std::time::Duration;

use rasp_write::watched_time;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    pub time: Option<Duration>,
    pub memory: Option<u64>,
    pub stack: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spent {
    Time(Duration),
    Memory(u64),
    Nesting,
}

impl fmt::Display for Spent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(limit) => write!(f, "timed out after {}s", limit.as_secs()),
            Self::Memory(limit) => write!(f, "used more than {limit} MiB of memory"),
            Self::Nesting => f.write_str("cannot follow code that is nested this deep"),
        }
    }
}

const TICKS_PER_CLOCK: u32 = 256;

pub const STACK: usize = 256 << 20;

const SHALLOW: usize = 1 << 20;

#[derive(Debug)]
struct Budget {
    limits: Cell<Limits>,
    started: Cell<Duration>,
    ticks: Cell<u32>,
    bytes: Cell<u64>,
    bottom: Cell<usize>,
    stack: Cell<usize>,
    spent: Cell<Option<Spent>>,
    went_deep: Cell<bool>,
}

thread_local! {
    static BUDGET: Budget = const {
        Budget {
            limits: Cell::new(Limits { time: None, memory: None, stack: None }),
            started: Cell::new(Duration::ZERO),
            ticks: Cell::new(0),
            bytes: Cell::new(0),
            bottom: Cell::new(0),
            stack: Cell::new(STACK),
            spent: Cell::new(None),
            went_deep: Cell::new(false),
        }
    };
}

pub fn start(limits: Limits) {
    let bottom = stack_position();
    BUDGET.with(|budget| {
        budget.limits.set(limits);
        budget.started.set(watched_time());
        budget.ticks.set(0);
        budget.bytes.set(0);
        budget.bottom.set(bottom);
        budget.stack.set(limits.stack.unwrap_or(STACK));
        budget.spent.set(None);
        budget.went_deep.set(false);
    });
}

#[must_use]
pub fn spent() -> Option<Spent> {
    BUDGET.with(|budget| budget.spent.get())
}

#[inline]
#[must_use]
pub fn is_spent() -> bool {
    BUDGET.with(|budget| {
        if budget.spent.get().is_some() {
            return true;
        }
        let ticks = budget.ticks.get().wrapping_add(1);
        budget.ticks.set(ticks);
        ticks.is_multiple_of(TICKS_PER_CLOCK) && passed(budget)
    })
}

#[must_use]
pub fn is_late() -> bool {
    BUDGET.with(|budget| budget.spent.get().is_some() || passed(budget))
}

#[cold]
fn passed(budget: &Budget) -> bool {
    let Some(limit) = budget.limits.get().time else {
        return false;
    };
    let over = watched_time().saturating_sub(budget.started.get()) > limit;
    if over {
        budget.spent.set(Some(Spent::Time(limit)));
    }
    over
}

pub fn reserve(bytes: usize) {
    BUDGET.with(|budget| {
        let total = budget.bytes.get().saturating_add(bytes as u64);
        budget.bytes.set(total);
        if let Some(limit) = budget.limits.get().memory
            && total >> 20 >= limit
        {
            budget.spent.set(Some(Spent::Memory(limit)));
        }
    });
}

#[must_use]
pub fn vec_for<T>(count: usize) -> Vec<T> {
    let bytes = count.saturating_mul(size_of::<T>());
    reserve(bytes);
    if spent().is_some() {
        return Vec::new();
    }
    release(bytes);
    Vec::with_capacity(count)
}

pub fn push_repeated(text: &mut String, count: u32, character: char) {
    reserve((count as usize).saturating_mul(3));
    if spent().is_none() {
        text.extend(std::iter::repeat_n(character, count as usize));
    }
}

#[must_use]
pub fn held() -> u64 {
    BUDGET.with(|budget| budget.bytes.get())
}

pub fn restore(held: u64) {
    BUDGET.with(|budget| budget.bytes.set(held));
}

pub fn release(bytes: usize) {
    BUDGET.with(|budget| {
        budget
            .bytes
            .set(budget.bytes.get().saturating_sub(bytes as u64));
    });
}

#[must_use]
pub fn went_deep() -> bool {
    BUDGET.with(|budget| budget.went_deep.get())
}

#[inline]
fn stack_position() -> usize {
    let marker = 0_u8;
    std::ptr::from_ref(std::hint::black_box(&marker)).addr()
}

#[inline]
fn uses_more_quarters_than(quarters: usize) -> bool {
    let position = stack_position();
    BUDGET.with(|budget| {
        let bottom = budget.bottom.get();
        let limit = budget.stack.get() / 4 * quarters;
        let depth = bottom.abs_diff(position);
        if depth > SHALLOW {
            budget.went_deep.set(true);
        }
        let is_over = bottom != 0 && depth > limit;
        if is_over && budget.spent.get().is_none() {
            budget.spent.set(Some(Spent::Nesting));
        }
        is_over
    })
}

#[inline]
#[must_use]
pub fn is_too_deep_to_parse() -> bool {
    uses_more_quarters_than(1)
}

#[inline]
#[must_use]
pub fn is_too_deep_to_lay_out() -> bool {
    uses_more_quarters_than(3)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Limits, Spent, is_late, spent, start};

    #[test]
    fn a_pause_does_not_use_up_the_time_of_a_file() {
        let limit = Duration::from_secs(1);
        start(Limits {
            time: Some(limit),
            ..Limits::default()
        });
        std::thread::sleep(limit * 2);
        assert!(!is_late());
        while !is_late() {
            std::hint::spin_loop();
        }
        assert_eq!(spent(), Some(Spent::Time(limit)));
    }
}
