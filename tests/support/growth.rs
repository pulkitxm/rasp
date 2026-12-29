use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

static ALONE: Mutex<()> = Mutex::new(());

const PARTS: usize = 16;
const MOST_TIMES_AS_LONG: u32 = 4;
const TRIES: u32 = 64;
const FEWEST_TRIES: u32 = 8;
const PATIENCE: Duration = Duration::from_mins(1);
const PAUSE: Duration = Duration::from_millis(1);
const ENOUGH: Duration = Duration::from_millis(250);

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
        let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let (start, worked) = (Instant::now(), rasp_write::processor_time());
        for _ in 0..runs {
            run(input);
        }
        let elapsed = start.elapsed();
        rasp_write::processor_time()
            .zip(worked)
            .map_or(elapsed, |(now, before)| {
                elapsed.min(now.saturating_sub(before))
            })
    };
    let is_straight = |at_once: Duration, in_parts: Duration| {
        at_once < in_parts.saturating_mul(MOST_TIMES_AS_LONG)
    };
    let mut in_parts = Duration::MAX;
    let mut at_once = Duration::MAX;
    let first = Instant::now();
    for tries in 1..=u32::MAX {
        if tries > FEWEST_TRIES && first.elapsed() > PATIENCE {
            break;
        }
        in_parts = in_parts.min(time(&part, PARTS));
        if tries == 1 || !is_straight(at_once, in_parts) {
            at_once = at_once.min(time(&whole, 1));
        }
        let is_sure = tries >= TRIES || tries > 1 && in_parts.saturating_mul(tries) >= ENOUGH;
        if is_sure && is_straight(at_once, in_parts) {
            return;
        }
    }
    assert!(
        is_straight(at_once, in_parts),
        "{name}: {count} took {at_once:?} at once and {in_parts:?} in {PARTS} parts"
    );
}
