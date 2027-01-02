use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const LONGEST_GAP: Duration = Duration::from_millis(500);

static WATCHED: Mutex<Option<(Instant, Duration)>> = Mutex::new(None);

#[must_use]
pub fn watched_time() -> Duration {
    let mut watched = WATCHED.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    let (last, before) = watched.unwrap_or((now, Duration::ZERO));
    let time = before + now.saturating_duration_since(last).min(LONGEST_GAP);
    *watched = Some((now, time));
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
