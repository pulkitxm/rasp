use std::sync::LazyLock;

use regex::Regex;
use url::Url;

static LINES: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^/[^/]+/[^/]+/blob/.+#L\d+(?:-L?\d+)?$").ok());

static MARKDOWN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^/([^/]+)/([^/]+)/blob/(.+\.(?:md|markdown)#.*)$").ok());

const PAGES_OF_GITHUB: [&str; 14] = [
    "about",
    "collections",
    "events",
    "explore",
    "features",
    "issues",
    "marketplace",
    "new",
    "notifications",
    "pricing",
    "pulls",
    "sponsors",
    "topics",
    "watching",
];

fn thumbnail(id: &str) -> Option<Url> {
    Url::parse(&format!("https://img.youtube.com/vi/{id}/0.jpg")).ok()
}

fn bare_host(url: &Url) -> &str {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}

pub(crate) fn wants_a_page(url: &Url) -> bool {
    bare_host(url) == "crates.io"
}

pub(crate) fn asked(url: &Url) -> Url {
    let instead = match bare_host(url) {
        "youtube.com" | "youtube-nocookie.com" => {
            let watched = url.query_pairs().find(|(name, _)| name == "v");
            let watched = watched.filter(|_| url.path() == "/watch");
            let id = watched.map(|(_, id)| id.into_owned());
            let id = id.or_else(|| Some(url.path().strip_prefix("/embed/")?.to_owned()));
            id.and_then(|id| thumbnail(&id))
        }
        "youtu.be" => {
            let id = url.path().trim_start_matches('/');
            (!id.is_empty()).then(|| thumbnail(id)).flatten()
        }
        "github.com" if url.scheme() == "https" => of_github(url),
        _ => None,
    };
    instead.unwrap_or_else(|| url.clone())
}

fn of_github(url: &Url) -> Option<Url> {
    let rest = format!("{}#{}", url.path(), url.fragment()?);
    if LINES.as_ref().is_some_and(|lines| lines.is_match(&rest)) {
        let mut whole = url.clone();
        whole.set_fragment(None);
        return Some(whole);
    }
    let parts = MARKDOWN.as_ref()?.captures(&rest)?;
    let (user, repository, file) = (parts.get(1)?, parts.get(2)?, parts.get(3)?);
    let raw = format!(
        "https://raw.githubusercontent.com/{}/{}/{}",
        user.as_str(),
        repository.as_str(),
        file.as_str()
    );
    Url::parse(&raw).ok()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    pub(crate) name: String,
    pub(crate) is_whole: bool,
}

pub(crate) fn repository(url: &Url) -> Option<Repository> {
    if !matches!(
        url.domain()?,
        "github.com" | "www.github.com" | "raw.githubusercontent.com"
    ) {
        return None;
    }
    let mut parts = url.path_segments()?;
    let owner = parts.next()?;
    let name = parts.next().filter(|name| !name.is_empty())?;
    if PAGES_OF_GITHUB.contains(&owner) {
        return None;
    }
    let name = name.strip_suffix(".git").unwrap_or(name);
    Some(Repository {
        name: format!("{owner}/{name}"),
        is_whole: parts.next().is_none_or(str::is_empty),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_pages_are_asked_elsewhere() {
        for (url, wanted) in [
            (
                "https://youtu.be/abc?t=3",
                "https://img.youtube.com/vi/abc/0.jpg",
            ),
            (
                "https://www.youtube.com/watch?x=1&v=abc",
                "https://img.youtube.com/vi/abc/0.jpg",
            ),
            (
                "https://www.youtube-nocookie.com/embed/abc",
                "https://img.youtube.com/vi/abc/0.jpg",
            ),
            (
                "https://www.youtube.com/@name",
                "https://www.youtube.com/@name",
            ),
            (
                "https://github.com/a/b/blob/main/x.rs#L3-L5",
                "https://github.com/a/b/blob/main/x.rs",
            ),
            (
                "https://github.com/a/b/blob/main/docs/x.md#part",
                "https://raw.githubusercontent.com/a/b/main/docs/x.md#part",
            ),
            (
                "https://github.com/a/b#readme",
                "https://github.com/a/b#readme",
            ),
            ("https://a.dev/watch?v=1", "https://a.dev/watch?v=1"),
        ] {
            assert_eq!(asked(&Url::parse(url).unwrap()).as_str(), wanted);
        }
    }

    #[test]
    fn repositories_are_known_by_name() {
        let of = |url: &str| {
            repository(&Url::parse(url).unwrap()).map(|found| (found.name, found.is_whole))
        };
        assert_eq!(
            of("https://github.com/a/b.git"),
            Some(("a/b".to_owned(), true))
        );
        assert_eq!(
            of("https://github.com/a/b/"),
            Some(("a/b".to_owned(), true))
        );
        assert_eq!(
            of("https://github.com/a/b/issues"),
            Some(("a/b".to_owned(), false))
        );
        assert_eq!(of("https://github.com/topics/b"), None);
        assert_eq!(of("https://github.com/a"), None);
        assert_eq!(of("https://a.dev/a/b"), None);
    }
}
