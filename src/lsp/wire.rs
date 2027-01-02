use std::io::{self, BufRead, BufWriter};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, bounded, unbounded};
use lsp_server::{Connection, Message, Notification, Request};
use serde_json::Value;

const LISTENING: Duration = Duration::from_secs(10);

pub(super) struct Wires {
    reader: JoinHandle<io::Result<()>>,
    written: Receiver<io::Result<()>>,
}

pub(super) fn connect() -> io::Result<(Connection, Wires)> {
    let (arrived, receiver) = bounded(0);
    let (sender, leaving) = unbounded::<Message>();
    let read = move || {
        let mut input = io::stdin().lock();
        while let Some(message) = next(&mut input)? {
            let is_last = matches!(&message, Message::Notification(note) if note.method == "exit");
            if arrived.send(message).is_err() || is_last {
                break;
            }
        }
        Ok(())
    };
    let (ended, written) = bounded(1);
    let write = move || {
        let mut output = BufWriter::new(io::stdout());
        let result = leaving
            .into_iter()
            .try_for_each(|message| message.write(&mut output));
        drop(ended.send(result));
    };
    let writer = thread::Builder::new().spawn(write);
    drop(writer.map_err(|error| refused(&error))?);
    let reader = thread::Builder::new().spawn(read);
    let reader = reader.map_err(|error| refused(&error))?;
    Ok((Connection { sender, receiver }, Wires { reader, written }))
}

fn refused(error: &io::Error) -> io::Error {
    io::Error::other(format!(
        "cannot start the threads that talk to the editor: {error}"
    ))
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
    loop {
        let (frame, head, was_mended) = framed(input)?;
        let body = frame.get(head..).unwrap_or_default();
        return match Message::read(&mut frame.as_slice()) {
            Ok(message) => Ok(message.map(|message| match message {
                Message::Notification(note) if was_mended => {
                    Message::Notification(without_halves(note))
                }
                other => other,
            })),
            Err(error) => match object(body) {
                Some(message) => match with_a_name(&message) {
                    Some(message) => Ok(Some(message)),
                    None => continue,
                },
                None => Err(error),
            },
        };
    }
}

fn object(body: &[u8]) -> Option<Value> {
    serde_json::from_slice(body).ok().filter(Value::is_object)
}

fn with_a_name(message: &Value) -> Option<Message> {
    let method = message.get("method")?.to_string();
    let params = message.get("params").cloned().unwrap_or_default();
    let id = message.get("id").cloned().map(serde_json::from_value);
    Some(match id {
        Some(Ok(id)) => Message::Request(Request { id, method, params }),
        _ => Message::Notification(Notification { method, params }),
    })
}

fn framed(input: &mut impl BufRead) -> io::Result<(Vec<u8>, usize, bool)> {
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
        if !line.ends_with(b"\r\n") {
            let head = frame.len();
            return Ok((frame, head, false));
        }
        size = length(line).unwrap_or(size);
    }
    let head = frame.len();
    let mut body = io::Read::take(&mut *input, size);
    let arrived = io::Read::read_to_end(&mut body, &mut frame)?;
    if arrived as u64 != size {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let was_mended = frame.get_mut(head..).is_some_and(mend);
    Ok((frame, head, was_mended))
}

fn without_halves(mut note: Notification) -> Notification {
    if note.method == "textDocument/didChange"
        && let Some(changes) = note.params.get_mut("contentChanges")
        && let Some(list) = changes.as_array()
        && list
            .iter()
            .any(|change| change.get("range").is_some_and(Value::is_object))
    {
        *changes = Value::from("half a character");
    }
    note
}

fn length(line: &[u8]) -> Option<u64> {
    let (name, value) = std::str::from_utf8(line).ok()?.split_once(':')?;
    name.eq_ignore_ascii_case("content-length")
        .then(|| value.trim().parse().ok())
        .flatten()
}

fn mend(body: &mut [u8]) -> bool {
    let mut at = 0;
    let mut was_mended = false;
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
                    was_mended = true;
                }
                found + 6
            }
            Some(_) => found + 6,
        };
    }
    was_mended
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
        let was_mended = mend(&mut body);
        assert_eq!(was_mended, body != text.as_bytes(), "{text}");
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
