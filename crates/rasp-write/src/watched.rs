use std::cell::Cell;
use std::time::{Duration, Instant};

const LONGEST_GAP: Duration = Duration::from_millis(500);

thread_local! {
    static WATCHED: Cell<Option<(Instant, Duration)>> = const { Cell::new(None) };
}

#[must_use]
pub fn watched_time() -> Duration {
    let now = Instant::now();
    let (last, before) = WATCHED.get().unwrap_or((now, Duration::ZERO));
    let time = before + now.saturating_duration_since(last).min(LONGEST_GAP);
    WATCHED.set(Some((now, time)));
    time
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{LONGEST_GAP, watched_time};

    #[test]
    fn a_pause_counts_as_a_short_gap_and_work_in_full() {
        let before = watched_time();
        std::thread::sleep(LONGEST_GAP * 3);
        assert_eq!(watched_time() - before, LONGEST_GAP);
        let (began, before) = (Instant::now(), watched_time());
        while watched_time() - before < LONGEST_GAP * 2 {
            std::hint::spin_loop();
        }
        assert!(began.elapsed() >= LONGEST_GAP * 2);
    }
}
