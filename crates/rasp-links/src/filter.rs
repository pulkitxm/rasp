use std::net::IpAddr;

use regex::{Regex, RegexSet};
use url::{Host, Url};

use crate::settings::Settings;

const EXAMPLES: [&str; 4] = ["example.com", "example.org", "example.net", "example.edu"];
const RESERVED: [&str; 4] = [".test", ".example", ".invalid", ".localhost"];
const UNANSWERING: &str = "twitter.com";
const NAMES: [&str; 8] = [
    "schemas.openxmlformats.org",
    "schemas.microsoft.com",
    "schemas.zune.net",
    "www.w3.org/1999/xhtml",
    "www.w3.org/1999/xlink",
    "www.w3.org/2000/svg",
    "www.w3.org/2001/XMLSchema-instance",
    "ogp.me/ns#",
];
const REMOTE_CALLS: &str = "/xmlrpc.php";

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a setting of its own"
)]
pub(crate) struct Filter {
    includes: RegexSet,
    excludes: RegexSet,
    schemes: Vec<String>,
    leaves_private: bool,
    leaves_link_local: bool,
    leaves_loopback: bool,
    reads_mail: bool,
    remaps: Vec<(Regex, String)>,
}

pub(crate) fn patterns(setting: &str, given: &[String]) -> Result<RegexSet, String> {
    RegexSet::new(given).map_err(|error| format!("`{setting}` holds a wrong pattern: {error}"))
}

fn remap(rule: &str) -> Result<(Regex, String), String> {
    let mut parts = rule.split_whitespace();
    let (Some(from), Some(to), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "`remap` needs a pattern and an address, not `{rule}`"
        ));
    };
    let from =
        Regex::new(from).map_err(|error| format!("`remap` holds a wrong pattern: {error}"))?;
    Ok((from, to.to_owned()))
}

pub(crate) const fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private(),
        IpAddr::V6(ip) => ip.is_unique_local(),
    }
}

pub(crate) const fn is_link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unicast_link_local(),
    }
}

pub(crate) fn ip(url: &Url) -> Option<IpAddr> {
    match url.host()? {
        Host::Domain(_) => None,
        Host::Ipv4(ip) => Some(ip.into()),
        Host::Ipv6(ip) => Some(ip.into()),
    }
}

fn is_a_name(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        NAMES.iter().any(|name| rest.starts_with(name)) || rest.ends_with(REMOTE_CALLS)
    })
}

fn is_example(url: &Url) -> bool {
    if url.scheme() == "mailto" {
        return EXAMPLES.iter().any(|name| url.path().ends_with(name));
    }
    let Some(domain) = url.domain() else {
        return false;
    };
    let parent = domain.split_once('.').map(|(_, parent)| parent);
    EXAMPLES
        .iter()
        .any(|name| domain == *name || parent == Some(name))
        || RESERVED.iter().any(|end| domain.ends_with(end))
}

impl Filter {
    pub(crate) fn new(settings: &Settings, is_online: bool) -> Result<Self, String> {
        let private = settings.exclude_all_private == Some(true);
        let leaves = |one: Option<bool>| private || one == Some(true);
        Ok(Self {
            includes: patterns("include", &settings.include)?,
            excludes: patterns("exclude", &settings.exclude)?,
            schemes: if is_online {
                settings.scheme.clone()
            } else {
                vec!["file".to_owned()]
            },
            leaves_private: leaves(settings.exclude_private),
            leaves_link_local: leaves(settings.exclude_link_local),
            leaves_loopback: leaves(settings.exclude_loopback),
            reads_mail: settings.include_mail == Some(true),
            remaps: settings
                .remap
                .iter()
                .map(|rule| remap(rule))
                .collect::<Result<_, _>>()?,
        })
    }

    pub(crate) fn remapped(&self, url: &Url) -> Result<Option<Url>, String> {
        let Some((from, to)) = self
            .remaps
            .iter()
            .find(|(from, _)| from.is_match(url.as_str()))
        else {
            return Ok(None);
        };
        let new = from.replace_all(url.as_str(), to);
        Url::parse(&new)
            .map(Some)
            .map_err(|_| format!("Invalid remap pattern: the result `{new}` is not a valid URL"))
    }

    fn is_near(&self, url: &Url) -> bool {
        ip(url).is_some_and(|ip| {
            self.leaves_loopback && ip.is_loopback()
                || self.leaves_private && is_private(ip)
                || self.leaves_link_local && is_link_local(ip)
        }) || self.leaves_loopback && url.domain() == Some("localhost")
    }

    pub(crate) fn leaves_out(&self, url: &Url) -> bool {
        let scheme = url.scheme();
        if !self.schemes.is_empty() && !self.schemes.iter().any(|one| one == scheme)
            || self.is_near(url)
            || scheme == "mailto" && !self.reads_mail
            || scheme == "tel"
            || is_example(url)
            || url
                .domain()
                .is_some_and(|domain| domain.ends_with(UNANSWERING))
        {
            return true;
        }
        let text = url.as_str();
        if self.includes.is_match(text) {
            return false;
        }
        let leaves_the_rest = !self.includes.is_empty() && self.excludes.is_empty();
        leaves_the_rest || is_a_name(text) || self.excludes.is_match(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left_out(settings: &str, url: &str) -> bool {
        let settings: Settings = toml::from_str(settings).unwrap();
        let filter = Filter::new(&settings, true).unwrap();
        filter.leaves_out(&Url::parse(url).unwrap())
    }

    #[test]
    fn some_addresses_are_never_asked() {
        for url in [
            "https://example.com/a",
            "https://www.example.org",
            "http://a.b.test",
            "http://app.localhost",
            "https://twitter.com/a",
            "http://www.w3.org/2000/svg",
            "https://ogp.me/ns#article",
            "http://a.dev/blog/xmlrpc.php",
            "tel:123",
            "mailto:a@b.dev",
        ] {
            assert!(left_out("", url), "{url}");
        }
        for url in [
            "https://a.example.com.dev",
            "https://myexample.com",
            "https://a.dev",
            "http://127.0.0.1",
            "https://ogp.me/",
            "http://a.dev/www.w3.org/2000/svg",
        ] {
            assert!(!left_out("", url), "{url}");
        }
        assert!(left_out("include_mail = true", "mailto:a@example.com"));
        assert!(!left_out("include_mail = true", "mailto:a@b.dev"));
    }

    #[test]
    fn includes_win_over_excludes() {
        let both = "include = [\"a.dev/keep\"]\nexclude = [\"a.dev\"]";
        assert!(!left_out(both, "https://a.dev/keep"));
        assert!(left_out(both, "https://a.dev/x"));
        assert!(!left_out(both, "https://b.dev/x"));
        assert!(left_out("include = [\"a.dev\"]", "https://b.dev/x"));
        assert!(left_out("scheme = [\"https\"]", "http://a.dev"));
    }

    #[test]
    fn near_addresses_are_left_out_when_asked() {
        for (setting, url) in [
            ("exclude_loopback", "http://localhost:3000"),
            ("exclude_loopback", "http://[::1]/"),
            ("exclude_private", "http://192.168.1.1"),
            ("exclude_private", "http://[fd00::1]/"),
            ("exclude_link_local", "http://169.254.1.1"),
            ("exclude_all_private", "http://10.0.0.1"),
            ("exclude_all_private", "http://127.0.0.1"),
        ] {
            assert!(left_out(&format!("{setting} = true"), url), "{setting}");
            assert!(!left_out(&format!("{setting} = false"), url), "{setting}");
        }
    }

    #[test]
    fn addresses_are_rewritten() {
        let settings: Settings =
            toml::from_str("remap = [\"https://a.dev/(.*) http://localhost/$1\"]").unwrap();
        let filter = Filter::new(&settings, true).unwrap();
        let to = |url: &str| filter.remapped(&Url::parse(url).unwrap()).unwrap();
        assert_eq!(
            to("https://a.dev/x").unwrap().as_str(),
            "http://localhost/x"
        );
        assert!(to("https://b.dev/x").is_none());
        for wrong in ["remap = [\"a\"]", "remap = [\"( b\"]", "exclude = [\"(\"]"] {
            assert!(Filter::new(&toml::from_str(wrong).unwrap(), true).is_err());
        }
    }
}
