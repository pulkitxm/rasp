use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use sha2::{Digest as _, Sha256};
use url::Url;

use super::secret::Secret;
use crate::schema::fetch::tls;

const MOST_REDIRECTS: usize = 5;
const PRINT_WITHIN: Duration = Duration::from_secs(10);
const PRINT_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Headers(Vec<(String, Secret)>);

#[derive(Debug)]
pub(crate) struct AnotherSite {
    from: Url,
    pub(crate) to: Url,
}

impl std::fmt::Display for AnotherSite {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} redirects to another site, which rasp does not follow",
            self.from
        )
    }
}

impl std::error::Error for AnotherSite {}

impl std::fmt::Debug for Headers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_list()
            .entries(self.0.iter().map(|(name, _)| name))
            .finish()
    }
}

impl Headers {
    pub(crate) fn from_variables(
        given: &[String],
        read: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        given
            .iter()
            .map(|item| {
                let Some((name, variable)) = item.split_once('=') else {
                    bail!(
                        "--header-env takes NAME=VARIABLE, where VARIABLE is the environment variable that holds the value"
                    );
                };
                let (name, variable) = (name.trim(), variable.trim());
                if ureq::http::HeaderName::from_bytes(name.as_bytes()).is_err() {
                    bail!("the name given to --header-env is not a header name");
                }
                if variable.is_empty()
                    || !variable
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    bail!(
                        "--header-env {name}=... needs the name of an environment variable, not the value itself"
                    );
                }
                let value = read(variable).filter(|value| !value.is_empty()).ok_or_else(|| {
                    anyhow!("--header-env {name}: the environment variable it names is not set")
                })?;
                if ureq::http::HeaderValue::from_str(&value).is_err() {
                    bail!("--header-env {name}: the value cannot be sent as a header");
                }
                Ok((name.to_owned(), Secret(value)))
            })
            .collect::<Result<Vec<_>>>()
            .map(Self)
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        self.0
            .iter()
            .map(|(name, value)| (name.clone(), serde_json::Value::from(value.0.as_str())))
            .collect()
    }

    pub(crate) fn redact(&self, text: &str) -> String {
        self.0
            .iter()
            .fold(text.to_owned(), |text, (_, value)| value.hide(&text))
    }
}

pub(crate) fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

fn bare_host(url: &Url) -> Option<String> {
    url.host_str()
        .map(|host| host.trim_start_matches("www.").to_ascii_lowercase())
}

fn usual_or_same_port(one: &Url, other: &Url) -> bool {
    (one.port(), other.port()) == (None, None)
        || one.port_or_known_default() == other.port_or_known_default()
}

pub(crate) fn same_site(one: &Url, other: &Url) -> bool {
    bare_host(one).is_some() && bare_host(one) == bare_host(other) && usual_or_same_port(one, other)
}

pub(crate) fn sent_to(url: &Url) -> Vec<String> {
    let mut secure = url.clone();
    let upgraded = url.scheme() == "http" && url.port().is_none();
    let secure = (upgraded && secure.set_scheme("https").is_ok()).then(|| origin(&secure));
    std::iter::once(origin(url)).chain(secure).collect()
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .tls_config(tls())
            .timeout_global(Some(Duration::from_mins(1)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent(concat!("rasp/", env!("CARGO_PKG_VERSION")))
            .build()
            .into()
    })
}

pub(crate) fn print(url: &str) -> Option<String> {
    let mut response = agent()
        .get(url)
        .config()
        .http_status_as_error(false)
        .timeout_global(Some(PRINT_WITHIN))
        .build()
        .call()
        .ok()?;
    let mut hasher = Sha256::new();
    hasher.update(response.status().as_str());
    if let Some(location) = response.headers().get("location") {
        hasher.update(location.as_bytes());
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(PRINT_LIMIT)
        .read_to_vec()
        .ok()?;
    hasher.update(body);
    Some(crate::output::hex(&hasher.finalize()))
}

pub(crate) fn another_page(asked: &Url, shown: &Url) -> bool {
    let page = |url: &Url| {
        let key = super::pages::key(url.path());
        key.strip_suffix(".html").unwrap_or(&key).to_owned()
    };
    !same_site(asked, shown) || page(asked) != page(shown)
}

pub(crate) fn get(url: &Url, headers: &Headers, limit: u64) -> Result<Vec<u8>> {
    page(url, headers, limit).map(|(_, bytes)| bytes)
}

pub(crate) fn page(url: &Url, headers: &Headers, limit: u64) -> Result<(Url, Vec<u8>)> {
    let mut current = url.clone();
    for _ in 0..=MOST_REDIRECTS {
        let mut request = agent().get(current.as_str());
        for (name, value) in &headers.0 {
            request = request.header(name, &value.0);
        }
        let mut response = request
            .call()
            .map_err(|error| anyhow!("{}", headers.redact(&error.to_string())))
            .with_context(|| format!("cannot fetch {current}"))?;
        if !response.status().is_redirection() {
            let bytes = response
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .with_context(|| format!("cannot read {current}"))?;
            return Ok((current, bytes));
        }
        let next = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .and_then(|location| current.join(location).ok())
            .ok_or_else(|| anyhow!("{current} redirects to nowhere"))?;
        if !same_site(&current, &next) {
            return Err(AnotherSite {
                from: current,
                to: next,
            }
            .into());
        }
        let same_server =
            current.host_str() == next.host_str() && usual_or_same_port(&current, &next);
        if !headers.is_empty() && current.scheme() == "https" && next.scheme() != "https" {
            bail!(
                "{current} redirects to plain http, where rasp does not send the --header-env values"
            );
        }
        if !headers.is_empty() && !same_server {
            bail!(
                "{current} redirects to {}, where rasp does not send the --header-env values; audit that address",
                origin(&next)
            );
        }
        current = next;
    }
    bail!("{url} redirects more than {MOST_REDIRECTS} times")
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{Headers, same_site, sent_to};

    fn headers(given: &str) -> anyhow::Result<Headers> {
        Headers::from_variables(&[given.to_owned()], &|name| match name {
            "SECRET" => Some("s3\"cret".to_owned()),
            "BROKEN" => Some("a\nb".to_owned()),
            "EMPTY" => Some(String::new()),
            _ => None,
        })
    }

    #[test]
    fn header_values_come_from_the_environment_and_never_show() {
        let found = headers("x-bypass=SECRET").unwrap();
        assert_eq!(found.json().to_string(), r#"{"x-bypass":"s3\"cret"}"#);
        assert_eq!(format!("{found:?}"), r#"["x-bypass"]"#);
        assert_eq!(
            found.redact(r#"sent s3"cret and {"x-bypass":"s3\"cret"}"#),
            r#"sent *** and {"x-bypass":"***"}"#
        );
        for (given, expected) in [
            ("x-bypass", "NAME=VARIABLE"),
            ("x-bypass=UNSET", "it names is not set"),
            ("x-bypass=EMPTY", "it names is not set"),
            ("x-bypass=BROKEN", "value cannot be sent"),
            ("x bypass=SECRET", "not a header name"),
        ] {
            let error = headers(given).unwrap_err().to_string();
            assert!(error.contains(expected), "{given}: {error}");
        }
        for pasted in ["x-bypass=pa55-word!", "x-bypass=pa55word"] {
            let error = headers(pasted).unwrap_err().to_string();
            assert!(!error.contains("pa55"), "{error}");
        }
    }

    #[test]
    fn www_and_the_scheme_do_not_make_another_site() {
        let url = |text: &str| Url::parse(text).unwrap();
        assert!(same_site(
            &url("http://a.test/"),
            &url("https://www.a.test/x")
        ));
        assert!(!same_site(
            &url("https://a.test/"),
            &url("https://b.a.test/")
        ));
        assert!(!same_site(&url("data:x"), &url("data:x")));
        assert!(!same_site(
            &url("http://a.test:8080/"),
            &url("http://a.test:9090/")
        ));
        assert!(!same_site(
            &url("https://a.test/"),
            &url("https://a.test:8443/")
        ));
    }

    #[test]
    fn headers_go_to_the_audited_origin_and_its_https_upgrade() {
        let to = |text: &str| sent_to(&Url::parse(text).unwrap());
        assert_eq!(to("https://a.test/x"), ["https://a.test"]);
        assert_eq!(to("http://a.test/x"), ["http://a.test", "https://a.test"]);
        assert_eq!(to("http://a.test:8080/"), ["http://a.test:8080"]);
    }
}
