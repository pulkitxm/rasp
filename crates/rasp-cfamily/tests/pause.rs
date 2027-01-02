use std::time::Duration;

use rasp_cfamily::budget::{Limits, Spent, is_late, spent, start};

#[test]
fn a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit() {
    let limit = Duration::from_secs(1);
    start(Limits {
        time: Some(limit),
        ..Limits::default()
    });
    std::thread::sleep(limit * 2);
    assert!(!is_late());
    while !is_late() {
        std::hint::spin_loop();
    }
    assert_eq!(spent(), Some(Spent::Time(limit)));
}
