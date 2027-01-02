use std::io::{self, ErrorKind};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use jiff::Timestamp;
use jiff::fmt::rfc2822;
use regex::RegexSet;
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, header};
use ureq::{Agent, Body, Timeout};
use url::Url;

use crate::extract::Kind;
use crate::fragments::Targets;
use crate::guard::PRIVATE;

const MOST_BYTES: u64 = 32 * 1024 * 1024;
const HARMLESS: [HeaderName; 3] = [header::ACCEPT, header::ACCEPT_LANGUAGE, header::USER_AGENT];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Slow,
    Broken,
    Gone,
    Silent,
    Refused,
}

#[derive(Debug, Clone)]
pub(crate) struct Failure {
    pub(crate) fault: Fault,
    pub(crate) reason: String,
}

#[derive(Debug, Default)]
pub(crate) struct Reply {
    pub(crate) code: u16,
    pub(crate) wait: Option<Duration>,
    pub(crate) next: Option<Url>,
    pub(crate) targets: Option<Targets>,
    pub(crate) is_private: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Ask {
    pub(crate) url: Url,
    pub(crate) method: Method,
    pub(crate) has_left: bool,
    pub(crate) wants_page: bool,
    pub(crate) reads: bool,
    pub(crate) token: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Logins {
    pub(crate) patterns: RegexSet,
    pub(crate) values: Vec<HeaderValue>,
}

impl Logins {
    pub(crate) fn new(given: &[String]) -> Result<Self, String> {
        let mut patterns = Vec::new();
        let mut values = Vec::new();
        for rule in given {
            let mut parts = rule.split_whitespace();
            let (Some(pattern), Some(login), None) = (parts.next(), parts.next(), parts.next())
            else {
                return Err("`basic_auth` needs a pattern and a `name:password`".to_owned());
            };
            if !login.contains(':') {
                return Err("`basic_auth` needs a `name:password` after the pattern".to_owned());
            }
            let value = HeaderValue::from_str(&format!("Basic {}", STANDARD.encode(login)));
            let mut value = value.map_err(|error| error.to_string())?;
            value.set_sensitive(true);
            patterns.push(pattern.to_owned());
            values.push(value);
        }
        Ok(Self {
            patterns: crate::filter::patterns("basic_auth", &patterns)?,
            values,
        })
    }

    fn of(&self, url: &Url) -> Option<&HeaderValue> {
        let first = self.patterns.matches(url.as_str()).into_iter().next()?;
        self.values.get(first)
    }
}

pub(crate) fn headers<'a>(
    given: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    for (name, value) in given {
        let wrong = || format!("`{name}` is no header that can be sent");
        let key = HeaderName::try_from(name.as_str()).map_err(|_| wrong())?;
        let value = HeaderValue::from_str(value).map_err(|_| wrong())?;
        _ = headers.insert(key, value);
    }
    Ok(headers)
}

pub(crate) fn request(
    ask: &Ask,
    general: &HeaderMap,
    of_host: Option<&HeaderMap>,
    logins: &Logins,
) -> Result<Request<()>, String> {
    let mut request = Request::builder()
        .method(ask.method.clone())
        .uri(ask.url.as_str())
        .body(())
        .map_err(|error| error.to_string())?;
    let headers = request.headers_mut();
    let accepted = if ask.wants_page { "text/html" } else { "*/*" };
    _ = headers.insert(header::ACCEPT, HeaderValue::from_static(accepted));
    let sent = general
        .iter()
        .filter(|(name, _)| !ask.has_left || HARMLESS.contains(name));
    for (name, value) in sent.chain(of_host.into_iter().flatten()) {
        _ = headers.insert(name.clone(), value.clone());
    }
    if let Some(login) = logins.of(&ask.url) {
        _ = headers.insert(header::AUTHORIZATION, login.clone());
    }
    if let Some(token) = &ask.token {
        let mut token =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|error| error.to_string())?;
        token.set_sensitive(true);
        _ = headers.insert(header::AUTHORIZATION, token);
    }
    Ok(request)
}

fn wait(code: u16, headers: &HeaderMap) -> Option<Duration> {
    if !matches!(code, 429 | 503) {
        return None;
    }
    let text = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = text.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let then = rfc2822::parse(text).ok()?.timestamp();
    Some(Duration::try_from(then.duration_since(Timestamp::now())).unwrap_or_default())
}

fn kind(url: &Url, headers: &HeaderMap) -> Option<Kind> {
    let given = headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
    let is_page = std::path::Path::new(url.path())
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("md"));
    if given.starts_with("text/html") {
        Some(Kind::Html)
    } else if given.starts_with("text/markdown") || given.starts_with("text/plain") && is_page {
        Some(Kind::Markdown)
    } else {
        None
    }
}

pub(crate) fn send(agent: &Agent, ask: &Ask, request: Request<()>) -> Result<Reply, Failure> {
    let mut answer = agent.run(request).map_err(|error| failure(&error))?;
    let headers = answer.headers();
    let next = headers
        .get(header::LOCATION)
        .and_then(|next| ask.url.join(&String::from_utf8_lossy(next.as_bytes())).ok());
    let kind = kind(&ask.url, headers).filter(|_| ask.reads);
    let code = answer.status().as_u16();
    let mut reply = Reply {
        code,
        wait: wait(code, headers),
        next,
        ..Reply::default()
    };
    if ask.token.is_some() {
        reply.is_private = text(answer.body_mut())?.is_some_and(|text| is_private(&text));
    } else if let Some(kind) = kind.filter(|_| answer.status().is_success()) {
        reply.targets = text(answer.body_mut())?.and_then(|text| Targets::read(kind, &text, false));
    }
    Ok(reply)
}

fn is_private(answer: &str) -> bool {
    let answer: Result<serde_json::Value, _> = serde_json::from_str(answer);
    answer.is_ok_and(|answer| answer.get("private") == Some(&true.into()))
}

fn text(body: &mut Body) -> Result<Option<String>, Failure> {
    match body.with_config().limit(MOST_BYTES).read_to_vec() {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(ureq::Error::BodyExceedsLimit(_)) => Ok(None),
        Err(error) => Err(failure(&error)),
    }
}

fn failure(error: &ureq::Error) -> Failure {
    let said = |fault, reason: &str| Failure {
        fault,
        reason: format!("Network error: {reason}"),
    };
    let slow = "Request timed out. Try increasing timeout or check server status";
    let unknown = "DNS resolution failed - check hostname spelling";
    match error {
        ureq::Error::Timeout(Timeout::Connect | Timeout::Resolve) => said(Fault::Silent, slow),
        ureq::Error::Timeout(_) => said(Fault::Slow, slow),
        ureq::Error::HostNotFound => said(Fault::Gone, unknown),
        ureq::Error::Io(error) => of_io(error, slow, unknown),
        error => said(Fault::Refused, &error.to_string()),
    }
}

fn of_io(error: &io::Error, slow: &str, unknown: &str) -> Failure {
    let text = error.to_string();
    let is_unknown = [
        "lookup address",
        "No such host",
        "host is known",
        "host not found",
    ]
    .iter()
    .any(|sign| text.contains(sign));
    let (fault, reason) = match error.kind() {
        _ if is_unknown => (Fault::Gone, unknown),
        _ if text == PRIVATE => (Fault::Refused, PRIVATE),
        _ if text.contains("certificate") => (Fault::Gone, text.as_str()),
        ErrorKind::ConnectionRefused => (
            Fault::Gone,
            "Connection refused - server may be down or port blocked",
        ),
        ErrorKind::TimedOut | ErrorKind::WouldBlock => (Fault::Slow, slow),
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => (
            Fault::Gone,
            "Network unreachable. Check internet connection or VPN settings",
        ),
        ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe
        | ErrorKind::UnexpectedEof => (
            Fault::Broken,
            "Connection broken. Server closed connection unexpectedly",
        ),
        _ => (Fault::Refused, text.as_str()),
    };
    Failure {
        fault,
        reason: format!("Network error: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_of(code: u16, text: &str) -> Option<Duration> {
        let mut headers = HeaderMap::new();
        _ = headers.insert(header::RETRY_AFTER, HeaderValue::from_str(text).unwrap());
        wait(code, &headers)
    }

    #[test]
    fn waits_are_seconds_or_dates() {
        assert_eq!(wait_of(503, "7"), Some(Duration::from_secs(7)));
        assert_eq!(wait_of(404, "7"), None);
        assert_eq!(
            wait_of(429, "Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(Duration::ZERO)
        );
        let long = wait_of(429, "Tue, 31 Dec 2999 23:59:59 GMT").unwrap();
        assert!(long > Duration::from_hours(24));
        assert_eq!(wait_of(429, "soon"), None);
    }

    fn sent(ask: &Ask) -> HeaderMap {
        let given = [("Accept-Language", "de"), ("X-Key", "secret")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
        let general = headers(given.iter().map(|(name, value)| (name, value))).unwrap();
        let logins = Logins::new(&["https://a.dev/ me:pass".to_owned()]).unwrap();
        request(ask, &general, None, &logins)
            .unwrap()
            .headers()
            .clone()
    }

    #[test]
    fn secrets_stay_with_the_host_they_are_for() {
        let ask = |url: &str, has_left| Ask {
            url: Url::parse(url).unwrap(),
            method: Method::HEAD,
            has_left,
            wants_page: false,
            reads: false,
            token: None,
        };
        let first = sent(&ask("https://a.dev/x", false));
        assert_eq!(first[header::AUTHORIZATION], "Basic bWU6cGFzcw==");
        assert_eq!(
            (&first["x-key"], &first["accept-language"]),
            (&"secret".parse().unwrap(), &"de".parse().unwrap())
        );
        let away = sent(&ask("https://b.dev/x", true));
        assert!(!away.contains_key(header::AUTHORIZATION) && !away.contains_key("x-key"));
        assert_eq!(away["accept-language"], "de");
    }

    #[test]
    fn wrong_logins_and_headers_are_named() {
        assert!(Logins::new(&["a".to_owned()]).is_err());
        assert!(Logins::new(&["a b".to_owned()]).is_err());
        let wrong = [("a b".to_owned(), "c".to_owned())];
        assert!(headers(wrong.iter().map(|(name, value)| (name, value))).is_err());
    }
}
