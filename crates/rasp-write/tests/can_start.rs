#![cfg(target_os = "linux")]

use std::os::unix::fs::MetadataExt as _;

fn running() -> u64 {
    std::fs::metadata("/proc/self/task").unwrap().nlink()
}

#[test]
fn the_threads_of_the_question_are_gone_once_it_is_answered() {
    let before = running();
    for _ in 0..100 {
        rasp_write::can_start(8).unwrap();
        assert_eq!(running(), before);
    }
}
