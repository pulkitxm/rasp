use std::time::{Duration, Instant};

const LONGEST: u64 = 64;
const REST: Duration = Duration::from_secs(45);
const STUCK: Duration = Duration::from_mins(10);

pub(crate) fn enough<T>(
    waits: u64,
    run: impl Fn(u64) -> T,
    ran_out: impl Fn(&T, u64) -> bool,
) -> (u64, T) {
    let mut limit = 1;
    loop {
        let started = Instant::now();
        let result = run(limit);
        let took = started.elapsed();
        let rest = took.saturating_sub(Duration::from_secs(waits * limit));
        let late = rest > REST;
        assert!(
            rest < STUCK && (!late || limit < LONGEST),
            "{waits} waits for {limit}s took {took:?}"
        );
        if limit >= LONGEST {
            return (limit, result);
        }
        if !late && !ran_out(&result, limit) {
            return (limit, result);
        }
        limit *= 4;
    }
}
