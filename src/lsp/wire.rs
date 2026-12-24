use std::io::{self, BufRead, BufReader, BufWriter};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, bounded, unbounded};
use lsp_server::{Connection, Message};

const LISTENING: Duration = Duration::from_secs(10);

pub(super) struct Wires {
    reader: JoinHandle<io::Result<()>>,
    written: Receiver<io::Result<()>>,
}

pub(super) fn connect() -> (Connection, Wires) {
    let (arrived, receiver) = bounded(0);
    let (sender, leaving) = unbounded::<Message>();
    let reader = thread::spawn(move || {
        let mut input = BufReader::new(io::stdin());
        while let Some(message) = next(&mut input)? {
            let is_last = matches!(&message, Message::Notification(note) if note.method == "exit");
            if arrived.send(message).is_err() || is_last {
                break;
            }
        }
        Ok(())
    });
    let (ended, written) = bounded(1);
    drop(thread::spawn(move || {
        let mut output = BufWriter::new(io::stdout());
        let result = leaving
            .into_iter()
            .try_for_each(|message| message.write(&mut output));
        drop(ended.send(result));
    }));
    (Connection { sender, receiver }, Wires { reader, written })
}

impl Wires {
    pub(super) fn join(self) -> io::Result<()> {
        let written = self.written.recv_timeout(LISTENING);
        let unread = |_| io::Error::other("the editor does not read the last messages");
        written.map_err(unread)?.or_else(|error| {
            if error.kind() == io::ErrorKind::BrokenPipe {
                Ok(())
            } else {
                Err(error)
            }
        })?;
        let broken = |_| io::Error::other("a thread ended early");
        self.reader.join().map_err(broken)?
    }
}

fn next(input: &mut impl BufRead) -> io::Result<Option<Message>> {
    let mut frame = Vec::new();
    let mut size = 0;
    loop {
        let start = frame.len();
        if input.read_until(b'\n', &mut frame)? == 0 {
            break;
        }
        let line = frame.get(start..).unwrap_or_default();
        if line == b"\r\n" {
            break;
        }
        size = length(line).unwrap_or(size);
    }
    let head = frame.len();
    let mut body = io::Read::take(&mut *input, size);
    let arrived = io::Read::read_to_end(&mut body, &mut frame)?;
    if arrived as u64 != size {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if let Some(body) = frame.get_mut(head..) {
        mend(body);
    }
    Message::read(&mut frame.as_slice())
}

fn length(line: &[u8]) -> Option<u64> {
    let (name, value) = std::str::from_utf8(line).ok()?.split_once(':')?;
    name.eq_ignore_ascii_case("content-length")
        .then(|| value.trim().parse().ok())
        .flatten()
}

fn mend(body: &mut [u8]) {
    let mut at = 0;
    while let Some(found) = body
        .get(at..)
        .and_then(|rest| memchr::memchr(b'\\', rest))
        .map(|offset| at + offset)
    {
        at = match unit(body, found) {
            None => found + 2,
            Some(0xD800..=0xDBFF) if matches!(unit(body, found + 6), Some(0xDC00..=0xDFFF)) => {
                found + 12
            }
            Some(0xD800..=0xDFFF) => {
                if let Some(digits) = body.get_mut(found + 2..found + 6) {
                    digits.copy_from_slice(b"fffd");
                }
                found + 6
            }
            Some(_) => found + 6,
        };
    }
}

fn unit(body: &[u8], at: usize) -> Option<u16> {
    let digits = body.get(at..at + 6)?.strip_prefix(b"\\u")?;
    u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::mend;

    fn mended(text: &str) -> String {
        let mut body = text.as_bytes().to_vec();
        mend(&mut body);
        String::from_utf8(body).unwrap()
    }

    #[test]
    fn half_a_character_becomes_a_replacement_character() {
        for (text, expected) in [
            (r#""a\ud83d""#, r#""a\ufffd""#),
            (r#""\ude00b""#, r#""\ufffdb""#),
            (r#""\ud83d\ud83d\ude00""#, r#""\ufffd\ud83d\ude00""#),
            (r#""\ud83d\n""#, r#""\ufffd\n""#),
            (r#""\\ud83d \u00e9 \ud8""#, r#""\\ud83d \u00e9 \ud8""#),
            (r"\", r"\"),
        ] {
            assert_eq!(mended(text), expected);
        }
    }
}
