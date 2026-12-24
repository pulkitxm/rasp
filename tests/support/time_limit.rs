use std::time::{Duration, Instant};

const LONGEST: u64 = 64;
const STUCK: Duration = Duration::from_hours(1);

pub(crate) fn enough<T>(run: impl Fn(u64) -> T, ran_out: impl Fn(&T, u64) -> bool) -> (u64, T) {
    let mut limit = 1;
    loop {
        let started = Instant::now();
        let result = run(limit);
        let took = started.elapsed();
        assert!(took < STUCK, "a stuck program was waited for");
        let late = took > Duration::from_secs(10 * (limit + 1));
        if limit >= LONGEST || !(late || ran_out(&result, limit)) {
            return (limit, result);
        }
        limit *= 4;
    }
}
