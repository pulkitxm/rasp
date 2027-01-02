use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd, TextMergeWithOffset};
use regex::Regex;

use crate::extract::{Raw, Reads, plain};
use crate::html::{self, Anchor};

const EXTENSIONS: Options = Options::ENABLE_HEADING_ATTRIBUTES
    .union(Options::ENABLE_MATH)
    .union(Options::ENABLE_WIKILINKS)
    .union(Options::ENABLE_FOOTNOTES);

const CONTENTS: [&str; 2] = ["_TOC_", "TOC"];

struct Page<'a> {
    text: &'a str,
    reads: Reads,
    links: Vec<Raw>,
    in_label: bool,
    in_taken_link: bool,
    in_code: bool,
    block: Option<Raw>,
}

fn shifted(links: Vec<Raw>, by: usize) -> impl Iterator<Item = Raw> {
    links.into_iter().map(move |raw| Raw {
        at: raw.at + by,
        ..raw
    })
}

fn may_hold_links(text: &str) -> bool {
    let starts_one = |byte| matches!(byte, b']' | b'<' | b'@' | b'&' | b'\\');
    text.bytes().any(starts_one) || text.contains("://")
}

impl Page<'_> {
    fn take(&mut self, text: &str, at: usize) {
        let text = text.to_owned();
        self.links.push(Raw { text, at });
    }

    fn open_link(&mut self, kind: LinkType, target: &str, span: &Range<usize>) {
        match kind {
            LinkType::Autolink | LinkType::Email => {
                self.in_taken_link = true;
                self.links.extend(shifted(plain(target), span.start + 1));
            }
            LinkType::WikiLink { has_pothole } => {
                if !self.reads.wikilinks {
                    return;
                }
                self.in_taken_link = true;
                let named = target.split('|').next().filter(|_| has_pothole);
                let page = named.unwrap_or(target).split('#').next();
                if let Some(page) = page.filter(|page| !page.is_empty())
                    && !CONTENTS.contains(&target)
                {
                    self.take(page, span.start + 2);
                }
            }
            LinkType::Inline
            | LinkType::Reference
            | LinkType::ReferenceUnknown
            | LinkType::Collapsed
            | LinkType::CollapsedUnknown
            | LinkType::Shortcut
            | LinkType::ShortcutUnknown => {
                self.in_label = true;
                self.take(target, span.start);
            }
        }
    }

    fn html(&mut self, html: &str, at: usize) {
        let found = html::links(html, self.reads.verbatim);
        self.links.extend(shifted(found, at));
    }

    fn text(&mut self, text: &str, span: &Range<usize>) {
        let is_read = self.reads.verbatim || !self.in_label && !self.in_code;
        if !self.in_taken_link && is_read {
            self.links.extend(shifted(plain(text), span.start));
        }
    }

    fn read(&mut self) {
        let events = Parser::new_ext(self.text, EXTENSIONS).into_offset_iter();
        for (event, span) in TextMergeWithOffset::new(events) {
            match event {
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }) => self.open_link(link_type, &dest_url, &span),
                Event::End(TagEnd::Link) => {
                    self.in_label = false;
                    self.in_taken_link = false;
                }
                Event::Start(Tag::Image { dest_url, .. }) => self.take(&dest_url, span.start),
                Event::Start(Tag::CodeBlock(_)) => self.in_code = true,
                Event::End(TagEnd::CodeBlock) => self.in_code = false,
                Event::Text(text) => self.text(&text, &span),
                Event::Start(Tag::HtmlBlock) => {
                    let text = String::new();
                    let at = span.start;
                    self.block = Some(Raw { text, at });
                }
                Event::End(TagEnd::HtmlBlock) => {
                    if let Some(block) = self.block.take() {
                        self.html(&block.text, block.at);
                    }
                }
                Event::Html(html) => match &mut self.block {
                    Some(block) => block.text.push_str(&html),
                    None => self.html(&html, span.start),
                },
                Event::InlineHtml(html) => self.html(&html, span.start),
                Event::Code(code) if self.reads.verbatim => {
                    self.links.extend(shifted(plain(&code), span.start + 1));
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn links(text: &str, reads: Reads) -> Vec<Raw> {
    if !may_hold_links(text) {
        return Vec::new();
    }
    let mut page = Page {
        text,
        reads,
        links: Vec::new(),
        in_label: false,
        in_taken_link: false,
        in_code: false,
        block: None,
    };
    page.read();
    page.links
}

fn slug(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            '_' | '-' => Some(c),
            _ if c.is_alphanumeric() => Some(c),
            _ => c.is_whitespace().then_some('-'),
        })
        .collect()
}

static KEPT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[\p{M}\p{Nd}\p{Pc}]").ok());

fn slug_of_github(title: &str) -> Option<String> {
    let kept_too = KEPT.as_ref()?;
    let mut place = [0; 4];
    let title = title.to_lowercase();
    let kept = title.chars().filter_map(|c| match c {
        ' ' => Some('-'),
        '-' => Some(c),
        _ if c.is_ascii_alphanumeric() || c == '_' || c.is_alphabetic() => Some(c),
        _ if c.is_ascii() => None,
        _ => kept_too.is_match(c.encode_utf8(&mut place)).then_some(c),
    });
    Some(kept.collect())
}

#[derive(Default)]
struct Anchors {
    ids: HashSet<String>,
    seen: HashMap<String, usize>,
    of_github: HashMap<String, usize>,
    title: Option<String>,
    shown: String,
    images: usize,
}

impl Anchors {
    fn open(&mut self) {
        self.title = Some(String::new());
        self.shown.clear();
    }

    fn push(&mut self, text: &str) {
        if let Some(title) = &mut self.title {
            title.push_str(text);
            self.show(text);
        }
    }

    fn show(&mut self, text: &str) {
        if self.title.is_some() && self.images == 0 {
            self.shown.push_str(text);
        }
    }

    fn close(&mut self) {
        let Some(title) = self.title.take() else {
            return;
        };
        let shown = std::mem::take(&mut self.shown);
        self.name(&title, &shown);
    }

    fn name(&mut self, title: &str, shown: &str) {
        if !shown.trim().is_empty()
            && let Some(id) = slug_of_github(shown)
        {
            _ = self.ids.insert(next_id(&mut self.of_github, id));
        }
        if !title.trim().is_empty() {
            _ = self.ids.insert(next_id(&mut self.seen, slug(title)));
        }
    }

    fn html(&mut self, html: &str) {
        for anchor in html::anchors(html) {
            match anchor {
                Anchor::Id(id) => _ = self.ids.insert(id),
                Anchor::HeadingStart => self.open(),
                Anchor::Text(text) => self.push(&text),
                Anchor::HeadingEnd => {
                    let title = self.title.take().unwrap_or_default();
                    self.title = Some(title.trim().to_owned());
                    self.shown = self.shown.trim().to_owned();
                    self.close();
                }
            }
        }
    }
}

fn next_id(seen: &mut HashMap<String, usize>, slug: String) -> String {
    let mut count = seen.get(&slug).copied().unwrap_or_default();
    let mut id = slug.clone();
    while seen.contains_key(&id) {
        count += 1;
        id = format!("{slug}-{count}");
    }
    _ = seen.insert(slug, count);
    _ = seen.entry(id.clone()).or_default();
    id
}

fn braces_in(end: &str) -> &str {
    let past = end.rfind('}').map_or(0, |at| at + 1);
    end.get(..past).unwrap_or_default()
}

pub(crate) fn anchors(text: &str, is_mdx: bool) -> HashSet<String> {
    let mut found = Anchors::default();
    let mut block = String::new();
    let mut told = 0;
    for (event, range) in Parser::new_ext(text, EXTENSIONS).into_offset_iter() {
        if !matches!(event, Event::Start(_) | Event::End(TagEnd::Heading(_))) {
            told = range.end;
        }
        match event {
            Event::Start(Tag::Heading { id, .. }) => {
                told = range.start;
                found.ids.extend(id.map(|id| id.to_string()));
                found.open();
            }
            Event::End(TagEnd::Heading(_)) => {
                let mut end = text.get(told..range.end).unwrap_or_default();
                if told == range.start {
                    end = end.trim_start_matches(['#', ' ', '\t']);
                }
                if !is_mdx {
                    found.show(braces_in(end));
                }
                found.close();
            }
            Event::Start(Tag::Image { .. }) => found.images += 1,
            Event::End(TagEnd::Image) => found.images = found.images.saturating_sub(1),
            Event::Text(text) | Event::Code(text) => found.push(&text),
            Event::InlineMath(text) | Event::DisplayMath(text) => found.show(&text),
            Event::Html(html) => block.push_str(&html),
            Event::End(TagEnd::HtmlBlock) => found.html(&std::mem::take(&mut block)),
            Event::InlineHtml(html) => found.html(&html),
            _ => {}
        }
    }
    let mut ids = found.ids;
    named_by_hand(text, is_mdx, &mut ids);
    ids
}

static NAMED_IN_COMMENT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{\s*/\*\s*#?([^\s*]+)\s*\*/\s*\}").ok());

static MARKUP: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)|<[^>]*>|\{[^}]*\}").ok());

fn named_by_hand(text: &str, is_mdx: bool, ids: &mut HashSet<String>) {
    if !is_mdx && !text.contains("/*") {
        return;
    }
    let mut titles = Anchors::default();
    let mut fence: Option<&str> = None;
    for line in text.lines().map(str::trim_start) {
        let ticks = line.len() - line.trim_start_matches(['`', '~']).len();
        if let Some(open) = fence {
            if line.starts_with(open) {
                fence = None;
            }
            continue;
        }
        if ticks >= 3 {
            fence = line.get(..ticks);
            continue;
        }
        let title = line.trim_start_matches('#');
        if title.len() == line.len() || !title.starts_with([' ', '\t']) {
            continue;
        }
        let comment = NAMED_IN_COMMENT.as_ref();
        if let Some(id) = comment.and_then(|comment| comment.captures(title)?.get(1)) {
            _ = titles.ids.insert(id.as_str().to_lowercase());
        } else if is_mdx && let Some(markup) = MARKUP.as_ref() {
            let title = markup.replace_all(title, "$1");
            let title = title.trim().trim_end_matches('#').trim_end();
            titles.name(title, title);
        }
    }
    ids.extend(titles.ids);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, reads: Reads) -> Vec<(String, usize)> {
        links(text, reads)
            .into_iter()
            .map(|raw| (raw.text, raw.at))
            .collect()
    }

    fn texts(text: &str) -> Vec<String> {
        let found = found(text, Reads::default());
        found.into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn every_way_to_write_a_link_is_read() {
        let text = "[a](a.md) ![b](b.png) [c][ref] [ref] <https://d.dev> <e@f.dev> https://g.dev\n\n[ref]: r.md\n";
        assert_eq!(
            found(text, Reads::default()),
            [
                ("a.md", 0),
                ("b.png", 10),
                ("r.md", 22),
                ("r.md", 31),
                ("https://d.dev", 38),
                ("e@f.dev", 54),
                ("https://g.dev", 63),
            ]
            .map(|(text, at)| (text.to_owned(), at))
        );
        assert_eq!(texts("[https://a.dev](b.md)"), ["b.md"]);
        assert_eq!(texts("[![x](a.svg)](b.md)"), ["b.md", "a.svg"]);
    }

    #[test]
    fn code_is_not_read_unless_asked() {
        let text = "`https://a.dev`\n\n```\n[b](b.md) https://b.dev\n```\n\n    https://c.dev\n\n<!-- [d](d.md) https://d.dev -->\n";
        assert_eq!(texts(text), Vec::<String>::new());
        let all = Reads {
            verbatim: true,
            wikilinks: false,
        };
        assert_eq!(
            found(text, all),
            [
                ("https://a.dev", 1),
                ("https://b.dev", 31),
                ("https://c.dev", 54)
            ]
            .map(|(text, at)| (text.to_owned(), at))
        );
    }

    #[test]
    fn html_inside_a_page_is_read() {
        let text = "x <a href=\"a.md\">a</a>\n\n<p>\n<img\n  src=\"b.png\">\n</p>\n";
        assert_eq!(
            found(text, Reads::default()),
            [("a.md".to_owned(), 11), ("b.png".to_owned(), 40)]
        );
    }

    #[test]
    fn wikilinks_name_a_page() {
        let wiki = Reads {
            verbatim: false,
            wikilinks: true,
        };
        let text = "[[a]] [[b|text]] [[c#part]] [[TOC]]";
        assert_eq!(
            found(text, wiki),
            [("a", 2), ("b", 8), ("c", 19)].map(|(text, at)| (text.to_owned(), at))
        );
        assert_eq!(texts(text), Vec::<String>::new());
    }

    fn ids(text: &str, is_mdx: bool) -> Vec<String> {
        let mut ids: Vec<_> = anchors(text, is_mdx).into_iter().collect();
        ids.sort();
        ids
    }

    #[test]
    fn headings_are_named_as_on_github() {
        for (text, wanted) in [
            ("# Some `code` & more\n", &["some-code--more"][..]),
            ("Title\n===\n", &["title"]),
            ("# A\n# A\n# A-1\n# A\n", &["a", "a-1", "a-1-1", "a-2"]),
            ("# Größe 你好_x\n", &["größe-你好_x"]),
            ("# [Link](x.md) here\n", &["link-here"]),
            ("# Named {#own-id}\n", &["named", "named-own-id", "own-id"]),
            ("<a name=\"x\"></a><i\n id=y>\n", &["x", "y"]),
            ("<h2 align=center>\n Big title\n</h2>\n", &["big-title"]),
            ("<h1>\n\nIn **parts**\n\n</h1>\n", &["in-parts"]),
            ("```\n# no\n```\n", &[]),
        ] {
            assert_eq!(ids(text, false), wanted, "{text}");
        }
    }

    #[test]
    fn headings_outside_ascii_are_named_as_on_github_too() {
        let text = "## R\u{e9}f\u{e9}rence\u{a0}: conversion\n\n## \u{926}\u{93f}\u{936}\u{93e}\n\n## cafe\u{301}\n\n## cafe\u{301}\n\n## a\u{203f}b\n";
        let ids = anchors(text, false);
        for id in [
            "r\u{e9}f\u{e9}rence-conversion",
            "r\u{e9}f\u{e9}rence--conversion",
            "\u{926}\u{93f}\u{936}\u{93e}",
            "cafe\u{301}",
            "cafe\u{301}-1",
            "a\u{203f}b",
        ] {
            assert!(ids.contains(id), "{id}: {ids:?}");
        }
        assert!(!ids.contains("cafe\u{301}-2"), "{ids:?}");
    }

    #[test]
    fn headings_are_named_by_all_that_github_shows_of_them() {
        for (text, wanted) in [
            ("## GET /users/{id}\n", "get-usersid"),
            ("## Title {#x} ##\n", "title-x"),
            ("Title {.a b=c}\n---\n", "title-a-bc"),
            ("## \u{2460} Install\n", "-install"),
            ("## Area in m\u{b2}\n", "area-in-m"),
            ("## \u{bd} cup\n", "-cup"),
            ("## Version \u{663}\n", "version-\u{663}"),
            ("## $HOME/$USER paths\n", "homeuser-paths"),
            ("## Cost $5/$6 each\n", "cost-56-each"),
            ("## ![Logo](x.png) Title\n", "-title"),
            ("## GET /users/{id}{?page,limit}\n", "get-usersidpagelimit"),
            ("## Foo {a} {b}\n", "foo-a-b"),
            ("## The `{x}` {y}\n", "the-x-y"),
            ("## **Bold** {y}\n", "bold-y"),
            ("## {id}\n", "id"),
            ("## cafe\u{301} {x} -\n", "cafe\u{301}-x--"),
        ] {
            let ids = ids(text, false);
            assert!(ids.contains(&wanted.to_owned()), "{text}{ids:?}");
        }
        let twice = ids("## A {b}\n\n## A {b}\n", false);
        assert!(twice.contains(&"a-b-1".to_owned()), "{twice:?}");
    }

    #[test]
    fn headings_of_mdx_pages_are_found_behind_tags() {
        let text = "<Box>\n## Inside a box\n</Box>\n\n## Named {/* by-hand */}\n```\n## no\n```\n";
        assert_eq!(
            ids(text, true),
            ["by-hand", "inside-a-box", "named"].map(String::from)
        );
        assert!(ids("## Named {/* by-hand */}\n", false).contains(&"by-hand".to_owned()));
    }
}
