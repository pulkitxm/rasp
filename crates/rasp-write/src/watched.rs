use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

const LONGEST_GAP: Duration = Duration::from_millis(500);

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static LAST: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static GAP: Mutex<()> = Mutex::new(());

#[must_use]
pub fn watched_time() -> Duration {
    let skipped = SKIPPED.load(Ordering::Acquire);
    let now = since_start();
    if too_long_before(now) == 0 {
        LAST.fetch_max(now, Ordering::AcqRel);
        if SKIPPED.load(Ordering::Acquire) == skipped {
            return Duration::from_nanos(now.saturating_sub(skipped));
        }
    }
    look_alone()
}

fn since_start() -> u64 {
    nanoseconds(START.elapsed())
}

fn nanoseconds(time: Duration) -> u64 {
    u64::try_from(time.as_nanos()).unwrap_or(u64::MAX)
}

fn too_long_before(now: u64) -> u64 {
    now.saturating_sub(LAST.load(Ordering::Acquire))
        .saturating_sub(nanoseconds(LONGEST_GAP))
}

#[cold]
fn look_alone() -> Duration {
    let _one_at_a_time = GAP.lock().unwrap_or_else(PoisonError::into_inner);
    let now = since_start();
    let skipped = SKIPPED.load(Ordering::Acquire) + too_long_before(now);
    SKIPPED.store(skipped, Ordering::Release);
    LAST.fetch_max(now, Ordering::AcqRel);
    Duration::from_nanos(now.saturating_sub(skipped))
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
        threads_that_look_together_after_a_pause_count_it_once();
    }

    fn threads_that_look_together_after_a_pause_count_it_once() {
        for _ in 0..3 {
            let before = watched_time();
            std::thread::sleep(LONGEST_GAP * 2);
            let began = Instant::now();
            let latest = std::thread::scope(|scope| {
                let looks: Vec<_> = (0..16).map(|_| scope.spawn(watched_time)).collect();
                looks.into_iter().map(|look| look.join().unwrap()).max()
            });
            assert!(latest.unwrap() - before <= LONGEST_GAP + began.elapsed());
        }
    }
}
