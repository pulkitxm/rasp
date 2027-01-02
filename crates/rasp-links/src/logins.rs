use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use ureq::http::HeaderValue;
use url::{Host, Url};

const SETTING: &str = "basic_auth";

#[derive(Debug)]
struct Place {
    scheme: Option<Regex>,
    host: Regex,
    path: Regex,
}

#[derive(Debug, Default)]
pub(crate) struct Logins(Vec<(Place, HeaderValue)>);

fn compiled(start: &str, pattern: &str, end: &str) -> Result<Regex, String> {
    Regex::new(pattern)
        .and_then(|_| Regex::new(&format!("{start}(?:{pattern}){end}")))
        .map_err(|error| format!("`{SETTING}` holds a wrong pattern: {error}"))
}

fn whole(pattern: &str) -> Result<Regex, String> {
    compiled("(?i)^", pattern, "$")
}

fn outside_of_classes(pattern: &str) -> impl Iterator<Item = (usize, char)> {
    let mut is_escaped = false;
    let mut is_class = false;
    pattern.char_indices().filter(move |(_, letter)| {
        if std::mem::take(&mut is_escaped) {
            return false;
        }
        match letter {
            '\\' => is_escaped = true,
            '[' => is_class = true,
            ']' => is_class = false,
            _ => return !is_class,
        }
        false
    })
}

fn split_host(pattern: &str) -> Option<(&str, &str)> {
    let mut groups = Vec::new();
    for (at, letter) in outside_of_classes(pattern) {
        match (letter, groups.as_slice()) {
            ('(', _) => groups.push(at),
            (')', _) => _ = groups.pop(),
            ('/', []) => return pattern.split_at_checked(at),
            ('/', [group]) => {
                let is_first = matches!(pattern.get(*group..at), Some("(" | "(?:"));
                return pattern.split_at_checked(*group).filter(|_| is_first);
            }
            ('/', _) => return None,
            _ => {}
        }
    }
    Some((pattern, ""))
}

fn without_group(pattern: &str) -> &str {
    let inner = pattern
        .strip_prefix("(?:")
        .or_else(|| pattern.strip_prefix('('))
        .and_then(|rest| rest.strip_suffix(')'));
    let is_one = |inner: &&str| !outside_of_classes(inner).any(|(_, c)| matches!(c, '(' | ')'));
    inner.filter(is_one).unwrap_or(pattern)
}

fn split_scheme(pattern: &str) -> (Option<&str>, &str) {
    let Some((scheme, rest)) = pattern.split_once("://") else {
        return (None, pattern);
    };
    let grouped = scheme
        .strip_prefix("(?:")
        .or_else(|| scheme.strip_prefix('('))
        .zip(rest.strip_prefix(')'));
    match grouped {
        Some((_, rest)) if rest.starts_with('?') => (None, rest.trim_start_matches('?')),
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (Some(scheme), rest),
    }
}

fn with_plain_dots(pattern: &str) -> String {
    let mut text = String::new();
    let mut from = 0;
    for (at, _) in outside_of_classes(pattern).filter(|(_, letter)| *letter == '.') {
        let (before, after) = (pattern.get(from..at), pattern.get(at..));
        text.push_str(before.unwrap_or_default());
        let after = after.and_then(|after| after.chars().nth(1));
        let is_repeated = after.is_some_and(|after| matches!(after, '*' | '+' | '?' | '{'));
        text.push_str(if is_repeated { "." } else { "\\." });
        from = at + 1;
    }
    text.push_str(pattern.get(from..).unwrap_or_default());
    text
}

fn host(pattern: &str) -> Result<Regex, String> {
    let name = pattern.strip_suffix('$').unwrap_or(pattern);
    let plain = name.replace("\\.", ".");
    let (address, port) = match plain.rsplit_once(':') {
        Some((address, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => {
            (address, format!(":{port}"))
        }
        _ => (plain.as_str(), String::new()),
    };
    match Host::parse(address) {
        Ok(known) if matches!(known, Host::Ipv6(_)) || !name.is_ascii() => {
            whole(&format!("{}{port}", regex::escape(&known.to_string())))
        }
        _ => whole(&with_plain_dots(name)),
    }
}

impl Place {
    fn new(pattern: &str) -> Result<Self, String> {
        let wrong = || {
            format!(
                "`{SETTING}` needs one address such as `https://a.dev/docs`, without a query and without a group around its host, not `{pattern}`"
            )
        };
        let plain = pattern.replace("\\/", "/");
        let plain = plain.strip_prefix('^').unwrap_or(&plain);
        let plain = without_group(plain.strip_suffix('$').unwrap_or(plain));
        let (scheme, rest) = split_scheme(plain.strip_prefix('^').unwrap_or(plain));
        let (name, path) = split_host(rest).ok_or_else(wrong)?;
        if name.is_empty() || rest.contains("://") || path.contains("\\?") {
            return Err(wrong());
        }
        let any_path = [".*", ".+"].iter().find_map(|end| name.strip_suffix(end));
        let host = match any_path.filter(|name| !name.is_empty() && path.is_empty()) {
            Some(name) => whole(&format!("{}(?::\\d+)?", with_plain_dots(name)))?,
            None => host(name)?,
        };
        Ok(Self {
            scheme: scheme.map(whole).transpose()?,
            host,
            path: compiled("^", path, "")?,
        })
    }

    fn holds(&self, url: &Url) -> bool {
        let name = url.host_str().unwrap_or_default();
        let port = url.port_or_known_default().unwrap_or_default();
        let is_scheme = |scheme: &Regex| scheme.is_match(url.scheme());
        let may_lack_the_port = self.scheme.is_none() || url.port().is_none();
        let is_host = may_lack_the_port && self.host.is_match(name)
            || self.host.is_match(&format!("{name}:{port}"));
        self.scheme.as_ref().is_none_or(is_scheme) && is_host && self.path.is_match(url.path())
    }
}

impl Logins {
    pub(crate) fn new(given: &[String]) -> Result<Self, String> {
        let mut logins = Vec::new();
        for rule in given {
            let mut parts = rule.split_whitespace();
            let (Some(pattern), Some(login), None) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(format!("`{SETTING}` needs a pattern and a `name:password`"));
            };
            if !login.contains(':') {
                return Err(format!(
                    "`{SETTING}` needs a `name:password` after the pattern"
                ));
            }
            let value = HeaderValue::from_str(&format!("Basic {}", STANDARD.encode(login)));
            let mut value = value.map_err(|error| error.to_string())?;
            value.set_sensitive(true);
            logins.push((Place::new(pattern)?, value));
        }
        Ok(Self(logins))
    }

    pub(crate) fn of(&self, url: &Url) -> Option<&HeaderValue> {
        let found = self.0.iter().find(|(place, _)| place.holds(url));
        found.map(|(_, value)| value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_sent(pattern: &str, url: &str) -> bool {
        let logins = Logins::new(&[format!("{pattern} me:pass")]).unwrap();
        logins.of(&Url::parse(url).unwrap()).is_some()
    }

    #[test]
    fn a_login_goes_to_its_own_host_only() {
        for (pattern, url, wanted) in [
            ("https://a.dev/", "https://a.dev/", true),
            ("https://a.dev/", "https://a.dev/x?y", true),
            ("https://a.dev/", "https://a.dev:443/x", true),
            ("https://A.dev", "https://a.dev/x", true),
            ("^https://a\\.dev/", "https://a.dev/x", true),
            ("https:\\/\\/a\\.dev\\/docs", "https://a.dev/docs/x", true),
            ("https?://a.dev/docs", "http://a.dev/docs", true),
            ("https://a.dev/docs", "https://a.dev/x", false),
            ("https://a.dev/docs", "https://a.dev/x?/docs", false),
            ("https://a.dev/docs", "https://a.dev/x/docs", false),
            ("https://a.dev/", "https://evil.dev/?https://a.dev/", false),
            ("https://a.dev/", "https://evil.dev/https://a.dev/", false),
            ("https://a.dev/", "https://evil.dev/#https://a.dev/", false),
            ("https://a.dev/", "https://a.dev@evil.dev/", false),
            ("https://a.dev", "https://a.dev.evil.dev/", false),
            ("https://a.dev", "https://aadev/", false),
            ("https://api.a.dev/", "https://api-a.dev/", false),
            ("https://a.dev/", "http://a.dev/", false),
            ("https://a.dev/", "https://a.dev:8443/", false),
            ("https://a.dev:8443/", "https://a.dev:8443/", true),
            ("https://a.dev:443/", "https://a.dev/", true),
            ("https://a.dev:\\d+/", "https://a.dev:81/", true),
            ("https://.*\\.a\\.dev/", "https://x.a.dev/", true),
            ("https://.*\\.a\\.dev/", "https://evil.dev/x.a.dev/", false),
            ("https://[^/]+\\.a\\.dev/", "https://x.a.dev/", true),
            ("https://\\S+\\.a\\.dev/", "https://x.a.dev/", true),
            ("a.dev", "http://a.dev:3000/x", true),
            ("a.dev", "https://evil.dev/a.dev", false),
            ("a.dev", "https://evil.dev/?a.dev", false),
            ("a.dev", "https://b-a.dev/", false),
            ("http://[::1]:3000/", "http://[::1]:3000/", true),
            ("http://[::1]/", "http://[::1]/x", true),
            ("https://größe.dev/", "https://größe.dev/x", true),
            ("https://größe.dev:81/", "https://größe.dev:81/x", true),
            ("https://größe\\.dev/", "https://größe.dev/x", true),
            ("^https://a\\.dev(/.*)?$", "https://a.dev/x", true),
            ("https://a\\.dev(?:/|$)", "https://a.dev/x", true),
            ("https://a\\.dev(?:/|$)", "https://a.dev.evil.dev/", false),
            ("^(https://a\\.dev/.*)$", "https://a.dev/x", true),
            (
                "^(https://a\\.dev/.*)$",
                "https://evil.dev/?https://a.dev/",
                false,
            ),
            ("(https?://)?a\\.dev", "https://a.dev/x", true),
            ("(https?://)a\\.dev", "ftp://a.dev/x", false),
            ("https://a.dev.*", "https://a.dev/x", true),
            ("https://a.dev.*", "https://a.dev:81/x", true),
            ("https://a.dev.*", "https://a.dev.evil.dev/", false),
            (".*a.dev.*", "https://x.a.dev/y", true),
            (".*", "https://a.dev/x", true),
        ] {
            assert_eq!(is_sent(pattern, url), wanted, "`{pattern}` for {url}");
        }
    }

    #[test]
    fn the_first_login_that_fits_is_sent() {
        let logins = ["https://a.dev/x b:c", "https://a.dev/ d:e"].map(str::to_owned);
        let logins = Logins::new(&logins).unwrap();
        let sent = |url: &str| logins.of(&Url::parse(url).unwrap()).cloned().unwrap();
        assert_eq!(sent("https://a.dev/x"), "Basic Yjpj");
        assert_eq!(sent("https://a.dev/y"), "Basic ZDpl");
    }

    #[test]
    fn wrong_logins_are_named() {
        for wrong in [
            "a",
            "a b",
            "a b:c d",
            "( b:c",
            "a)|(.* b:c",
            "/docs b:c",
            "https:// b:c",
            "https://a.dev/|https://b.dev/ c:d",
            "(https://a.dev|https://b.dev) c:d",
            "https://(a.dev/x|b.dev) c:d",
            "https://a.dev/x\\?id=1 c:d",
        ] {
            let told = Logins::new(&[wrong.to_owned()]).unwrap_err();
            assert!(told.starts_with("`basic_auth` "), "{wrong}: {told}");
        }
    }
}
