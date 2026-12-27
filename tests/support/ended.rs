use std::time::{Duration, Instant};

pub(crate) fn ends(pid: &str, any_of: &[&str]) -> bool {
    let asked = Instant::now();
    while crate::running::runs(pid, any_of) {
        if asked.elapsed() > Duration::from_secs(30) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}
