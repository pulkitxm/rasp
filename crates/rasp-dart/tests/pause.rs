use std::time::Duration;

use rasp_dart::{Error, Options, format};
use rasp_write::watched_time;

#[test]
fn a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit() {
    let limit = Duration::from_secs(1);
    let options = Options {
        deadline: Some(watched_time() + limit),
        ..Options::default()
    };
    let source = "var  a = 1;\n".repeat(2_000);
    let run = || format(&source, &options);
    std::thread::sleep(limit * 2);
    assert_eq!(run().unwrap(), "var a = 1;\n".repeat(2_000));
    let end = loop {
        if let Err(error) = run() {
            break error;
        }
    };
    assert!(matches!(end, Error::TimedOut), "{end}");
}
