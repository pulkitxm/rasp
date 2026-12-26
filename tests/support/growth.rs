use std::time::{Duration, Instant};

const PARTS: usize = 16;
const MOST_TIMES_AS_LONG: u32 = 4;
const TRIES: u32 = 64;
const FEWEST_TRIES: u32 = 8;
const PATIENCE: Duration = Duration::from_mins(1);
const PAUSE: Duration = Duration::from_millis(1);

#[cfg(test)]
pub(crate) fn in_a_straight_line<T>(
    name: &str,
    count: usize,
    make: impl Fn(usize) -> T,
    run: impl Fn(&T),
) {
    let (part, whole) = (make(count.div_euclid(PARTS)), make(count));
    let time = |input: &T, runs: usize| {
        std::thread::sleep(PAUSE);
        let start = Instant::now();
        for _ in 0..runs {
            run(input);
        }
        start.elapsed()
    };
    let mut in_parts = Duration::MAX;
    let mut at_once = Duration::MAX;
    let first = Instant::now();
    for tries in 0..TRIES {
        if tries >= FEWEST_TRIES && first.elapsed() > PATIENCE {
            break;
        }
        in_parts = in_parts.min(time(&part, PARTS));
        at_once = at_once.min(time(&whole, 1));
        if at_once < in_parts.saturating_mul(MOST_TIMES_AS_LONG) {
            return;
        }
    }
    panic!("{name}: {count} took {at_once:?} at once and {in_parts:?} in {PARTS} parts");
}
