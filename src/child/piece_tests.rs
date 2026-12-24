use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use super::{MOST_LEFT_BEHIND, MOST_WAITING, pieces, pieces_as_they_are_read};

const PIECES: usize = 1000;

struct Program {
    said: Arc<AtomicUsize>,
}

impl Read for Program {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.said.fetch_add(1, Ordering::SeqCst) >= PIECES {
            return Ok(0);
        }
        buffer.fill(b'x');
        Ok(buffer.len())
    }
}

#[test]
fn a_program_is_read_no_further_than_rasp_keeps_up() {
    let said = Arc::new(AtomicUsize::new(0));
    let waiting = pieces_as_they_are_read(Some(Program {
        said: Arc::clone(&said),
    }));
    thread::sleep(Duration::from_millis(100));
    for received in 0..PIECES {
        let ahead = said.load(Ordering::SeqCst).saturating_sub(received);
        assert!(ahead <= MOST_WAITING + 2, "{ahead} pieces wait");
        assert!(ahead < MOST_LEFT_BEHIND, "{ahead} pieces wait");
        assert!(!waiting.recv().unwrap().is_empty());
    }
    assert!(waiting.recv().is_err());
}

#[test]
fn complaints_never_hold_a_program_up() {
    let said = Arc::new(AtomicUsize::new(0));
    let waiting = pieces(Some(Program {
        said: Arc::clone(&said),
    }));
    while said.load(Ordering::SeqCst) <= PIECES {
        thread::yield_now();
    }
    assert_eq!(waiting.iter().count(), PIECES);
}
