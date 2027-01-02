use std::io::{BufRead as _, BufReader, Read};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

use super::{Finished, GRACE, Outcome, Waiting, cannot_talk, pause};
use crate::process_tree::ProcessTree;

const PIECE: usize = 64 * 1024;
const LARGEST_PIPE: usize = 1024 * 1024;
const LOOKS: u32 = 20;
const MOST_WAITING: usize = 8;
const MOST_COMPLAINTS: usize = 16 * 1024;
const MOST_LEFT_BEHIND: usize = LARGEST_PIPE.div_ceil(PIECE) + MOST_WAITING + 8;

pub(super) fn to(
    child: &mut ProcessTree,
    mark: &[u8],
    limit: Duration,
) -> std::io::Result<Outcome> {
    let mut started = Waiting::new();
    let said = pieces_as_they_are_read(child.take_stdout())?;
    let complained = first_pieces(child.take_stderr())?;
    let mut heard = Heard::new(mark);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(match rest(&said, &mut heard) {
                Some(answer) => Outcome::Answered(answer),
                None => Outcome::Ended(Finished {
                    status,
                    stdout: heard.stdout,
                    stderr: last_words(&complained),
                }),
            });
        }
        let wait = pause(started.elapsed());
        let before = Instant::now();
        match said.recv_timeout(wait) {
            Ok(piece) => {
                if let Some(answer) = heard.hear(piece) {
                    end_by_itself(child, &said)?;
                    return Ok(Outcome::Answered(answer));
                }
            }
            Err(RecvTimeoutError::Disconnected) => thread::sleep(wait),
            Err(RecvTimeoutError::Timeout) => {}
        }
        started.slept(before.elapsed().saturating_sub(wait));
        if started.elapsed() >= limit && child.try_wait()?.is_none() {
            child.kill();
            return Ok(Outcome::TimedOut);
        }
    }
}

struct Heard<'mark> {
    mark: &'mark [u8],
    stdout: Vec<u8>,
    marks: Vec<usize>,
}

impl<'mark> Heard<'mark> {
    const fn new(mark: &'mark [u8]) -> Self {
        Self {
            mark,
            stdout: Vec::new(),
            marks: Vec::new(),
        }
    }

    fn hear(&mut self, piece: Vec<u8>) -> Option<Vec<u8>> {
        let new = (self.stdout.len() + 1).saturating_sub(self.mark.len());
        self.stdout.extend(piece);
        let unread = self.stdout.get(new..).unwrap_or_default();
        self.marks
            .extend(memchr::memmem::find_iter(unread, self.mark).map(|at| new + at));
        let [begin, end, ..] = self.marks[..] else {
            return None;
        };
        let answer = self.stdout.get(begin + self.mark.len()..end);
        Some(answer.unwrap_or_default().to_vec())
    }
}

fn rest(said: &Receiver<Vec<u8>>, heard: &mut Heard<'_>) -> Option<Vec<u8>> {
    let mut looks = LOOKS;
    for _ in 0..MOST_LEFT_BEHIND {
        let answer = heard.hear(before_silence(said, &mut looks)?);
        if answer.is_some() {
            return answer;
        }
    }
    None
}

fn last_words(complained: &Receiver<Vec<u8>>) -> Vec<u8> {
    let ended = Instant::now();
    let mut looks = LOOKS;
    let mut words = Vec::new();
    let mut taken = 0;
    while (taken < MOST_LEFT_BEHIND || ended.elapsed() < GRACE)
        && let Some(piece) = before_silence(complained, &mut looks)
    {
        words.extend(piece);
        taken += 1;
    }
    words
}

fn before_silence(pieces: &Receiver<Vec<u8>>, looks: &mut u32) -> Option<Vec<u8>> {
    while *looks > 0 {
        match pieces.recv_timeout(GRACE / LOOKS) {
            Ok(piece) => return Some(piece),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => *looks -= 1,
        }
    }
    None
}

fn end_by_itself(child: &mut ProcessTree, said: &Receiver<Vec<u8>>) -> std::io::Result<()> {
    let answered = Instant::now();
    while child.try_wait()?.is_none() {
        if answered.elapsed() >= GRACE {
            child.kill();
            break;
        }
        let wait = pause(answered.elapsed());
        if said.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
            thread::sleep(wait);
        }
    }
    Ok(())
}

fn first_pieces<R: Read + Send + 'static>(pipe: Option<R>) -> std::io::Result<Receiver<Vec<u8>>> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(MOST_COMPLAINTS);
    let mut kept = 0;
    hand_on(pipe, move |piece| {
        let piece = if kept < LARGEST_PIPE {
            piece
        } else {
            Vec::new()
        };
        kept += piece.len();
        !matches!(sender.try_send(piece), Err(TrySendError::Disconnected(_)))
    })?;
    Ok(receiver)
}

fn pieces_as_they_are_read<R: Read + Send + 'static>(
    pipe: Option<R>,
) -> std::io::Result<Receiver<Vec<u8>>> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(MOST_WAITING);
    hand_on(pipe, move |piece| sender.send(piece).is_ok())?;
    Ok(receiver)
}

fn hand_on<R: Read + Send + 'static>(
    pipe: Option<R>,
    mut hand: impl FnMut(Vec<u8>) -> bool + Send + 'static,
) -> std::io::Result<()> {
    let work = move || {
        let Some(mut pipe) = pipe.map(|pipe| BufReader::with_capacity(PIECE, pipe)) else {
            return;
        };
        while let Ok(piece) = pipe.fill_buf().map(<[u8]>::to_vec) {
            let length = piece.len();
            if length == 0 || !hand(piece) {
                return;
            }
            pipe.consume(length);
        }
    };
    let thread = thread::Builder::new().spawn(work);
    thread.map(drop).map_err(|error| cannot_talk(&error))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::io::Read;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::{
        GRACE, Heard, LARGEST_PIPE, LOOKS, MOST_COMPLAINTS, MOST_LEFT_BEHIND, MOST_WAITING, PIECE,
        first_pieces, last_words, pieces_as_they_are_read, rest,
    };

    struct Program {
        pause: Duration,
        lines: VecDeque<Vec<u8>>,
        said: Arc<AtomicUsize>,
    }

    impl Read for Program {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let Some(line) = self.lines.pop_front() else {
                return Ok(0);
            };
            thread::sleep(self.pause);
            buffer[..line.len()].copy_from_slice(&line);
            _ = self.said.fetch_add(1, Ordering::SeqCst);
            Ok(line.len())
        }
    }

    fn program(lines: usize, last: &[u8], pause: Duration) -> (Program, Arc<AtomicUsize>) {
        let said = Arc::new(AtomicUsize::new(0));
        let lines = std::iter::repeat_n(b"noise".to_vec(), lines)
            .chain([last.to_vec()])
            .collect();
        let program = Program {
            pause,
            lines,
            said: Arc::clone(&said),
        };
        (program, said)
    }

    #[test]
    fn an_answer_is_heard_behind_all_that_was_said_before_it() {
        let (program, _) = program(MOST_LEFT_BEHIND - 1, b"<mark>7<mark>", Duration::ZERO);
        let said = pieces_as_they_are_read(Some(program)).unwrap();
        let mut heard = Heard::new(b"<mark>");
        assert_eq!(rest(&said, &mut heard), Some(b"7".to_vec()));
    }

    #[test]
    fn a_program_that_never_falls_silent_is_left() {
        let endless = || Some(std::io::repeat(b'x'));
        let said = pieces_as_they_are_read(endless()).unwrap();
        assert_eq!(rest(&said, &mut Heard::new(b"<mark>")), None);
        let complained = first_pieces(endless()).unwrap();
        assert_eq!(last_words(&complained).len(), LARGEST_PIPE);
    }

    #[test]
    fn a_program_that_speaks_now_and_then_is_left() {
        let seldom = GRACE / LOOKS * 5;
        let (program, said) = program(MOST_LEFT_BEHIND, b"end", seldom);
        let words = pieces_as_they_are_read(Some(program)).unwrap();
        assert_eq!(rest(&words, &mut Heard::new(b"<mark>")), None);
        assert!(said.load(Ordering::SeqCst) < MOST_LEFT_BEHIND);
    }

    #[test]
    fn what_was_said_before_the_end_fits_into_what_is_taken_after_it() {
        assert!(LARGEST_PIPE.div_ceil(PIECE) + MOST_WAITING + 1 < MOST_LEFT_BEHIND);
        let (program, said) = program(1000, b"end", Duration::ZERO);
        let waiting = pieces_as_they_are_read(Some(program)).unwrap();
        thread::sleep(Duration::from_millis(100));
        for received in 0..=1000 {
            let ahead = said.load(Ordering::SeqCst).saturating_sub(received);
            assert!(ahead <= MOST_WAITING + 2, "{ahead} pieces wait");
            assert_ne!(waiting.recv().unwrap(), b"");
        }
        _ = waiting.recv().unwrap_err();
    }

    #[test]
    fn complaints_nobody_takes_do_not_pile_up() {
        let pieces = MOST_COMPLAINTS + 100;
        let (program, said) = program(pieces, b"end", Duration::ZERO);
        let complained = first_pieces(Some(program)).unwrap();
        while said.load(Ordering::SeqCst) <= pieces {
            thread::yield_now();
        }
        let kept = complained.iter().count();
        assert!(kept <= MOST_COMPLAINTS + 1, "{kept} pieces kept");
    }
}
