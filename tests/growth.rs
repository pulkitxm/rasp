#[path = "support/growth.rs"]
mod growth;

use std::cell::Cell;
use std::time::{Duration, Instant};

const PARTS: usize = 16;

fn steps(count: usize) {
    for step in 0..count {
        _ = std::hint::black_box(step);
    }
}

fn wait(time: Duration) {
    std::thread::sleep(time);
}

fn work(time: Duration) {
    let start = Instant::now();
    while start.elapsed() < time {
        steps(100);
    }
}

fn squares_after(pause_for: fn(Duration), pauses: &[u64]) {
    let left = Cell::new(pauses);
    let calls = Cell::new(0_usize);
    growth::in_a_straight_line(
        "steps",
        2_000,
        |count| count,
        |count| {
            if *count < 2_000 && calls.replace(calls.get() + 1).is_multiple_of(PARTS) {
                let (pause, rest) = left.get().split_first().unwrap_or((&0, &[]));
                left.set(rest);
                pause_for(Duration::from_millis(*pause));
            }
            steps(count.pow(2));
        },
    );
}

#[test]
fn work_that_grows_with_its_input_passes() {
    growth::in_a_straight_line("steps", 200_000, |count| count, |count| steps(*count));
}

#[test]
#[should_panic(expected = "at once and")]
fn work_that_grows_with_the_square_of_its_input_is_found() {
    growth::in_a_straight_line("steps", 2_000, |count| count, |count| steps(count.pow(2)));
}

#[test]
#[should_panic(expected = "at once and")]
fn a_pause_while_the_parts_are_measured_hides_nothing() {
    squares_after(wait, &[200]);
}

#[test]
#[should_panic(expected = "at once and")]
fn two_pauses_while_the_parts_are_measured_hide_nothing() {
    squares_after(wait, &[200, 10]);
}

#[test]
#[should_panic(expected = "at once and")]
fn work_beside_the_parts_hides_nothing() {
    squares_after(work, &[200]);
}

#[test]
#[should_panic(expected = "at once and")]
fn work_beside_the_parts_that_comes_twice_hides_nothing() {
    squares_after(work, &[200, 10]);
}

#[test]
fn waiting_for_a_processor_is_no_growth() {
    growth::in_a_straight_line(
        "steps",
        200_000,
        |count| count,
        |count| {
            if *count == 200_000 {
                wait(Duration::from_millis(30));
            }
            steps(*count);
        },
    );
}
