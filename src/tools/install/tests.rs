use std::fs::File;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

use super::{Client, Source, blocks, hold};
use crate::output::hex;
use crate::schema::fetch::{Timeouts, download_agent};

const BACKOFF: &[Duration] = &[Duration::from_millis(10), Duration::from_millis(30)];

const IMPATIENT: Timeouts = Timeouts {
    connect: Duration::from_millis(500),
    response: Duration::from_secs(2),
    stall: Duration::from_millis(500),
    total: Duration::from_secs(10),
    backoff: BACKOFF,
};

const PATIENT: Timeouts = Timeouts {
    connect: Duration::from_mins(2),
    response: Duration::from_mins(2),
    stall: Duration::from_mins(2),
    total: Duration::from_mins(5),
    backoff: BACKOFF,
};

const SIZE: u64 = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Part,
    Cut(usize),
    Whole,
    Unsized,
    Moved(usize),
    Status(&'static str),
    Hang,
}

type Asked = Arc<Mutex<Vec<(String, Option<(usize, usize)>)>>>;

struct Server {
    url: String,
    asked: Asked,
}

impl Server {
    fn count(&self, wanted: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|(path, _)| path == wanted).count()
    }
}

fn request(stream: &mut TcpStream) -> Option<(String, Option<(usize, usize)>)> {
    let mut seen = Vec::new();
    let mut byte = [0];
    while !seen.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        seen.push(byte[0]);
    }
    let text = String::from_utf8(seen).ok()?.to_ascii_lowercase();
    let path = text.split(' ').nth(1)?.to_owned();
    let range = text
        .lines()
        .find_map(|line| line.strip_prefix("range: bytes="))
        .and_then(|range| range.split_once('-'))
        .and_then(|(from, to)| Some((from.parse().ok()?, to.parse().ok()?)));
    Some((path, range))
}

fn answer(stream: &mut TcpStream, data: &[u8], range: Option<(usize, usize)>, reply: Reply) {
    let (from, to) = range.unwrap_or((0, data.len() - 1));
    let to = to.min(data.len() - 1);
    let part = data.get(from..=to).unwrap_or_default();
    let head = |status: &str, length: usize| {
        format!("HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {length}\r\n")
    };
    let partial = format!(
        "{}content-range: bytes {from}-{to}/{}\r\n\r\n",
        head("206 Partial Content", part.len()),
        data.len()
    );
    let (head, body) = match reply {
        Reply::Part => (partial, part),
        Reply::Unsized => (partial.replace(&format!("/{}\r", data.len()), "/*\r"), part),
        Reply::Cut(at) => (partial, &part[..at.min(part.len())]),
        Reply::Whole => (format!("{}\r\n", head("200 OK", data.len())), data),
        Reply::Moved(times) => (
            format!("{}location: /moved/{times}\r\n\r\n", head("302 Found", 0)),
            &data[..0],
        ),
        Reply::Status(status) => (format!("{}\r\n", head(status, 0)), &data[..0]),
        Reply::Hang => {
            std::thread::sleep(Duration::from_mins(10));
            return;
        }
    };
    drop(stream.write_all(head.as_bytes()));
    drop(stream.write_all(body));
}

fn serve(
    data: Vec<u8>,
    reply: impl Fn(usize, &str, Option<(usize, usize)>) -> Reply + Send + Sync + 'static,
) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/tool", listener.local_addr().unwrap());
    let asked = Asked::default();
    let (data, reply, log) = (Arc::new(data), Arc::new(reply), Arc::clone(&asked));
    drop(std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (data, reply, log) = (Arc::clone(&data), Arc::clone(&reply), Arc::clone(&log));
            drop(std::thread::spawn(move || {
                let Some((path, range)) = request(&mut stream) else {
                    return;
                };
                let number = {
                    let mut log = log.lock().unwrap();
                    log.push((path.clone(), range));
                    log.len()
                };
                answer(&mut stream, &data, range, reply(number, &path, range));
            }));
        }
    }));
    Server { url, asked }
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length)
        .map(|at| u8::try_from(at * 31 % 251).unwrap())
        .collect()
}

fn client(timeouts: &'static Timeouts) -> Client {
    Client {
        block: SIZE,
        ..Client::new(download_agent(timeouts), timeouts)
    }
}

struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn part(&self) -> PathBuf {
        self.0.path().join(".tool.part")
    }

    fn fetch(&self, server: &Server, wanted: &[u8], spans: &[(u64, u64)]) -> anyhow::Result<()> {
        let mut download = client(&PATIENT).fetch(
            &Source {
                what: "tool 1.0",
                url: &server.url,
                sha256: &hex(&Sha256::digest(wanted)),
                spans,
            },
            &self.part(),
        )?;
        let mut got = Vec::new();
        _ = std::io::copy(&mut download.file, &mut got)?;
        anyhow::ensure!(got == wanted, "the file has the wrong bytes");
        anyhow::ensure!(!self.part().with_extension("blocks").exists());
        Ok(())
    }
}

fn ranges(server: &Server) -> Vec<(usize, usize)> {
    let mut ranges: Vec<_> = server
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(_, range)| *range)
        .collect();
    ranges.sort_unstable();
    ranges
}

#[test]
fn a_file_arrives_in_parts_whatever_its_size() {
    for length in [1, 999, 1000, 1001, 20_500] {
        let data = bytes(length);
        let server = serve(data.clone(), |_, _, _| Reply::Part);
        Folder::new().fetch(&server, &data, &[]).unwrap();
        let expected: Vec<_> = (0..length.div_ceil(1000))
            .map(|at| (at * 1000, at * 1000 + 999))
            .map(|(from, to)| (from, if from == 0 { to } else { to.min(length - 1) }))
            .collect();
        assert_eq!(ranges(&server), expected, "{length}");
    }
}

#[test]
fn broken_connections_go_on_from_the_byte_they_reached() {
    let data = bytes(300_000);
    let server = serve(data.clone(), |number, _, _| {
        if number % 3 == 0 {
            Reply::Cut(400)
        } else {
            Reply::Part
        }
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
    assert!(
        ranges(&server).iter().any(|(from, _)| from % 1000 == 400),
        "no request started in the middle of a block"
    );
}

#[test]
fn a_stopped_download_asks_only_for_the_missing_blocks() {
    let data = bytes(5000);
    let folder = Folder::new();
    let broken = serve(data.clone(), |_, _, range| {
        if range.is_some_and(|(from, _)| from >= 3000) {
            Reply::Status("503 Service Unavailable")
        } else {
            Reply::Part
        }
    });
    let error = folder.fetch(&broken, &data, &[]).unwrap_err();
    assert!(
        format!("{error:#}").contains("after 3 attempts"),
        "{error:#}"
    );
    let saved = std::fs::read_to_string(folder.part().with_extension("blocks")).unwrap();
    assert!(saved.lines().count() > 1, "{saved}");
    let missing = 5 - (saved.lines().count() - 1);
    let server = serve(data.clone(), |_, _, _| Reply::Part);
    folder.fetch(&server, &data, &[]).unwrap();
    assert_eq!(ranges(&server).len(), missing);
}

#[test]
fn damaged_leftovers_are_downloaded_again() {
    let data = bytes(3000);
    let digest = hex(&Sha256::digest(&data));
    for (part, blocks) in [
        (vec![0; 3000], format!("{digest} 3000 1000\n0\n2\n")),
        (vec![0; 3000], format!("{digest} 3000 1000\n0\n1\n2\n")),
        (vec![0; 2000], format!("{digest} 3000 1000\n0\n1\n2\n")),
        (vec![0; 3000], format!("{digest} 3000 77\n0\n1\n2\n")),
        (vec![0; 3000], "another 3000 1000\n0\n1\n2\n".to_owned()),
        (vec![0; 3000], "\u{0}\u{0}".to_owned()),
        (vec![0; 3000], String::new()),
    ] {
        let folder = Folder::new();
        std::fs::write(folder.part(), part).unwrap();
        std::fs::write(folder.part().with_extension("blocks"), &blocks).unwrap();
        let server = serve(data.clone(), |_, _, _| Reply::Part);
        folder.fetch(&server, &data, &[]).unwrap();
    }
}

#[test]
fn wrong_bytes_are_an_error_and_leave_nothing_behind() {
    let folder = Folder::new();
    let server = serve(bytes(3000), |_, _, _| Reply::Part);
    let error = folder
        .fetch(&server, b"other bytes", &[])
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("checksum mismatch for "), "{error}");
    assert_eq!(std::fs::read_dir(folder.0.path()).unwrap().count(), 0);
    assert_eq!(ranges(&server).len(), 3);
}

#[test]
fn a_server_without_ranges_sends_the_whole_file() {
    let data = bytes(200_000);
    let spans = [(10, 70_000), (70_001, 70_002), (131_000, 200_000)];
    let wanted: Vec<u8> = [&data[10..70_000], &data[70_001..70_002], &data[131_000..]].concat();
    for (spans, wanted) in [(&[][..], &data), (&spans[..], &wanted)] {
        let server = serve(data.clone(), |number, _, _| match number {
            1 => Reply::Status("502 Bad Gateway"),
            _ => Reply::Whole,
        });
        Folder::new().fetch(&server, wanted, spans).unwrap();
        assert_eq!(server.asked.lock().unwrap().len(), 2);
    }
}

#[test]
fn a_part_without_the_size_of_the_file_is_not_the_file() {
    let data = bytes(5000);
    let server = serve(data.clone(), |_, _, range| match range {
        Some(_) => Reply::Unsized,
        None => Reply::Whole,
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
}

#[test]
fn only_the_wanted_spans_are_downloaded() {
    let data = bytes(9000);
    let spans = [(10, 20), (1500, 4000), (8999, 9000)];
    let wanted: Vec<u8> = [&data[10..20], &data[1500..4000], &data[8999..]].concat();
    let server = serve(data, |_, _, _| Reply::Part);
    Folder::new().fetch(&server, &wanted, &spans).unwrap();
    assert_eq!(
        ranges(&server),
        [
            (10, 19),
            (1500, 2499),
            (2500, 3499),
            (3500, 3999),
            (8999, 8999)
        ]
    );
}

fn count(asked: &Mutex<Vec<usize>>, address: Option<usize>) -> (usize, usize) {
    let mut asked = asked.lock().unwrap();
    let at = address.unwrap_or(asked.len());
    if address.is_none() {
        asked.push(0);
    } else {
        asked[at] += 1;
    }
    (at, asked[at])
}

#[test]
fn an_expired_redirect_is_resolved_again() {
    let data = bytes(30_000);
    let asked: Mutex<Vec<usize>> = Mutex::default();
    let server = serve(data.clone(), move |_, path, _| {
        let address = path.strip_prefix("/moved/").map(|at| at.parse().unwrap());
        match count(&asked, address) {
            (at, 0) => Reply::Moved(at),
            (_, 1..=4) => Reply::Part,
            _ => Reply::Status("403 Forbidden"),
        }
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
    let first = server.count("/tool");
    assert!((8..30).contains(&first), "{first} requests for 30 blocks");
}

#[test]
fn a_missing_file_fails_at_once() {
    let server = serve(bytes(10), |_, _, _| Reply::Status("404 Not Found"));
    let error = Folder::new().fetch(&server, &[], &[]).unwrap_err();
    assert!(format!("{error:#}").contains("404"), "{error:#}");
    assert_eq!(server.asked.lock().unwrap().len(), 1);
}

#[test]
fn a_silent_server_is_asked_once_by_later_downloads() {
    let server = serve(bytes(10), |_, _, _| Reply::Hang);
    let client = client(&IMPATIENT);
    let folder = Folder::new();
    let fetch = || {
        client
            .fetch(
                &Source {
                    what: "tool 1.0",
                    url: &server.url,
                    sha256: "",
                    spans: &[],
                },
                &folder.part(),
            )
            .unwrap_err()
    };
    assert!(format!("{:#}", fetch()).contains("after 3 attempts"));
    assert!(fetch().to_string().ends_with("did not answer a moment ago"));
    while server.asked.lock().unwrap().len() < 3 {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(server.asked.lock().unwrap().len(), 3);
}

#[test]
fn blocks_cover_every_byte_once() {
    let plan = blocks(&[(5, 25), (30, 31)], 10);
    let shape: Vec<_> = plan
        .iter()
        .map(|block| (block.index, block.at, block.start, block.length))
        .collect();
    assert_eq!(shape, [(0, 0, 5, 10), (1, 10, 15, 10), (2, 20, 30, 1)]);
}

const LONG: Duration = Duration::from_secs(20);

#[test]
fn the_second_holder_waits_for_the_first() {
    for reason in ["", "the server is down"] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".tool.lock");
        let part = folder.path().join(".tool.part");
        let first = hold(&path, &part, "tool", LONG).unwrap();
        assert!(first.is_alone());
        let done = Arc::new(Mutex::new(false));
        let others: Vec<_> = (0..3)
            .map(|_| {
                let (path, part, seen) = (path.clone(), part.clone(), Arc::clone(&done));
                std::thread::spawn(move || {
                    let held = hold(&path, &part, "tool", LONG);
                    let held = held.map(|held| held.is_alone());
                    (
                        held.map_err(|error| error.to_string()),
                        *seen.lock().unwrap(),
                    )
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(200));
        *done.lock().unwrap() = true;
        first.fail(reason);
        drop(first);
        let expected = if reason.is_empty() {
            Ok(true)
        } else {
            Err(reason.to_owned())
        };
        for other in others {
            assert_eq!(other.join().unwrap(), (expected.clone(), true));
        }
        let later = hold(&path, &part, "tool", LONG).unwrap();
        assert!(later.is_alone(), "an old failure does not stop a new run");
    }
}

#[test]
fn a_wait_does_not_bring_back_an_old_failure() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(".tool.lock");
    let part = folder.path().join(".tool.part");
    let first = hold(&path, &part, "tool", LONG).unwrap();
    first.fail("the server is down");
    drop(first);
    let busy = File::open(&path).unwrap();
    busy.lock().unwrap();
    let waiting = std::thread::spawn(move || {
        hold(&path, &part, "tool", LONG)
            .map(|held| held.is_alone())
            .map_err(|error| error.to_string())
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(!waiting.is_finished());
    drop(busy);
    assert_eq!(waiting.join().unwrap(), Ok(true));
}

#[test]
fn a_holder_that_makes_no_progress_is_not_waited_for() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(".tool.lock");
    let part = folder.path().join(".tool.part");
    let _first = hold(&path, &part, "tool", LONG).unwrap();
    let second = hold(&path, &part, "tool", Duration::from_millis(100)).unwrap();
    assert!(!second.is_alone());
}

#[test]
fn a_broken_node_behind_a_redirect_is_left() {
    let data = bytes(20_000);
    let addresses = AtomicUsize::new(0);
    let server = serve(data.clone(), move |number, path, _| {
        if path == "/tool" {
            Reply::Moved(addresses.fetch_add(1, Ordering::Relaxed))
        } else if path == "/moved/0" && number > 2 {
            Reply::Status("503 Service Unavailable")
        } else {
            Reply::Part
        }
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
}

#[test]
fn one_answer_with_the_whole_file_does_not_end_the_download() {
    let data = bytes(20_000);
    let server = serve(data.clone(), |number, _, _| match number {
        7 => Reply::Whole,
        _ => Reply::Part,
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
}

#[test]
fn leftovers_do_not_break_a_server_that_sends_no_parts() {
    let data = bytes(5000);
    let digest = hex(&Sha256::digest(&data));
    for total in [5000, 4000, 9000] {
        for done in ["", "0\n"] {
            for parts in [false, true] {
                let folder = Folder::new();
                let mut part = data.clone();
                part.resize(total, 0);
                std::fs::write(folder.part(), part).unwrap();
                std::fs::write(
                    folder.part().with_extension("blocks"),
                    format!("{digest} {total} {SIZE}\n{done}"),
                )
                .unwrap();
                let server = serve(data.clone(), move |_, _, range| match range {
                    Some((from, _)) if parts && from >= 5000 => {
                        Reply::Status("416 Range Not Satisfiable")
                    }
                    Some(_) if parts => Reply::Part,
                    _ => Reply::Whole,
                });
                folder
                    .fetch(&server, &data, &[])
                    .unwrap_or_else(|error| panic!("{total} {done:?} {parts}: {error:#}"));
            }
        }
    }
}

#[test]
fn a_server_that_stops_sending_parts_sends_the_whole_file() {
    let data = bytes(20_000);
    let server = serve(data.clone(), |number, _, _| match number {
        1..=3 => Reply::Part,
        _ => Reply::Whole,
    });
    Folder::new().fetch(&server, &data, &[]).unwrap();
}

#[test]
fn a_busy_server_does_not_cost_the_finished_blocks() {
    let data = bytes(5000);
    let folder = Folder::new();
    let server = serve(data.clone(), |_, _, range| match range {
        Some((0..3000, _)) => Reply::Part,
        _ => Reply::Status("429 Too Many Requests"),
    });
    drop(folder.fetch(&server, &data, &[]).unwrap_err());
    assert!(folder.part().with_extension("blocks").exists());
}

#[test]
fn downloads_that_share_a_folder_without_a_lock_never_give_wrong_bytes() {
    let data = bytes(40_000);
    let folder = Folder::new();
    for parts in [true, false] {
        let server = serve(
            data.clone(),
            move |_, _, _| {
                if parts { Reply::Part } else { Reply::Whole }
            },
        );
        for _ in 0..10 {
            let finished = AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    drop(scope.spawn(|| match folder.fetch(&server, &data, &[]) {
                        Ok(()) => _ = finished.fetch_add(1, Ordering::Relaxed),
                        Err(error) => {
                            let error = format!("{error:#}");
                            assert!(!error.contains("wrong bytes"), "{error}");
                        }
                    }));
                }
            });
            assert!(parts || finished.into_inner() == 4);
        }
    }
}

#[test]
fn only_old_folders_of_rasp_itself_are_removed() {
    const NAMES: [&str; 3] = [".rasp-install-a1b2c3.tmp", ".notes.tmp", "b-1.0"];
    let home = tempfile::tempdir().unwrap();
    for name in NAMES {
        std::fs::create_dir_all(home.path().join(name)).unwrap();
        std::fs::write(home.path().join(name).join("download"), "x").unwrap();
    }
    let left = || NAMES.map(|name| home.path().join(name).exists());
    super::remove_leftovers(home.path(), Duration::from_hours(1));
    assert_eq!(left(), [true; 3]);
    std::thread::sleep(Duration::from_millis(50));
    super::remove_leftovers(home.path(), Duration::from_millis(10));
    assert_eq!(left(), [false, true, true]);
}
