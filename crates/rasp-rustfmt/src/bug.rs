/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cell::Cell;
use std::fmt;
use std::panic::{Location, resume_unwind};
use std::slice::SliceIndex;

thread_local! {
    static FOUND: Cell<Option<Bug>> = const { Cell::new(None) };
    static STOPPED: Cell<Option<&'static str>> = const { Cell::new(None) };
    static BASE: Cell<usize> = const { Cell::new(0) };
    static WORK: Cell<usize> = const { Cell::new(0) };
    static LENGTH: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
pub(crate) struct Bug {
    place: &'static Location<'static>,
    reason: Option<&'static str>,
}

impl fmt::Display for Bug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.reason {
            Some(reason) => write!(f, "rustfmt cannot format this: {reason}"),
            None => write!(
                f,
                "the formatter failed at {}:{}",
                self.place.file(),
                self.place.line()
            ),
        }
    }
}

const MAX_STACK: usize = 48 << 20;
const STACK: usize = 64 << 20;
const WORK_PER_BYTE: usize = 1 << 6;
const MIN_WORK: usize = 1 << 25;
const FREE_WIDTH: usize = 1 << 10;
const MAX_WIDTH: usize = 1 << 20;
const MAX_WIDTHS: usize = 1 << 31;

fn stack_address() -> usize {
    let here = 0_u8;
    std::hint::black_box(std::ptr::from_ref(&here)).addr()
}

pub(crate) fn run_limited<T: Send>(
    length: usize,
    run: impl FnOnce() -> T + Send,
) -> Result<T, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                BASE.set(stack_address());
                LENGTH.set(length);
                run()
            })
            .map_err(|error| format!("cannot start a thread with a {STACK} byte stack: {error}"))?
            .join()
            .map_or_else(|panic| resume_unwind(panic), Ok)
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

pub(crate) fn refuse_nesting() {
    stop("nested too deeply to format");
}

fn spend(work: usize) {
    match WORK.get().checked_sub(work) {
        Some(left) => WORK.set(left),
        None => stop("too complex to format"),
    }
}

pub(crate) fn enter() -> bool {
    enter_text(0)
}

pub(crate) fn enter_text(length: usize) -> bool {
    let used = BASE.get().abs_diff(stack_address());
    if used > MAX_STACK {
        refuse_nesting();
    }
    spend((used >> 12).plus(length >> 1).plus(1));
    STOPPED.get().is_none()
}

#[track_caller]
fn find(reason: Option<&'static str>) {
    if FOUND.get().is_none() {
        FOUND.set(Some(Bug {
            place: Location::caller(),
            reason,
        }));
    }
}

#[track_caller]
pub(crate) fn report() {
    find(None);
}

#[track_caller]
pub(crate) fn refuse(reason: &'static str) {
    find(Some(reason));
}

#[track_caller]
pub(crate) fn blank(blank: char, width: usize) -> String {
    if width > FREE_WIDTH {
        if width > MAX_WIDTH || width.saturating_mul(LENGTH.get()) > MAX_WIDTHS {
            refuse("the options ask for too much blank space");
            return String::new();
        }
        spend(width >> 6);
    }
    std::iter::repeat_n(blank, width).collect()
}

pub(crate) fn guard<T>(run: impl FnOnce() -> T) -> Result<T, Bug> {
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
        if let Some(part) = self.get(index) {
            part
        } else {
            report();
            ""
        }
    }
}

impl<T> Cut for [T] {
    #[track_caller]
    fn cut<I: SliceIndex<Self, Output = Self>>(&self, index: I) -> &Self {
        if let Some(part) = self.get(index) {
            part
        } else {
            report();
            &[]
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{MAX_STACK, STACK, run_limited, stack_address};

    fn reserved(length: usize) -> usize {
        run_limited(length, || {
            let here = stack_address();
            std::fs::read_to_string("/proc/self/maps")
                .unwrap_or_default()
                .lines()
                .filter_map(|line| {
                    let (start, end) = line.split_whitespace().next()?.split_once('-')?;
                    let start = usize::from_str_radix(start, 16).ok()?;
                    let end = usize::from_str_radix(end, 16).ok()?;
                    (start..end).contains(&here).then(|| end.abs_diff(start))
                })
                .sum()
        })
        .unwrap_or_default()
    }

    #[test]
    fn a_large_file_asks_for_no_larger_stack() {
        for length in [0, 10 << 20, 10 << 30, usize::MAX] {
            let reserved = reserved(length);
            assert!(reserved > MAX_STACK, "{length}: {reserved}");
            assert!(reserved < STACK + (8 << 20), "{length}: {reserved}");
        }
    }
}
