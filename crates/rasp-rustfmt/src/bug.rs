/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cell::Cell;
use std::fmt;
use std::panic::Location;
use std::slice::SliceIndex;
use std::sync::{Mutex, PoisonError};

thread_local! {
    static FOUND: Cell<Option<Bug>> = const { Cell::new(None) };
    static HIDDEN: Cell<Option<Bug>> = const { Cell::new(None) };
    static STOPPED: Cell<Option<&'static str>> = const { Cell::new(None) };
    static BASE: Cell<usize> = const { Cell::new(0) };
    static SPARE: Cell<usize> = const { Cell::new(STACK >> 2) };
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

const STACK: usize = 64 << 20;
const WORK_PER_BYTE: usize = 1 << 6;
const MIN_WORK: usize = 1 << 25;
const FREE_WIDTH: usize = 1 << 10;
const MAX_WIDTH: usize = 1 << 20;
const MAX_WIDTHS: usize = 1 << 31;
const TOO_DEEP: &str = "nested too deeply to format";
const TOO_DEEP_HERE: &str = "nested too deeply to format under this memory limit";
const TOO_COMPLEX: &str = "too complex to format";

fn stack_address() -> usize {
    let here = 0_u8;
    std::hint::black_box(std::ptr::from_ref(&here)).addr()
}

pub(crate) fn run_limited<T: Send>(
    length: usize,
    run: impl FnOnce() -> T + Send,
) -> Result<T, String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = rasp_write::stack::is_limited()
        .then(|| ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner));
    let work = rasp_crash::carried(run);
    rasp_write::stack::run_on_at_most(STACK, |stack| {
        BASE.set(stack_address());
        SPARE.set(stack >> 2);
        LENGTH.set(length);
        work()
    })
    .map_err(|error| format!("cannot start a thread to read this file: {error}"))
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

pub(crate) fn is_limit(message: &str) -> bool {
    [TOO_DEEP, TOO_DEEP_HERE, TOO_COMPLEX].contains(&message)
}

pub(crate) fn refuse_nesting() {
    stop(TOO_DEEP);
}

fn spend(work: usize) {
    match WORK.get().checked_sub(work) {
        Some(left) => WORK.set(left),
        None => stop(TOO_COMPLEX),
    }
}

pub(crate) fn enter() -> bool {
    enter_text(0)
}

pub(crate) fn enter_text(length: usize) -> bool {
    let used = BASE.get().abs_diff(stack_address());
    let spare = SPARE.get();
    if used > spare.saturating_mul(3) {
        stop(if spare < STACK >> 2 {
            TOO_DEEP_HERE
        } else {
            TOO_DEEP
        });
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
            refuse("too much blank space");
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

pub(crate) fn guard_part<T>(run: impl FnOnce() -> T) -> Option<T> {
    guard(run)
        .inspect_err(|bug| {
            if bug.reason.is_none() && HIDDEN.get().is_none() {
                HIDDEN.set(Some(*bug));
            }
        })
        .ok()
}

pub(crate) fn hidden() -> Option<Bug> {
    HIDDEN.get()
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
