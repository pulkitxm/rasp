use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use nix::sys::socket::{
    AddressFamily, Backlog, SockFlag, SockType, UnixAddr, bind, listen, socket,
};

use super::{Line, connect, receive, send};

const SOON: Duration = Duration::from_secs(5);

#[test]
fn a_full_queue_does_not_block() {
    use std::os::fd::AsRawFd as _;

    let dir = tempfile::tempdir_in("/tmp").unwrap();
    let path = dir.path().join("s");
    assert!(matches!(connect(&path), Line::Dead));
    let listener = socket(
        AddressFamily::Unix,
        SockType::Stream,
        SockFlag::empty(),
        None,
    )
    .unwrap();
    bind(listener.as_raw_fd(), &UnixAddr::new(&path).unwrap()).unwrap();
    listen(&listener, Backlog::new(1).unwrap()).unwrap();
    let begun = Instant::now();
    let lines: Vec<Line> = (0..20).map(|_| connect(&path)).collect();
    assert!(matches!(lines.first(), Some(Line::Open(_))));
    assert!(!matches!(lines.last(), Some(Line::Open(_))));
    assert!(begun.elapsed() < SOON);
}

#[test]
fn a_talker_that_never_ends_its_line_is_left() {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let talker = std::thread::spawn(move || {
        while theirs.write_all(b" ").is_ok() {
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let begun = Instant::now();
    drop(receive::<u8>(&ours, Duration::from_millis(100)).unwrap_err());
    assert!(begun.elapsed() < SOON);
    drop(ours);
    talker.join().unwrap();
}

#[test]
fn an_answer_is_read_after_the_other_side_has_closed() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    send(&theirs, &7_u8).unwrap();
    drop(theirs);
    assert_eq!(receive::<u8>(&ours, SOON).unwrap(), 7);
}
