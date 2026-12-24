use std::time::{Duration, Instant};

const LONGEST: u64 = 64;
const REST: Duration = Duration::from_secs(45);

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
        let late = took > Duration::from_secs(waits * limit) + REST;
        if limit >= LONGEST {
            assert!(!late, "{waits} waits for {limit}s took {took:?}");
            return (limit, result);
        }
        if !late && !ran_out(&result, limit) {
            return (limit, result);
        }
        limit *= 4;
    }
}
