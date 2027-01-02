#![cfg(unix)]

use std::io::{BufRead as _, BufReader, Read as _, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

const WAITS: &str =
    "rasp: waiting for text on stdin; name a folder, such as `.`, to search its files\n";

fn grep(stdin: impl Into<Stdio>, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["grep", "needle"])
        .args(args)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn says_that_it_waits_and_reads(stdin: impl Into<Stdio>, mut writer: impl Write) {
    let mut child = grep(stdin, &[]);
    let mut said = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    _ = said.read_line(&mut line).unwrap();
    assert_eq!(line, WAITS);
    writer.write_all(b"a needle that comes late\n").unwrap();
    drop(writer);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.stdout, b"a needle that comes late\n");
    assert_eq!(output.status.code(), Some(0));
    let mut rest = String::new();
    _ = said.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "", "it says so once");
}

#[test]
fn a_silent_socket_is_named_and_then_read() {
    let (writer, reader) = UnixStream::pair().unwrap();
    says_that_it_waits_and_reads(OwnedFd::from(reader), writer);
}

#[test]
fn a_silent_pipe_is_named_and_then_read() {
    let (reader, writer) = std::io::pipe().unwrap();
    says_that_it_waits_and_reads(reader, writer);
}

#[test]
fn text_that_comes_at_once_is_read_without_a_word() {
    for args in [&[][..], &["-"]] {
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(b"a needle at once\n").unwrap();
        drop(writer);
        let output = grep(OwnedFd::from(reader), args)
            .wait_with_output()
            .unwrap();
        assert_eq!(output.stdout, b"a needle at once\n", "{args:?}");
        assert_eq!(output.stderr, b"", "{args:?}");
    }
}
