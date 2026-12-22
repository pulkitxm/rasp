use std::cell::Cell;
use std::panic::Location;
use std::slice::SliceIndex;

thread_local! {
    static FOUND: Cell<Option<&'static Location<'static>>> = const { Cell::new(None) };
    static STOPPED: Cell<Option<&'static str>> = const { Cell::new(None) };
    static BASE: Cell<usize> = const { Cell::new(0) };
    static WORK: Cell<usize> = const { Cell::new(0) };
}

const MAX_STACK: usize = 48 << 20;
const STACK: usize = 64 << 20;
const STACK_PER_BYTE: usize = 1 << 10;
const WORK_PER_BYTE: usize = 1 << 6;
const MIN_WORK: usize = 1 << 25;

fn stack_address() -> usize {
    let here = 0_u8;
    std::hint::black_box(std::ptr::from_ref(&here)).addr()
}

pub(crate) fn run_limited<T: Send>(
    length: usize,
    run: impl FnOnce() -> T + Send,
) -> Result<T, String> {
    let stack = length.saturating_mul(STACK_PER_BYTE).saturating_add(STACK);
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, || {
                BASE.set(stack_address());
                run()
            })
            .map_err(|error| format!("cannot start a thread with a {stack} byte stack: {error}"))?
            .join()
            .map_err(|_| "the formatter failed".to_owned())
    })
}

pub(crate) fn start(length: usize) {
    STOPPED.set(None);
    WORK.set(
        length
            .saturating_mul(WORK_PER_BYTE)
            .saturating_add(MIN_WORK),
    );
}

pub(crate) fn work_left() -> usize {
    WORK.get()
}

pub(crate) fn stopped() -> Option<&'static str> {
    STOPPED.get()
}

fn stop(reason: &'static str) {
    if STOPPED.get().is_none() {
        STOPPED.set(Some(reason));
    }
}

pub(crate) fn enter() -> bool {
    enter_text(0)
}

pub(crate) fn enter_text(length: usize) -> bool {
    let used = BASE.get().abs_diff(stack_address());
    if used > MAX_STACK {
        stop("nested too deeply to format");
    }
    match WORK.get().checked_sub(1 + (used >> 12) + (length >> 1)) {
        Some(left) => WORK.set(left),
        None => stop("too complex to format"),
    }
    STOPPED.get().is_none()
}

#[track_caller]
pub(crate) fn report() {
    if FOUND.get().is_none() {
        FOUND.set(Some(Location::caller()));
    }
}

pub(crate) fn guard<T>(run: impl FnOnce() -> T) -> Result<T, &'static Location<'static>> {
    let outer = FOUND.take();
    let result = run();
    FOUND.replace(outer).map_or(Ok(result), Err)
}

pub(crate) trait Cut {
    fn cut<I: SliceIndex<Self, Output = Self>>(&self, index: I) -> &Self;
}

impl Cut for str {
    #[track_caller]
    fn cut<I: SliceIndex<Self, Output = Self>>(&self, index: I) -> &Self {
        match self.get(index) {
            Some(part) => part,
            None => {
                report();
                ""
            }
        }
    }
}

impl<T> Cut for [T] {
    #[track_caller]
    fn cut<I: SliceIndex<Self, Output = Self>>(&self, index: I) -> &Self {
        match self.get(index) {
            Some(part) => part,
            None => {
                report();
                &[]
            }
        }
    }
}
