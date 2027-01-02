#![expect(clippy::unwrap_used, reason = "a failing test may panic")]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rasp_links::{Net, Outcome, Settings, check};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

#[derive(Debug, Clone)]
struct Asked {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    at: Instant,
}

type Answer = dyn Fn(&Asked, usize) -> String + Send + Sync;

struct Server {
    port: u16,
    asked: Arc<Mutex<Vec<Asked>>>,
    most: Arc<AtomicUsize>,
}

fn page(status: &str, headers: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status}\r\ncontent-length: {length}\r\nconnection: close\r\n{headers}\r\n{body}"
    )
}

fn read(stream: &mut dyn Read) -> Option<Asked> {
    let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
    let first = lines.next()?;
    let mut parts = first.split(' ');
    let (method, path) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let headers = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| {
            let (name, value) = line.split_once(": ")?;
            Some((name.to_lowercase(), value.to_owned()))
        })
        .collect();
    let at = Instant::now();
    Some(Asked {
        method,
        path,
        headers,
        at,
    })
}

impl Server {
    fn start(answer: Arc<Answer>, tls: Option<Arc<rustls::ServerConfig>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
        let most = Arc::new(AtomicUsize::new(0));
        let (log, high) = (Arc::clone(&asked), Arc::clone(&most));
        let running = AtomicUsize::new(0);
        let answer: Arc<Answer> = Arc::new(move |asked: &Asked, before: usize| {
            let together = running.fetch_add(1, Ordering::SeqCst) + 1;
            _ = high.fetch_max(together, Ordering::SeqCst);
            let text = answer(asked, before);
            _ = running.fetch_sub(1, Ordering::SeqCst);
            text
        });
        _ = std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (log, answer) = (Arc::clone(&log), Arc::clone(&answer));
                let tls = tls.clone();
                _ = std::thread::spawn(move || serve(stream, tls, &log, answer.as_ref()));
            }
        });
        Self { port, asked, most }
    }

    fn with(answer: impl Fn(&Asked, usize) -> String + Send + Sync + 'static) -> Self {
        Self::start(Arc::new(answer), None)
    }

    fn at(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn asked(&self) -> Vec<(String, String)> {
        let asked = self.asked.lock().unwrap();
        let asked = asked.iter();
        asked
            .map(|one| (one.method.clone(), one.path.clone()))
            .collect()
    }

    fn header(&self, path: &str, name: &str) -> Option<String> {
        let asked = self.asked.lock().unwrap();
        let one = asked.iter().find(|one| one.path == path).unwrap();
        one.headers.get(name).cloned()
    }

    fn times(&self) -> Vec<Instant> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .map(|one| one.at)
            .collect()
    }
}

fn serve(
    mut stream: TcpStream,
    tls: Option<Arc<rustls::ServerConfig>>,
    log: &Mutex<Vec<Asked>>,
    answer: &Answer,
) {
    let reply = |stream: &mut dyn ReadWrite| {
        let Some(asked) = read(&mut *stream) else {
            return;
        };
        let before = {
            let mut log = log.lock().unwrap();
            log.push(asked.clone());
            log.iter().filter(|one| one.path == asked.path).count() - 1
        };
        let mut text = answer(&asked, before);
        if asked.method == "HEAD"
            && let Some(end) = text.find("\r\n\r\n")
        {
            text.truncate(end + 4);
        }
        _ = stream.write_all(text.as_bytes());
        _ = stream.flush();
    };
    match tls {
        None => reply(&mut stream),
        Some(tls) => {
            let connection = rustls::ServerConnection::new(tls).unwrap();
            reply(&mut rustls::StreamOwned::new(connection, stream));
        }
    }
}

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

const PATIENCE: Duration = Duration::from_secs(8);
const QUICK: &str = "host_request_interval = \"0\"\nretry_wait_time = 0\n";

static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn net() -> Net {
    Net {
        roots: ureq::tls::RootCerts::Specific(Arc::new(Vec::new())),
        resolver: Arc::new(DefaultResolver::default()),
        agent: "rasp/1".to_owned(),
        token: None,
        api: String::new(),
        patience: PATIENCE,
        told: |text| TOLD.lock().unwrap().push(text),
    }
}

fn outcomes_in(folder: &Path, settings: &str, links: &[String]) -> Vec<String> {
    let named = if settings.contains("[hosts") {
        String::new()
    } else {
        "hosts.\"127.0.0.1\" = {}\n".to_owned()
    };
    outcomes_with(folder, &format!("{named}{settings}"), links)
}

fn outcomes_with(folder: &Path, settings: &str, links: &[String]) -> Vec<String> {
    let resolver: Arc<dyn Resolver> = Arc::new(DefaultResolver::default());
    outcomes_by(folder, settings, links, &resolver)
}

fn outcomes_by(
    folder: &Path,
    settings: &str,
    links: &[String],
    resolver: &Arc<dyn Resolver>,
) -> Vec<String> {
    std::fs::write(folder.join("lychee.toml"), format!("{QUICK}{settings}")).unwrap();
    let text: Vec<String> = links
        .iter()
        .map(|link| format!("[x](<{link}>)\n\n"))
        .collect();
    let file = folder.join("a.md");
    std::fs::write(&file, text.concat()).unwrap();
    let settings = Settings::read(folder).unwrap();
    let net = Net {
        resolver: Arc::clone(resolver),
        ..net()
    };
    let pages = check(folder, &[file], &settings, Some(net)).unwrap();
    let links = pages.into_iter().flat_map(|page| page.links);
    links
        .map(|link| match link.outcome {
            Outcome::Fine => "fine".to_owned(),
            Outcome::LeftOut => "left out".to_owned(),
            Outcome::Broken(why) => why.to_string(),
        })
        .collect()
}

fn outcomes(settings: &str, links: &[String]) -> Vec<String> {
    let folder = tempfile::tempdir().unwrap();
    outcomes_in(folder.path(), settings, links)
}

fn outcome(settings: &str, link: String) -> String {
    outcomes(settings, &[link]).remove(0)
}

const TIMED_OUT: &str =
    "Network error: Request timed out. Try increasing timeout or check server status";

const CLOSED: &str = "127.0.0.1 turns programs away, so the link was not checked";

#[test]
fn every_status_is_told() {
    let server = Server::with(|asked, _| page(asked.path.replace('/', " ").trim(), "", ""));
    for (path, wanted) in [
        ("/200/OK", "fine"),
        ("/204/No", "fine"),
        ("/206/Part", "fine"),
        ("/301/Moved", "Rejected status code: 301 Moved Permanently"),
        ("/304/Same", "Rejected status code: 304 Not Modified"),
        ("/400/Bad", "Rejected status code: 400 Bad Request"),
        ("/401/No", "Rejected status code: 401 Unauthorized"),
        ("/403/No", CLOSED),
        ("/999/No", CLOSED),
        ("/404/No", "Rejected status code: 404 Not Found"),
        ("/410/Gone", "Rejected status code: 410 Gone"),
        ("/418/Tea", "Rejected status code: 418 I'm a teapot"),
        ("/500/No", "Rejected status code: 500 Internal Server Error"),
        ("/503/No", "Rejected status code: 503 Service Unavailable"),
        ("/599/No", "Rejected status code: 599 Unknown status code"),
    ] {
        assert_eq!(
            outcome("cache = false\n", server.at(path)),
            wanted,
            "{path}"
        );
    }
    let accepted = "cache = false\naccept = [404, \"500..=503\"]\n";
    assert_eq!(outcome(accepted, server.at("/404/No")), "fine");
    assert_eq!(outcome(accepted, server.at("/502/No")), "fine");
    assert_ne!(outcome(accepted, server.at("/200/OK")), "fine");
}

#[test]
fn a_site_that_turns_programs_away_is_still_asked_for_its_other_pages() {
    let server = Server::with(|asked, _| match asked.path.as_str() {
        "/gone" => page("404 Not Found", "", ""),
        "/old" => page("410 Gone", "", ""),
        "/open" => page("200 OK", "", ""),
        _ => page("403 Forbidden", "", ""),
    });
    let paths = ["/1", "/2", "/3", "/4", "/5", "/gone", "/old", "/open"];
    let links = paths.map(|path| server.at(path));
    let (gone, old) = (
        "Rejected status code: 404 Not Found",
        "Rejected status code: 410 Gone",
    );
    let wanted = [CLOSED, CLOSED, CLOSED, CLOSED, CLOSED, gone, old, "fine"];
    assert_eq!(outcomes("host_concurrency = 1\n", &links), wanted);
}

#[test]
fn a_page_is_asked_once_and_read_only_for_an_anchor() {
    let server = Server::with(|_, _| page("200 OK", "content-type: text/html\r\n", "<p id=a>x"));
    let links = ["/x", "/x", "/y#a", "/y#b", "/y"].map(|path| server.at(path));
    let found = outcomes("", &links);
    assert_eq!(
        found,
        ["fine", "fine", "fine", "Cannot find fragment", "fine"]
    );
    let mut asked = server.asked();
    asked.sort();
    let wanted = [("GET", "/y"), ("HEAD", "/x")];
    assert_eq!(
        asked,
        wanted.map(|(method, path)| (method.to_owned(), path.to_owned()))
    );
}

#[test]
fn an_anchor_that_a_script_makes_is_not_looked_for() {
    let server = Server::with(|asked, _| match asked.path.as_str() {
        "/gone" => page("404 Not Found", "", ""),
        _ => page("200 OK", "content-type: text/html\r\n", "<p id=a>x"),
    });
    let links = ["/#/route", "/x#!/y", "/x#b", "/gone#/route"].map(|path| server.at(path));
    let wanted = [
        "fine",
        "fine",
        "Cannot find fragment",
        "Rejected status code: 404 Not Found",
    ];
    assert_eq!(outcomes("", &links), wanted);
}

#[test]
fn a_server_without_head_is_asked_with_get() {
    let server = Server::with(|asked, _| {
        let is_head = asked.method == "HEAD";
        match asked.path.as_str() {
            "/close" if is_head => String::new(),
            _ if is_head => page("405 Method Not Allowed", "", ""),
            _ => page("200 OK", "", ""),
        }
    });
    assert_eq!(outcome("", server.at("/x")), "fine");
    assert_eq!(outcome("", server.at("/close")), "fine");
    let methods: Vec<String> = server
        .asked()
        .into_iter()
        .map(|(method, _)| method)
        .collect();
    assert_eq!(methods, ["HEAD", "GET", "HEAD", "GET"]);
    assert_eq!(
        outcome("method = \"head\"\n", server.at("/x")),
        "Rejected status code: 405 Method Not Allowed"
    );
}

#[test]
fn a_head_that_leads_astray_is_asked_again_from_the_start() {
    let server = Server::with(
        |asked, _| match (asked.path.as_str(), asked.method.as_str()) {
            ("/x", "HEAD") => page("302 Found", "location: /gone\r\n", ""),
            ("/x", _) => page("200 OK", "", ""),
            _ => page("404 Not Found", "", ""),
        },
    );
    assert_eq!(outcome("cache = false\n", server.at("/x")), "fine");
    let asked = [("HEAD", "/x"), ("HEAD", "/gone"), ("GET", "/x")];
    let asked = asked.map(|(method, path)| (method.to_owned(), path.to_owned()));
    assert_eq!(server.asked(), asked);
}

#[test]
fn redirects_are_followed_to_their_end() {
    let server = Server::with(|asked, _| {
        let to = |place: &str| page("302 Found", &format!("location: {place}\r\n"), "");
        match asked.path.as_str() {
            "/loop" => to("/loop"),
            "/a" => to("/b"),
            "/b" => to("c?x=1"),
            "/c?x=1" => page("200 OK", "", ""),
            "/lost" => to("/gone"),
            "/file" => to("file:///etc/hosts"),
            "/inside" => to("http://localhost:1/secret"),
            "/meta" => to("http://169.254.169.254/latest"),
            _ => page("404 Not Found", "", ""),
        }
    });
    let after = |path: &str| outcome("cache = false\n", server.at(path));
    assert_eq!(after("/a"), "fine");
    assert_eq!(after("/lost"), "Rejected status code: 404 Not Found");
    assert_eq!(
        after("/file"),
        "The page leads to `file:///etc/hosts`, which is no web address"
    );
    let refused = "Network error: a redirect leads to a private address that no setting names";
    assert_eq!(after("/inside"), refused);
    assert_eq!(after("/meta"), refused);
    let before = server.asked().len();
    assert_eq!(after("/loop"), "Rejected status code: 302 Found");
    assert_eq!(server.asked().len() - before, 11);
    let two = "cache = false\nmax_redirects = 1\n";
    assert_eq!(
        outcome(two, server.at("/a")),
        "Rejected status code: 302 Found"
    );
}

#[test]
fn a_private_address_is_asked_only_when_a_setting_names_it() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    let folder = tempfile::tempdir().unwrap();
    let links = [
        server.at("/secret"),
        format!("http://localhost:{}/", server.port),
        format!("http://[::ffff:127.0.0.1]:{}/", server.port),
        "http://169.254.169.254/latest/meta-data/".to_owned(),
    ];
    let hosts = [
        "127.0.0.1",
        "localhost",
        "[::ffff:7f00:1]",
        "169.254.169.254",
    ];
    let skipped = hosts.map(|host| {
        format!(
            "{host} is in a private network and no setting names it, so the link was not checked"
        )
    });
    assert_eq!(outcomes_with(folder.path(), "", &links), skipped);
    assert_eq!(server.asked().len(), 0);
    let remap = format!(
        "remap = [\"https://a.dev/(.*) http://127.0.0.1:{}/$1\"]\n",
        server.port
    );
    let found = outcomes_with(folder.path(), &remap, &["https://a.dev/x".to_owned()]);
    assert_eq!(found, ["fine"]);
}

#[derive(Debug)]
struct Inside;

impl Resolver for Inside {
    fn resolve(
        &self,
        uri: &Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut found = self.empty();
        found.push(([127, 0, 0, 1], uri.port_u16().unwrap_or(80)).into());
        Ok(found)
    }
}

#[test]
fn a_name_of_a_private_address_is_asked_only_when_a_setting_names_it() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    let folder = tempfile::tempdir().unwrap();
    let links = [format!("http://wiki.corp:{}/", server.port)];
    let inside: Arc<dyn Resolver> = Arc::new(Inside);
    let asked = |settings| outcomes_by(folder.path(), settings, &links, &inside);
    assert_eq!(
        asked(""),
        ["wiki.corp is in a private network and no setting names it, so the link was not checked"]
    );
    assert_eq!(server.asked().len(), 0);
    assert_eq!(asked("[hosts.\"wiki.corp\"]\n"), ["fine"]);
}

#[test]
fn secrets_do_not_follow_a_redirect_to_another_host() {
    let other = Server::with(|_, _| page("200 OK", "", ""));
    let there = format!("http://localhost:{}/there", other.port);
    let to = there.clone();
    let server = Server::with(move |asked, _| match asked.path.as_str() {
        "/x" => page("302 Found", "location: /y\r\n", ""),
        _ => page(
            "302 Found",
            &format!("location: {to}\r\nset-cookie: a=b\r\n"),
            "",
        ),
    });
    let settings = "basic_auth = [\"127.0.0.1 me:pass\"]\n[header]\nX-Key = \"secret\"\nAccept-Language = \"de\"\n[hosts.\"127.0.0.1\".headers]\nX-Host = \"own\"\n[hosts.localhost]\n";
    let links = [server.at("/x"), there.replace("/there", "/named")];
    assert_eq!(outcomes(settings, &links), ["fine", "fine"]);
    for path in ["/x", "/y"] {
        assert_eq!(
            server.header(path, "authorization").unwrap(),
            "Basic bWU6cGFzcw=="
        );
        assert_eq!(server.header(path, "x-key").unwrap(), "secret");
        assert_eq!(server.header(path, "x-host").unwrap(), "own");
        assert_eq!(server.header(path, "user-agent").unwrap(), "rasp/1");
    }
    for name in ["authorization", "x-key", "x-host", "cookie"] {
        assert_eq!(other.header("/there", name), None, "{name}");
    }
    assert_eq!(other.header("/there", "accept-language").unwrap(), "de");
}

#[test]
fn a_password_stays_away_from_a_host_that_only_names_its_own() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    let settings = "basic_auth = [\"https://a.dev/ me:pass\"]\n";
    let path = "/?https://a.dev/";
    assert_eq!(outcome(settings, server.at(path)), "fine");
    assert_eq!(server.header(path, "authorization"), None);
}

#[test]
fn one_host_gets_no_more_requests_at_a_time_than_the_settings_say() {
    let slow = |_: &Asked, _| {
        std::thread::sleep(Duration::from_millis(30));
        page("200 OK", "", "")
    };
    for (settings, most) in [
        ("", 2..=4),
        ("host_concurrency = 1\n", 1..=1),
        ("host_concurrency = 2\n", 2..=2),
        ("max_concurrency = 1\n", 1..=1),
    ] {
        let server = Server::with(slow);
        let links: Vec<String> = (0..8).map(|n| server.at(&format!("/{n}"))).collect();
        let found = outcomes(settings, &links);
        assert!(found.iter().all(|one| one == "fine"), "{found:?}");
        let together = server.most.load(Ordering::SeqCst);
        assert!(most.contains(&together), "{together} with `{settings}`");
    }
}

#[test]
fn a_host_that_asks_for_a_pause_gets_it() {
    let server = Server::with(|asked, before| match (asked.path.as_str(), before) {
        ("/x", 0) => page("429 Too Many Requests", "retry-after: 1\r\n", ""),
        ("/never", _) => page("429 Too Many Requests", "retry-after: 3600\r\n", ""),
        _ => page("200 OK", "", ""),
    });
    assert_eq!(
        outcomes(
            "host_concurrency = 1\n",
            &[server.at("/x"), server.at("/y")]
        ),
        ["fine", "fine"]
    );
    let times = server.times();
    assert!(times[1] - times[0] >= Duration::from_millis(950));
    let unasked = "127.0.0.1 asks for fewer requests, so the link was not checked";
    let before = server.asked().len();
    let began = Instant::now();
    assert_eq!(
        outcomes(
            "host_concurrency = 1\n",
            &[server.at("/never"), server.at("/z")]
        ),
        [unasked, unasked]
    );
    assert_eq!(server.asked().len() - before, 1);
    assert!(began.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_busy_host_that_names_a_long_pause_is_left_alone() {
    let busy = |code: &'static str| move |_: &Asked, _| page(code, "retry-after: 3600\r\n", "");
    let unasked = "127.0.0.1 asks for fewer requests, so the link was not checked";
    for code in ["429 Too Many Requests", "503 Service Unavailable"] {
        let server = Server::with(busy(code));
        let links: Vec<String> = (0..60).map(|n| server.at(&format!("/{n}"))).collect();
        let began = Instant::now();
        let found = outcomes("", &links);
        assert!(found.iter().all(|one| one == unasked), "{code}: {found:?}");
        assert!(server.asked().len() <= 4, "{code}");
        assert!(began.elapsed() < Duration::from_secs(30), "{code}");
    }
    let server = Server::with(|_, _| page("404 Not Found", "retry-after: 3600\r\n", ""));
    let links = [server.at("/a"), server.at("/b")];
    let began = Instant::now();
    let gone = "Rejected status code: 404 Not Found";
    assert_eq!(outcomes("", &links), [gone, gone]);
    assert!(began.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_host_that_was_left_alone_is_not_asked_again() {
    for _ in 0..20 {
        let before = AtomicUsize::new(0);
        let server = Server::with(move |asked, _| {
            let before = before.fetch_add(1, Ordering::SeqCst);
            if asked.path == "/0" {
                return page("429 Too Many Requests", "retry-after: 3600\r\n", "");
            }
            std::thread::sleep(Duration::from_millis(if before < 4 { 3 } else { 100 }));
            page("200 OK", "", "")
        });
        let links: Vec<String> = (0..3000).map(|n| server.at(&format!("/{n}"))).collect();
        let found = outcomes("method = \"get\"\n", &links);
        let unasked = "127.0.0.1 asks for fewer requests, so the link was not checked";
        let is_known = |one: &String| one == "fine" || one == unasked;
        let strange = found.iter().find(|one| !is_known(one));
        assert_eq!(strange, None);
        assert!(server.asked().len() <= 8, "{}", server.asked().len());
    }
}

#[test]
fn an_accepted_answer_makes_no_pause() {
    let server = Server::with(|_, _| page("429 Too Many Requests", "retry-after: 3600\r\n", ""));
    let links = ["/a", "/b", "/c"].map(|path| server.at(path));
    let began = Instant::now();
    let found = outcomes("accept = [200, 429]\nhost_concurrency = 1\n", &links);
    assert_eq!(found, ["fine", "fine", "fine"]);
    assert!(began.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_host_that_only_costs_time_is_given_up() {
    let server = Server::with(|_, _| {
        std::thread::sleep(Duration::from_secs(4));
        String::new()
    });
    let links: Vec<String> = (0..60).map(|n| server.at(&format!("/{n}"))).collect();
    let found = outcomes("method = \"get\"\nmax_retries = 0\ntimeout = 2\n", &links);
    let given_up = "127.0.0.1 took too much time, so the link was not checked";
    let late = found.iter().filter(|one| *one == TIMED_OUT).count();
    let unasked = found.iter().filter(|one| *one == given_up).count();
    assert!((1..=8).contains(&late), "{found:?}");
    assert_eq!(late + unasked, 60, "{found:?}");
}

#[test]
fn a_server_that_is_silent_for_head_is_asked_with_get() {
    let server = Server::with(|asked, _| {
        if asked.method == "HEAD" {
            std::thread::sleep(Duration::from_secs(4));
        }
        page("200 OK", "", "")
    });
    let settings = "max_retries = 0\ntimeout = 2\n";
    assert_eq!(outcome(settings, server.at("/x")), "fine");
}

#[test]
fn a_page_that_opens_an_app_is_fine() {
    let server = Server::with(|_, _| page("302 Found", "location: some-app://open/this\r\n", ""));
    assert_eq!(outcome("", server.at("/x")), "fine");
}

#[test]
fn a_page_that_fails_for_a_moment_is_asked_again() {
    let server = Server::with(|asked, before| match (asked.path.as_str(), before) {
        ("/busy", 0..=1) => page("503 Service Unavailable", "", ""),
        ("/cut", 0..=1) => String::new(),
        ("/half", _) => {
            "HTTP/1.1 200 OK\r\ncontent-length: 99\r\ncontent-type: text/html\r\n\r\n<p".to_owned()
        }
        ("/junk", _) => "what is this\r\n\r\n".to_owned(),
        ("/slow", _) => {
            std::thread::sleep(Duration::from_secs(4));
            String::new()
        }
        _ => page("200 OK", "", ""),
    });
    assert_eq!(outcome("", server.at("/busy")), "fine");
    assert_eq!(outcome("", server.at("/cut")), "fine");
    assert!(outcome("", server.at("/half#x")).starts_with("Network error: "));
    assert!(outcome("", server.at("/junk")).starts_with("Network error: "));
    let once = "max_retries = 0\ntimeout = 2\n";
    let settings = |more: &str| format!("{more}{once}");
    assert_eq!(outcome(&settings(""), server.at("/slow")), TIMED_OUT);
    assert_eq!(
        outcome(&settings("accept_timeouts = true\n"), server.at("/slow")),
        "fine"
    );
}

#[test]
fn a_host_that_is_not_there_is_told_once() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let links = ["/a", "/b"].map(|path| format!("http://127.0.0.1:{port}{path}"));
    let refused = "Network error: Connection refused - server may be down or port blocked";
    assert_eq!(outcomes("", &links), [refused, refused]);
    let name = "http://this-host-is-not-there.localdomain/".to_owned();
    assert!(outcome("", name).starts_with("Network error: "));
}

#[test]
#[expect(
    deprecated,
    reason = "ring builds on every release target without extra toolchains"
)]
fn a_wrong_certificate_is_told() {
    let certificate = CertificateDer::from(include_bytes!("data/cert.der").to_vec());
    let key = PrivateKeyDer::try_from(include_bytes!("data/key.der").to_vec()).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let answer = |_: &Asked, _| page("200 OK", "", "");
    let server = Server::start(Arc::new(answer), Some(Arc::new(config)));
    let link = server.at("/x").replace("http:", "https:");
    let told = outcome("cache = false\n", link.clone());
    assert!(
        told.starts_with("Network error: ") && told.contains("certificate"),
        "{told}"
    );
    assert_eq!(
        outcome("cache = false\ninsecure = true\n", link.clone()),
        "fine"
    );
    let modern = "cache = false\ninsecure = true\nmin_tls = \"TLSv1_3\"\n";
    assert_eq!(outcome(modern, link), "fine");
}

#[test]
fn good_pages_are_remembered() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::with(|asked, _| match asked.path.as_str() {
        "/gone" => page("404 Not Found", "", ""),
        _ => page("200 OK", "", ""),
    });
    let links = [server.at("/a"), server.at("/gone")];
    for _ in 0..2 {
        let found = outcomes_in(folder.path(), "", &links);
        assert_eq!(found, ["fine", "Rejected status code: 404 Not Found"]);
    }
    let asked = server.asked();
    assert_eq!(asked.iter().filter(|(_, path)| path == "/a").count(), 1);
    assert_eq!(asked.iter().filter(|(_, path)| path == "/gone").count(), 4);
    _ = outcomes_in(folder.path(), "cache = false\n", &links);
    assert_eq!(
        server
            .asked()
            .iter()
            .filter(|(_, path)| path == "/a")
            .count(),
        2
    );
}

#[test]
fn https_is_required_only_where_it_answers() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    assert_eq!(outcome("require_https = true\n", server.at("/x")), "fine");
}

#[test]
fn links_left_out_are_not_asked() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    let settings = "exclude = [\"/no\"]\nremap = [\"/old$ /new\"]\n";
    let links = [
        server.at("/no"),
        server.at("/old"),
        "ftp://a.dev/x".to_owned(),
    ];
    assert_eq!(outcomes(settings, &links), ["left out", "fine", "left out"]);
    assert_eq!(server.asked(), [("HEAD".to_owned(), "/new".to_owned())]);
}

#[test]
fn a_kept_answer_says_nothing_about_an_anchor() {
    let server =
        Server::with(|_, _| page("200 OK", "content-type: text/html\r\n", "<p id=\"a\">x</p>"));
    let links = [server.at("/#a"), server.at("/#b"), server.at("/")];
    let folder = tempfile::tempdir().unwrap();
    let without = outcomes_in(folder.path(), "include_fragments = false\n", &links);
    assert_eq!(without, ["fine", "fine", "fine"]);
    let before = server.asked().len();
    assert_eq!(
        outcomes_in(folder.path(), "", &links),
        ["fine", "Cannot find fragment", "fine"]
    );
    assert_eq!(server.asked().len(), before + 1);
}

#[test]
fn the_links_are_told_when_their_answers_cannot_be_kept() {
    let server = Server::with(|asked, _| {
        let status = if asked.path == "/a" {
            "200 OK"
        } else {
            "404 Not Found"
        };
        page(status, "", "")
    });
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join(".lycheecache/a")).unwrap();
    assert_eq!(
        outcomes_in(folder.path(), "", &[server.at("/a"), server.at("/b")]),
        ["fine", "Rejected status code: 404 Not Found"]
    );
    let told = TOLD.lock().unwrap();
    assert!(told.iter().any(|one| one.contains(".lycheecache")));
}

#[test]
fn headers_outside_ascii_and_endless_timeouts_are_taken() {
    let server = Server::with(|_, _| page("200 OK", "", ""));
    let settings = "user_agent = \"Prüfer/1.0\"\ntimeout = 9223372036854775807\nheader = { \"X-A\" = \"é\", User-Agent = \"no\" }\n[hosts.\"127.0.0.1\"]\nrequest_interval = \"9999999999999999999s\"\n";
    assert_eq!(outcome(settings, server.at("/a")), "fine");
    assert_eq!(server.header("/a", "user-agent").unwrap(), "Prüfer/1.0");
    assert_eq!(server.header("/a", "x-a").unwrap(), "é");
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.md");
    std::fs::write(&file, "[a](https://a.dev/)\n").unwrap();
    std::fs::write(
        folder.path().join("lychee.toml"),
        "user_agent = \"a\\nb\"\n",
    )
    .unwrap();
    let settings = Settings::read(folder.path()).unwrap();
    let wrong = check(folder.path(), &[file], &settings, Some(net())).unwrap_err();
    assert!(wrong.contains("user_agent"), "{wrong}");
}

#[test]
fn an_anchor_is_looked_for_in_the_page_whatever_the_method() {
    let server =
        Server::with(|_, _| page("200 OK", "content-type: text/html\r\n", "<p id=\"a\">x</p>"));
    let links = [server.at("/#a"), server.at("/#b")];
    for (method, last) in [
        ("GET", "Cannot find fragment"),
        ("head", "Cannot find fragment"),
        ("OPTIONS", "fine"),
    ] {
        let settings = format!("method = \"{method}\"\ncache = false\n");
        assert_eq!(outcomes(&settings, &links), ["fine", last], "{method}");
    }
    server.asked.lock().unwrap().clear();
    assert_eq!(outcome("method = \"HEAD\"\n", server.at("/c")), "fine");
    assert_eq!(server.asked(), [("HEAD".to_owned(), "/c".to_owned())]);
}

#[test]
fn an_accepted_timeout_is_asked_again_in_the_next_run() {
    let server = Server::with(|_, _| {
        std::thread::sleep(Duration::from_secs(3));
        String::new()
    });
    let folder = tempfile::tempdir().unwrap();
    let links = [server.at("/slow")];
    let run = |more: &str| {
        let settings = format!("{more}max_retries = 0\ntimeout = 1\n");
        outcomes_in(folder.path(), &settings, &links)
    };
    assert_eq!(run("accept_timeouts = true\n"), ["fine"]);
    assert_eq!(run(""), [TIMED_OUT]);
}

#[test]
fn a_path_to_leave_out_may_start_with_the_folder_of_the_run() {
    let folder = tempfile::tempdir().unwrap();
    let docs = folder.path().join("docs");
    std::fs::create_dir(&docs).unwrap();
    let file = docs.join("x.md");
    std::fs::write(&file, "[a](no.md)\n").unwrap();
    for (pattern, count) in [
        ("^docs", 0),
        ("^\\\\./docs", 0),
        ("./docs/x.md", 0),
        ("/docs/", 0),
        ("^\\\\./other", 1),
        ("^x", 1),
        ("^\\\\.", 1),
        ("^\\\\..*", 1),
        ("^\\\\..+", 1),
        ("^[^d]", 1),
        ("^[^d].*", 1),
        ("^[^/]+/[^/]+/", 1),
        (r"^\\.[\\w/.-]+$", 1),
        (r"^\\..*\\w\\.md$", 1),
        (r"^\\.\\/docs/", 0),
        ("[.]/docs/", 0),
        (r".*/x\\.md", 0),
        (".*/docs/.*", 0),
    ] {
        let settings = format!("exclude_path = [\"{pattern}\"]\n");
        std::fs::write(folder.path().join("lychee.toml"), settings).unwrap();
        let settings = Settings::read(folder.path()).unwrap();
        let pages = check(folder.path(), std::slice::from_ref(&file), &settings, None).unwrap();
        let links: usize = pages.iter().map(|page| page.links.len()).sum();
        assert_eq!(links, count, "{pattern}");
    }
}

#[test]
fn anchors_are_found_in_pages_of_every_charset() {
    let server = Server::with(|_, _| {
        page(
            "200 OK",
            "content-type: text/html; charset=iso-2022-jp\r\n",
            "<p id=\"\u{1b}$B$\"\u{1b}(B\">x</p>",
        )
    });
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("h.html"), b"<p id=\"gr\xfc\xdfe\">x</p>").unwrap();
    let links = [
        server.at("/#\u{3042}"),
        server.at("/#\u{3044}"),
        "h.html#gr\u{fc}\u{df}e".to_owned(),
        "h.html#gr\u{fc}n".to_owned(),
    ];
    let gone = "Cannot find fragment";
    assert_eq!(
        outcomes_in(folder.path(), "", &links),
        ["fine", gone, "fine", gone]
    );
}

#[test]
fn an_accepted_timeout_does_not_prove_that_https_works() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let link = format!("http://{}/a", listener.local_addr().unwrap());
    _ = std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            _ = std::thread::spawn(move || {
                let mut first = [0];
                _ = stream.read(&mut first);
                if first == [0x16] {
                    std::thread::sleep(Duration::from_secs(4));
                } else {
                    _ = stream.write_all(page("200 OK", "", "").as_bytes());
                    _ = stream.read(&mut [0; 999]);
                }
            });
        }
    });
    let settings = "require_https = true\naccept_timeouts = true\nmax_retries = 0\ntimeout = 1\n";
    assert_eq!(outcome(settings, link), "fine");
}

#[test]
fn a_page_whose_type_has_capital_letters_is_read() {
    let server =
        Server::with(|_, _| page("200 OK", "content-type: TEXT/HTML\r\n", "<p id=a>x</p>"));
    let links = [server.at("/#a"), server.at("/#gone")];
    assert_eq!(outcomes("", &links), ["fine", "Cannot find fragment"]);
}

#[test]
fn a_link_that_starts_with_a_letter_outside_ascii_has_its_own_place() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.md");
    std::fs::write(
        &file,
        "Text <a href=\u{e9}a.md>x</a> and <a href=\u{e9}b.md>x</a>\n",
    )
    .unwrap();
    let pages = check(folder.path(), &[file], &Settings::default(), None).unwrap();
    let links = pages.iter().flat_map(|page| &page.links);
    let places: Vec<_> = links.map(|link| (link.line, link.column)).collect();
    assert_eq!(places, [(1, 14), (1, 38)]);
}
