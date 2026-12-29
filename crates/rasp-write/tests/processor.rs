use std::hint::black_box;
use std::time::{Duration, Instant};

use rasp_write::processor_time;

fn work_during(run: impl FnOnce()) -> Duration {
    let before = processor_time().unwrap();
    run();
    processor_time().unwrap() - before
}

fn steps(count: u64) {
    for step in 0..count {
        _ = black_box(step);
    }
}

#[test]
fn work_counts_in_fine_steps_and_waiting_does_not() {
    let waiting = work_during(|| std::thread::sleep(Duration::from_millis(300)));
    assert!(waiting < Duration::from_millis(100), "{waiting:?}");
    let working = work_during(|| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(300) {
            steps(1_000);
        }
    });
    assert!(working > waiting, "{working:?} after {waiting:?}");
    let ended = work_during(|| {
        std::thread::spawn(|| steps(20_000_000)).join().unwrap();
    });
    assert!(ended > Duration::from_millis(1), "{ended:?}");
    let short = (0..100)
        .map(|_| work_during(|| steps(200_000)))
        .min()
        .unwrap();
    assert!(!short.is_zero());
    assert!(short < Duration::from_millis(15), "{short:?}");
}
