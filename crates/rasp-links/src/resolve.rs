use std::path::{Component, Path, PathBuf};

use email_address::EmailAddress;
use url::{ParseError, Url};

use crate::Why;

#[derive(Debug)]
pub(crate) struct Bases {
    given: Option<Given>,
    root: Option<Url>,
}

#[derive(Debug)]
struct Given {
    origin: Url,
    page: Url,
}

fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = plain.pop(),
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

fn folder(path: &Path) -> Option<Url> {
    Url::from_directory_path(plain(path)).ok()
}

fn given(text: &str) -> Result<Given, String> {
    let wrong = |reason: &str| format!("`base_url` is `{text}`, but it must be {reason}");
    match Url::parse(text) {
        Ok(url) if url.scheme().len() > 1 => {
            let whole = "a web address or the absolute path of a folder";
            let origin = url.join("/").map_err(|_| wrong(whole))?;
            Ok(Given { origin, page: url })
        }
        _ => {
            let page = folder(Path::new(text))
                .ok_or_else(|| wrong("a web address or an absolute path"))?;
            let origin = page.clone();
            Ok(Given { origin, page })
        }
    }
}

impl Bases {
    pub(crate) fn new(
        root: &Path,
        base: Option<&str>,
        site: Option<&Path>,
    ) -> Result<Self, String> {
        let base = base.filter(|base| !base.is_empty());
        Ok(Self {
            given: base.map(given).transpose()?,
            root: site.and_then(|site| folder(&root.join(site))),
        })
    }

    pub(crate) fn folder(&self) -> Option<PathBuf> {
        self.given.as_ref()?.page.to_file_path().ok()
    }

    pub(crate) fn resolve(&self, page: &Url, text: &str) -> Result<Url, Why> {
        let text = text.trim_ascii_start();
        if text.is_empty() {
            let empty = "Empty URL found but a URL must not be empty";
            return Err(Why::Other(empty.to_owned()));
        }
        let mut url = self.join(page, text)?;
        if url.scheme() == "file"
            && let Ok(mut parts) = url.path_segments_mut()
        {
            _ = parts.pop_if_empty();
        }
        Ok(url)
    }

    fn join(&self, page: &Url, text: &str) -> Result<Url, Why> {
        let unusable = |error| Why::Other(format!("Cannot parse '{text}' into a URL: {error}"));
        let error = match Url::parse(text) {
            Ok(url) => return Ok(url),
            Err(error) => error,
        };
        if EmailAddress::is_valid(text)
            && let Ok(url) = Url::parse(&format!("mailto:{text}"))
        {
            return Ok(url);
        }
        if error != ParseError::RelativeUrlWithoutBase {
            return Err(unusable(error));
        }
        let page = self.given.as_ref().map_or(page, |given| &given.page);
        if page.scheme() != "file" {
            return page.join(text).map_err(unusable);
        }
        if text.starts_with("//") {
            return Url::parse(&format!("https:{text}")).map_err(unusable);
        }
        if !text.starts_with('/') {
            return page.join(text).map_err(unusable);
        }
        let origin = self.given.as_ref().map(|given| &given.origin);
        let root = self.root.as_ref().or(origin).ok_or(Why::NoSiteRoot)?;
        root.join(&format!(".{text}")).map_err(unusable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str) -> String {
        let root = if cfg!(windows) {
            "file:///C:"
        } else {
            "file://"
        };
        format!("{root}{path}")
    }

    fn resolve(base: Option<&str>, site: Option<&str>, text: &str) -> String {
        let root = Url::parse(&at("/p")).unwrap().to_file_path().unwrap();
        let bases = Bases::new(&root, base, site.map(Path::new)).unwrap();
        let page = Url::parse(&at("/p/docs/a.md")).unwrap();
        match bases.resolve(&page, text) {
            Ok(url) => url.to_string(),
            Err(why) => why.to_string(),
        }
    }

    #[test]
    fn links_start_at_the_page_the_site_or_the_base() {
        for (base, site, text, wanted) in [
            (None, None, "b.md#c", at("/p/docs/b.md#c")),
            (None, None, " ../b%20c.md", at("/p/b%20c.md")),
            (None, None, "sub/", at("/p/docs/sub")),
            (None, None, "#c", at("/p/docs/a.md#c")),
            (None, None, "//a.dev/x", "https://a.dev/x".into()),
            (None, None, "a@b.dev", "mailto:a@b.dev".into()),
            (None, None, "https://a.dev", "https://a.dev/".into()),
            (None, Some("site"), "/b.md", at("/p/site/b.md")),
            (None, Some("../q"), "/b.md", at("/q/b.md")),
            (
                Some("https://a.dev/x/y"),
                None,
                "b",
                "https://a.dev/x/b".into(),
            ),
            (
                Some("https://a.dev/x/"),
                Some("site"),
                "/b",
                "https://a.dev/b".into(),
            ),
        ] {
            assert_eq!(resolve(base, site, text), wanted, "{text}");
        }
    }

    #[test]
    fn links_that_lead_nowhere_say_why() {
        assert!(resolve(None, None, " ").starts_with("Empty URL found"));
        assert!(resolve(None, None, "http://").starts_with("Cannot parse 'http://' into a URL"));
        assert!(resolve(None, None, "/b.md").starts_with("Cannot resolve root-relative link"));
        assert!(Bases::new(Path::new("/p"), Some("docs"), None).is_err());
    }
}
