use std::io::Read as _;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};

use super::config::Check;

const COMMIT: &str = concat!("{", "commit", "}");
const ASK_EVERY: Duration = Duration::from_secs(2);
const LONGEST_ANSWER: Duration = Duration::from_secs(20);
const LONGEST_LOOK: Duration = Duration::from_secs(5);
const MOST_READ: u64 = 16 * 1024 * 1024;

pub(crate) fn address(text: &str) -> Result<()> {
    let url = url::Url::parse(text).with_context(|| format!("`{text}` is not an address"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        bail!("`{text}` is not an address that starts with http:// or https://");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("an address may hold no user and no password");
    }
    Ok(())
}

fn is_local(text: &str) -> bool {
    url::Url::parse(text).is_ok_and(|url| match url.host() {
        Some(url::Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback() || ip.is_unspecified(),
        None => false,
    })
}

fn ask(address: &str, limit: Duration, follows: bool) -> Result<(u16, String)> {
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(if follows { 10 } else { 0 })
        .max_redirects_will_error(false)
        .timeout_global(Some(limit))
        .user_agent(concat!("rasp/", env!("CARGO_PKG_VERSION")));
    if address.starts_with("https:") {
        config = config.tls_config(crate::schema::fetch::tls());
    }
    if is_local(address) {
        config = config.proxy(None);
    }
    let agent = crate::schema::resolve::agent(config.build());
    let mut answer = agent
        .get(address)
        .header("Cache-Control", "no-cache")
        .call()?;
    let status = answer.status().as_u16();
    let mut body = Vec::new();
    _ = answer
        .body_mut()
        .as_reader()
        .take(MOST_READ)
        .read_to_end(&mut body)?;
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

pub(crate) fn answers(address: &str) -> bool {
    ask(address, LONGEST_LOOK, false).is_ok_and(|(status, _)| status < 500)
}

pub(crate) fn filled(text: &str, commit: &str) -> String {
    text.replace(COMMIT, commit)
}

pub(crate) fn wait_for(wanted: &Check, commit: &str) -> Result<()> {
    let address = filled(&wanted.url, commit);
    let text = wanted.text.as_ref().map(|text| filled(text, commit));
    let limit = Duration::from_secs(wanted.timeout);
    let started = Instant::now();
    let follows = !(300..400).contains(&wanted.status);
    loop {
        let left = limit.saturating_sub(started.elapsed());
        let patience = left.clamp(Duration::from_secs(1), LONGEST_ANSWER);
        let why = match ask(&address, patience, follows) {
            Ok((status, _)) if status != wanted.status => {
                format!("answered {status} instead of {}", wanted.status)
            }
            Ok((_, body)) => match &text {
                Some(text) if !body.contains(text.as_str()) => {
                    format!("answered {}, but without the text `{text}`", wanted.status)
                }
                _ => return Ok(()),
            },
            Err(error) => format!("did not answer: {error:#}"),
        };
        let left = limit.saturating_sub(started.elapsed());
        if left.is_zero() {
            bail!("{address} {why}, for {} seconds", wanted.timeout);
        }
        std::thread::sleep(left.min(ASK_EVERY));
    }
}

#[cfg(test)]
mod tests {
    use super::{address, is_local};

    #[test]
    fn an_address_is_a_plain_web_address() {
        assert!(address("https://example.com/a?b").is_ok(), "a page");
        assert!(address("http://localhost:3000").is_ok(), "a local server");
        for bad in [
            "example.com",
            "ftp://example.com",
            "http://",
            "localhost:3000",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
        assert!(address("https://user:pass@example.com").is_err(), "secrets");
    }

    #[test]
    fn a_local_address_needs_no_proxy() {
        for local in [
            "http://localhost:1",
            "http://127.0.0.1",
            "http://[::1]:8080/",
        ] {
            assert!(is_local(local), "{local}");
        }
        assert!(!is_local("https://localhost.example.com"), "not local");
    }
}
