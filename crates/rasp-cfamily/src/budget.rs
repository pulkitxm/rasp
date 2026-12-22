use std::cell::Cell;
use std::fmt;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    pub time: Option<Duration>,
    pub memory: Option<u64>,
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
const PARSER_STACK: usize = STACK / 4;
const LAYOUT_STACK: usize = STACK / 4 * 3;

thread_local! {
    static LIMITS: Cell<Limits> = const { Cell::new(Limits { time: None, memory: None }) };
    static STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
    static BOTTOM: Cell<Option<usize>> = const { Cell::new(None) };
    static SPENT: Cell<Option<Spent>> = const { Cell::new(None) };
}

pub fn start(limits: Limits) {
    LIMITS.set(limits);
    STARTED.set(Some(Instant::now()));
    TICKS.set(0);
    BYTES.set(0);
    BOTTOM.set(Some(stack_position()));
    SPENT.set(None);
}

#[must_use]
pub fn spent() -> Option<Spent> {
    SPENT.get()
}

#[must_use]
pub fn is_spent() -> bool {
    if SPENT.get().is_some() {
        return true;
    }
    let ticks = TICKS.get().wrapping_add(1);
    TICKS.set(ticks);
    if !ticks.is_multiple_of(TICKS_PER_CLOCK) {
        return false;
    }
    let Some(limit) = LIMITS.get().time else {
        return false;
    };
    let over = STARTED
        .get()
        .is_some_and(|started| started.elapsed() > limit);
    if over {
        SPENT.set(Some(Spent::Time(limit)));
    }
    over
}

pub fn reserve(bytes: usize) {
    let total = BYTES.get().saturating_add(bytes as u64);
    BYTES.set(total);
    if let Some(limit) = LIMITS.get().memory
        && total >> 20 >= limit
    {
        SPENT.set(Some(Spent::Memory(limit)));
    }
}

#[must_use]
pub fn held() -> u64 {
    BYTES.get()
}

pub fn restore(held: u64) {
    BYTES.set(held);
}

pub fn release(bytes: usize) {
    BYTES.set(BYTES.get().saturating_sub(bytes as u64));
}

#[inline(never)]
fn stack_position() -> usize {
    let marker = 0_u8;
    std::ptr::from_ref(std::hint::black_box(&marker)).addr()
}

fn uses_more_than(limit: usize) -> bool {
    let is_over = BOTTOM
        .get()
        .is_some_and(|bottom| bottom.abs_diff(stack_position()) > limit);
    if is_over && SPENT.get().is_none() {
        SPENT.set(Some(Spent::Nesting));
    }
    is_over
}

#[must_use]
pub fn is_too_deep_to_parse() -> bool {
    uses_more_than(PARSER_STACK)
}

#[must_use]
pub fn is_too_deep_to_lay_out() -> bool {
    uses_more_than(LAYOUT_STACK)
}
