use std::path::Path;
use std::sync::LazyLock;

use linkify::{LinkFinder, LinkKind};
use quick_xml::Reader;
use quick_xml::events::Event;
use regex::Regex;

use crate::{html, markdown};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Markdown,
    Html,
    Css,
    Xml,
    Plain,
}

impl Kind {
    pub(crate) fn of(path: &Path) -> Self {
        let extension = path.extension().and_then(|end| end.to_str());
        match extension.unwrap_or_default().to_lowercase().as_str() {
            "markdown" | "mkdown" | "mkdn" | "mdwn" | "mdown" | "mdx" | "mkd" | "md" => {
                Self::Markdown
            }
            "htm" | "html" => Self::Html,
            "css" => Self::Css,
            "xml" => Self::Xml,
            _ => Self::Plain,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Raw {
    pub(crate) text: String,
    pub(crate) at: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Reads {
    pub(crate) verbatim: bool,
    pub(crate) wikilinks: bool,
}

pub(crate) fn links(kind: Kind, text: &str, reads: Reads) -> Vec<Raw> {
    match kind {
        Kind::Markdown => markdown::links(text, reads),
        Kind::Html => html::links(text, reads.verbatim),
        Kind::Css => css(text),
        Kind::Xml => xml(text),
        Kind::Plain => plain(text),
    }
}

static FINDER: LazyLock<LinkFinder> = LazyLock::new(LinkFinder::new);

pub(crate) fn plain(text: &str) -> Vec<Raw> {
    FINDER
        .links(text)
        .map(|link| Raw {
            text: link.as_str().to_owned(),
            at: link.start(),
        })
        .collect()
}

pub(crate) fn is_mail(text: &str) -> bool {
    static MAIL: LazyLock<LinkFinder> = LazyLock::new(|| {
        let mut finder = LinkFinder::new();
        _ = finder.kinds(&[LinkKind::Email]);
        finder
    });
    let address = text.strip_prefix("mailto:").unwrap_or(text);
    MAIL.links(text)
        .next()
        .is_some_and(|mail| mail.as_str() == address)
}

static CSS_URL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"url\s*\(\s*(?:"([^"]*)"|'([^']*)'|([^)]+))\s*\)"#).ok());

pub(crate) fn css(text: &str) -> Vec<Raw> {
    let found = CSS_URL.iter().flat_map(|url| url.captures_iter(text));
    found
        .filter_map(|url| {
            let at = url.get(0)?.start();
            let name = url.iter().skip(1).flatten().next()?.as_str().trim();
            (!name.is_empty()).then(|| Raw {
                text: name.to_owned(),
                at,
            })
        })
        .collect()
}

pub(crate) fn srcset(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest.trim_start_matches(|c: char| c == ',' || c.is_ascii_whitespace());
        let skipped = rest.len() - start.len();
        if rest
            .get(..skipped)
            .is_some_and(|skipped| skipped.contains(','))
        {
            return Vec::new();
        }
        if start.is_empty() {
            break;
        }
        let end = start
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(start.len());
        let (url, tail) = start.split_at_checked(end).unwrap_or((start, ""));
        let bare = url.trim_end_matches(',');
        if url.len() - bare.len() > 1 {
            return Vec::new();
        }
        found.push(bare);
        rest = after_descriptor(tail.trim_start_matches(|c: char| c.is_ascii_whitespace()));
    }
    found
}

fn after_descriptor(text: &str) -> &str {
    let mut in_parens = false;
    for (at, c) in text.char_indices() {
        match c {
            '(' => in_parens = true,
            ')' => in_parens = false,
            ',' if !in_parens => return text.get(at + 1..).unwrap_or_default(),
            _ => {}
        }
    }
    ""
}

fn xml(text: &str) -> Vec<Raw> {
    let mut reader = Reader::from_str(text);
    let mut found = Vec::new();
    let mut open: Option<Raw> = None;
    loop {
        let at = usize::try_from(reader.buffer_position()).unwrap_or_default();
        let Ok(event) = reader.read_event() else {
            break;
        };
        match event {
            Event::Start(tag) if matches!(tag.name().as_ref(), b"loc" | b"link") => {
                let at = usize::try_from(reader.buffer_position()).unwrap_or_default();
                let text = String::new();
                open = Some(Raw { text, at });
            }
            Event::Text(part) => {
                if let Some(raw) = &mut open {
                    raw.text.push_str(&String::from_utf8_lossy(&part));
                }
            }
            Event::CData(part) => {
                if let Some(raw) = &mut open {
                    raw.text.push_str(&String::from_utf8_lossy(&part));
                }
            }
            Event::GeneralRef(part) => {
                if let Some(raw) = &mut open {
                    let name = String::from_utf8_lossy(&part);
                    raw.text.push(if name == "amp" { '&' } else { ' ' });
                }
            }
            Event::End(tag) if matches!(tag.name().as_ref(), b"loc" | b"link") => {
                found.extend(open.take());
            }
            Event::Empty(tag) if tag.name().as_ref() == b"link" => {
                let hrefs = tag.attributes().flatten();
                for href in hrefs.filter(|attribute| attribute.key.as_ref() == b"href") {
                    let text = String::from_utf8_lossy(&href.value).replace("&amp;", "&");
                    found.push(Raw { text, at });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    for raw in &mut found {
        raw.text = raw.text.trim().to_owned();
    }
    found.retain(|raw| !raw.text.is_empty());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(found: &[Raw]) -> Vec<&str> {
        found.iter().map(|raw| raw.text.as_str()).collect()
    }

    #[test]
    fn sets_of_images_are_split_like_browsers_do() {
        for (given, wanted) in [
            ("a.png 1x, b.png 2x", &["a.png", "b.png"][..]),
            ("a.png", &["a.png"]),
            ("a,b.png 1x,c.png", &["a,b.png", "c.png"]),
            ("a.png calc(1px, 2px), b.png", &["a.png", "b.png"]),
            ("a.png,, b.png", &[]),
            (", a.png", &[]),
            ("", &[]),
        ] {
            assert_eq!(srcset(given), wanted, "{given}");
        }
    }

    #[test]
    fn style_sheets_name_files_in_three_ways() {
        let text = "a{background:url(a.png)}b{src: url( \"b.woff\" ) url('c.svg')}i{x:url()}";
        assert_eq!(texts(&css(text)), ["a.png", "b.woff", "c.svg"]);
    }

    #[test]
    fn sitemaps_and_feeds_name_pages() {
        let map = "<urlset><url><loc>https://a.dev/?a=1&amp;b=2</loc></url></urlset>";
        assert_eq!(texts(&xml(map)), ["https://a.dev/?a=1&b=2"]);
        let feed = "<rss><link>https://b.dev/</link><link href=\"https://c.dev/\"/><link/></rss>";
        let found = xml(feed);
        assert_eq!(texts(&found), ["https://b.dev/", "https://c.dev/"]);
        assert_eq!(found[1].at, feed.find("<link href").unwrap());
        assert_eq!(xml("<a><loc>x"), []);
    }

    #[test]
    fn plain_text_holds_web_links_and_addresses() {
        let found = plain("see https://a.dev/x. or mail a@b.dev, not www.c.dev");
        assert_eq!(texts(&found), ["https://a.dev/x", "a@b.dev"]);
        assert!(is_mail("a@b.dev") && is_mail("mailto:a@b.dev"));
        assert!(!is_mail("v2@1.5x") && !is_mail("https://a.dev/a@b.dev"));
    }

    #[test]
    fn the_name_of_a_file_says_how_it_is_read() {
        for (name, kind) in [
            ("a.MD", Kind::Markdown),
            ("a.htm", Kind::Html),
            ("a.txt", Kind::Plain),
            ("LICENSE", Kind::Plain),
            ("feed.xml", Kind::Xml),
            ("a.css", Kind::Css),
        ] {
            assert_eq!(Kind::of(Path::new(name)), kind, "{name}");
        }
    }
}
