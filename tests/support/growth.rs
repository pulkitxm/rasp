use std::time::{Duration, Instant};

const PARTS: usize = 16;
const MOST_TIMES_AS_LONG: u32 = 4;
const TRIES: usize = 8;

#[cfg(test)]
pub(crate) fn in_a_straight_line<T>(
    name: &str,
    count: usize,
    make: impl Fn(usize) -> T,
    run: impl Fn(&T),
) {
    let (part, whole) = (make(count.div_euclid(PARTS)), make(count));
    let time = |input: &T, runs: usize| {
        let start = Instant::now();
        for _ in 0..runs {
            run(input);
        }
        start.elapsed()
    };
    let mut in_parts = Duration::MAX;
    let mut at_once = Duration::MAX;
    for _ in 0..TRIES {
        in_parts = in_parts.min(time(&part, PARTS));
        at_once = at_once.min(time(&whole, 1));
        if at_once < in_parts.saturating_mul(MOST_TIMES_AS_LONG) {
            return;
        }
    }
    panic!("{name}: {count} took {at_once:?} at once and {in_parts:?} in {PARTS} parts");
}
