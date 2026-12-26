use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static WRITTEN: AtomicUsize = AtomicUsize::new(0);

#[test]
fn threads_that_write_all_the_time_let_a_crashed_run_have_the_lock() {
    for _ in 0..32 {
        drop(std::thread::spawn(|| {
            loop {
                let _working = rasp_crash::reading("a test", Path::new("a"));
                rasp_write::undivided(|| std::thread::sleep(Duration::from_millis(5)));
                _ = WRITTEN.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }
    while WRITTEN.load(Ordering::Relaxed) < 100 {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        rasp_write::block_within(Duration::from_millis(200)).is_none(),
        "the threads do not keep the lock taken"
    );
    rasp_crash::stop_working();
    let written = rasp_write::block_within(Duration::from_secs(5));
    assert!(written.is_some(), "the threads did not stop");
}
