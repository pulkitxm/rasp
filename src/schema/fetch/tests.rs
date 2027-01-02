use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(all(unix, not(target_vendor = "apple")))]
use super::pem;
use super::{Fetcher, Silent, Timeouts, download_agent, download_with};

const BACKOFF: &[Duration] = &[Duration::from_millis(10), Duration::from_millis(30)];

const IMPATIENT: Timeouts = Timeouts {
    connect: Duration::from_millis(300),
    response: Duration::from_millis(300),
    stall: Duration::from_millis(300),
    total: Duration::from_hours(1),
    backoff: BACKOFF,
};

const PATIENT: Timeouts = Timeouts {
    connect: Duration::from_mins(2),
    response: Duration::from_mins(2),
    stall: Duration::from_mins(2),
    total: Duration::from_mins(5),
    backoff: BACKOFF,
};

const THAT_IS_ALL: &[u8] = b"that is all\r\n\r\n";

const SILENCE: &str = "";
const PARTIAL: &str =
    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 100\r\n\r\nonly ten b";
const UNAVAILABLE: &str =
    "HTTP/1.1 503 Service Unavailable\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
const TOO_MANY: &str =
    "HTTP/1.1 429 Too Many Requests\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
const BAD_GATEWAY: &str =
    "HTTP/1.1 502 Bad Gateway\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
const SERVER_ERROR: &str =
    "HTTP/1.1 500 Internal Server Error\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
const NOT_FOUND: &str = "HTTP/1.1 404 Not Found\r\nconnection: close\r\ncontent-length: 0\r\n\r\n";
const TOOL: &str = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 10\r\n\r\ntool bytes";

fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    let mut seen = Vec::new();
    let mut chunk = [0_u8; 1024];
    while !seen.windows(4).any(|window| window == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => seen.extend_from_slice(&chunk[..read]),
        }
    }
    seen
}

struct Server {
    address: SocketAddr,
    url: String,
    thread: JoinHandle<usize>,
}

impl Server {
    fn asked(self) -> usize {
        let mut last = TcpStream::connect(self.address).unwrap();
        last.write_all(THAT_IS_ALL).unwrap();
        self.thread.join().unwrap()
    }
}

fn serve(replies: &'static [&'static str]) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let thread = std::thread::spawn(move || {
        let mut held = Vec::new();
        loop {
            let (mut stream, _) = listener.accept().unwrap();
            if read_request(&mut stream) == THAT_IS_ALL {
                return held.len();
            }
            let reply = replies.get(held.len()).copied().unwrap_or(NOT_FOUND);
            drop(stream.write_all(reply.as_bytes()));
            held.push(stream);
        }
    });
    Server {
        address,
        url: format!("http://{address}/tool.tar.gz"),
        thread,
    }
}

fn fetch(timeouts: &Timeouts, url: &str) -> anyhow::Result<Vec<u8>> {
    fetch_after(&Silent::default(), timeouts, url)
}

fn fetch_after(silent: &Silent, timeouts: &Timeouts, url: &str) -> anyhow::Result<Vec<u8>> {
    let agent = download_agent(timeouts);
    download_with(&agent, timeouts, silent, "shfmt 3.12.0", url, 1024)
}

#[test]
fn a_server_that_never_answers_is_left_after_three_attempts() {
    let server = serve(&[SILENCE, SILENCE, SILENCE]);
    let error = fetch(&IMPATIENT, &server.url).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.starts_with(&format!(
            "cannot download shfmt 3.12.0 from {} after 3 attempts: timeout",
            server.url
        )),
        "{message}"
    );
    assert_eq!(server.asked(), 3);
}

#[test]
fn a_host_that_did_not_answer_is_not_asked_again() {
    let silent = Silent::default();
    let server = serve(&[SILENCE, SILENCE, SILENCE, TOOL]);
    drop(fetch_after(&silent, &IMPATIENT, &server.url).unwrap_err());
    let error = fetch_after(&silent, &PATIENT, &server.url).unwrap_err();
    assert!(
        format!("{error:#}").ends_with("did not answer a moment ago"),
        "{error:#}"
    );
    assert_eq!(server.asked(), 3);
}

#[test]
fn a_second_silent_host_is_asked_only_once() {
    let silent = Silent::default();
    let first = serve(&[SILENCE, SILENCE, SILENCE]);
    let second = serve(&[SILENCE, TOOL]);
    drop(fetch_after(&silent, &IMPATIENT, &first.url).unwrap_err());
    drop(fetch_after(&silent, &IMPATIENT, &second.url).unwrap_err());
    assert_eq!(second.asked(), 1);
}

#[test]
fn a_host_that_answered_with_an_error_is_asked_again() {
    let silent = Silent::default();
    let server = serve(&[UNAVAILABLE, UNAVAILABLE, UNAVAILABLE, TOOL]);
    drop(fetch_after(&silent, &PATIENT, &server.url).unwrap_err());
    assert_eq!(
        fetch_after(&silent, &PATIENT, &server.url).unwrap(),
        b"tool bytes"
    );
    assert_eq!(server.asked(), 4);
}

#[test]
fn a_body_that_stops_arriving_is_abandoned() {
    let server = serve(&[PARTIAL, PARTIAL, PARTIAL]);
    let error = fetch(&IMPATIENT, &server.url).unwrap_err();
    assert!(
        format!("{error:#}").contains("after 3 attempts: timeout"),
        "{error:#}"
    );
    assert_eq!(server.asked(), 3);
}

#[test]
fn a_refused_connection_is_retried_then_reported() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/tool.tar.gz", listener.local_addr().unwrap());
    drop(listener);
    let error = fetch(&PATIENT, &url).unwrap_err();
    let message = format!("{error:#}");
    assert!(
        message.starts_with(&format!(
            "cannot download shfmt 3.12.0 from {url} after 3 attempts"
        )),
        "{message}"
    );
}

#[test]
fn unavailable_and_rate_limited_answers_are_retried_until_one_succeeds() {
    let server = serve(&[UNAVAILABLE, TOO_MANY, TOOL]);
    assert_eq!(fetch(&PATIENT, &server.url).unwrap(), b"tool bytes");
    assert_eq!(server.asked(), 3);
}

#[test]
fn a_missing_file_is_not_retried() {
    let server = serve(&[NOT_FOUND, TOOL]);
    let error = fetch(&PATIENT, &server.url).unwrap_err();
    assert_eq!(
        format!("{error:#}"),
        format!(
            "cannot download shfmt 3.12.0 from {}: http status: 404",
            server.url
        )
    );
    assert_eq!(server.asked(), 1);
}

#[test]
fn three_server_errors_give_up_with_the_last_status() {
    let server = serve(&[BAD_GATEWAY, UNAVAILABLE, SERVER_ERROR]);
    let error = fetch(&PATIENT, &server.url).unwrap_err();
    assert_eq!(
        format!("{error:#}"),
        format!(
            "cannot download shfmt 3.12.0 from {} after 3 attempts: http status: 500",
            server.url
        )
    );
    assert_eq!(server.asked(), 3);
}

#[cfg(all(unix, not(target_vendor = "apple")))]
#[test]
fn the_root_file_reads_back_as_the_same_certificates() {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject as _;

    let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS;
    let text = pem(roots);
    let read: Vec<_> = CertificateDer::pem_slice_iter(text.as_bytes())
        .map(Result::unwrap)
        .collect();
    assert!(read.len() > 100, "{} certificates", read.len());
    assert_eq!(read, roots);
}

#[cfg(all(unix, not(target_vendor = "apple")))]
#[test]
fn one_readable_certificate_is_enough_to_trust_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str, text: String| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let root = pem(&webpki_root_certs::TLS_SERVER_ROOT_CERTS[..1]);
    let broken = "-----BEGIN CERTIFICATE-----\n!\n-----END CERTIFICATE-----\n";
    assert!(super::holds_a_root(file("one", root.clone())));
    assert!(super::holds_a_root(file(
        "late",
        format!("# roots\n{broken}{root}")
    )));
    assert!(!super::holds_a_root(file("broken", broken.to_owned())));
    assert!(!super::holds_a_root(file("empty", String::new())));
    assert!(!super::holds_a_root(dir.path().join("missing")));
}

#[test]
fn a_cached_schema_is_whole_while_others_fetch_it() {
    let schema = format!("{{\"description\": \"{}\"}}", "x".repeat(4 << 20));
    let reply = format!(
        "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{schema}",
        schema.len()
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/schema.json", listener.local_addr().unwrap());
    drop(std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, reply) = (stream.unwrap(), reply.clone());
            drop(std::thread::spawn(move || {
                drop(read_request(&mut stream));
                stream.write_all(reply.as_bytes()).unwrap();
            }));
        }
    }));
    let cache = tempfile::tempdir().unwrap();
    let fetcher = Fetcher {
        cache: cache.path().to_path_buf(),
        offline: false,
        refresh: true,
    };
    let reader = Fetcher {
        refresh: false,
        ..fetcher.clone()
    };
    std::thread::scope(|scope| {
        for _ in 0..8 {
            drop(scope.spawn(|| {
                for _ in 0..5 {
                    assert_eq!(fetcher.text(&url).unwrap().len(), schema.len());
                    assert_eq!(reader.text(&url).unwrap().len(), schema.len());
                }
            }));
        }
    });
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 1);
}

#[test]
fn the_cache_of_schemas_is_kept_out_of_git() {
    let server = serve(&[TOOL]);
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join(".rasp/cache/schemas");
    let fetcher = Fetcher {
        cache: cache.clone(),
        offline: false,
        refresh: false,
    };
    assert_eq!(fetcher.text(&server.url).unwrap(), "tool bytes");
    let ignored = std::fs::read_to_string(dir.path().join(".rasp/cache/.gitignore")).unwrap();
    assert_eq!(ignored, "*\n");
}
