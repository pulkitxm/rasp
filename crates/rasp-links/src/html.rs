use std::collections::HashSet;

use html5gum::emitters::callback::{Callback, CallbackEmitter, CallbackEvent};
use html5gum::{Readable as _, Reader, Span, StringReader, Tokenizer};

use crate::extract::{Raw, css, is_mail, plain, srcset};

const HIDDEN: [&str; 12] = [
    "audio", "head", "iframe", "img", "meter", "object", "progress", "script", "select", "style",
    "template", "video",
];

const BREATH: u32 = 256;

#[derive(Debug)]
struct Pause;

impl std::fmt::Display for Pause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the reader takes a breath")
    }
}

impl std::error::Error for Pause {}

struct Breathing<'a> {
    text: StringReader<'a>,
    breath: u32,
    left: u32,
    is_after_name: bool,
}

impl Reader for Breathing<'_> {
    type Error = Pause;

    fn read_byte(&mut self) -> Result<Option<u8>, Pause> {
        if std::mem::take(&mut self.is_after_name) {
            self.left = self.left.saturating_sub(1);
            if self.left == 0 {
                self.left = self.breath;
                return Err(Pause);
            }
        }
        let Ok(byte) = self.text.read_byte();
        Ok(byte)
    }

    fn try_read_string(&mut self, text: &[u8], case_sensitive: bool) -> Result<bool, Pause> {
        let Ok(is_there) = self.text.try_read_string(text, case_sensitive);
        Ok(is_there)
    }

    fn read_until<'b>(
        &'b mut self,
        needle: &[u8],
        place: &'b mut [u8; 4],
    ) -> Result<Option<&'b [u8]>, Pause> {
        let Ok(part) = self.text.read_until(needle, place);
        self.is_after_name = part == Some(b"=");
        Ok(part)
    }
}

fn read(text: &str, breath: u32, callback: impl Callback<(), usize>) {
    let reader = Breathing {
        text: text.to_reader(),
        breath,
        left: breath,
        is_after_name: false,
    };
    Tokenizer::new_with_emitter(reader, CallbackEmitter::new(callback)).for_each(drop);
}

fn is_verbatim(name: &str) -> bool {
    matches!(
        name,
        "code"
            | "kbd"
            | "listing"
            | "noscript"
            | "plaintext"
            | "pre"
            | "samp"
            | "script"
            | "textarea"
            | "var"
            | "xmp"
    )
}

fn names_a_link(element: &str, attribute: &str) -> bool {
    matches!(
        (element, attribute),
        (_, "href" | "src" | "cite" | "usemap")
            | ("applet", "codebase")
            | ("body", "background")
            | ("button" | "input", "formaction")
            | ("command", "icon")
            | ("form", "action")
            | ("frame" | "iframe" | "img", "longdesc")
            | ("head", "profile")
            | ("html", "manifest")
            | ("object", "classid" | "codebase" | "data")
            | ("video", "poster")
    )
}

fn is_heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

struct Attribute {
    name: String,
    value: String,
    at: usize,
}

#[derive(Default)]
struct Walk {
    includes_verbatim: bool,
    links: Vec<Raw>,
    anchors: Vec<Anchor>,
    element: String,
    attributes: Vec<Attribute>,
    verbatim: Vec<String>,
    style: Option<Raw>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    Id(String),
    HeadingStart,
    Text(String),
    HeadingEnd,
}

impl Walk {
    fn is_left_out(&self) -> bool {
        !self.includes_verbatim && (is_verbatim(&self.element) || !self.verbatim.is_empty())
    }

    fn value(&self, name: &str) -> Option<&str> {
        let mut all = self.attributes.iter();
        all.find(|attribute| attribute.name == name)
            .map(|attribute| attribute.value.as_str())
    }

    fn points_nowhere(&self) -> bool {
        let Some(relation) = self.value("rel") else {
            return self.value("prefix").is_some();
        };
        let is_unasked = |one: &str| matches!(one, "nofollow" | "preconnect" | "dns-prefetch");
        let is_unused_style = relation.contains("stylesheet")
            && (self.value("disabled").is_some()
                || self
                    .value("href")
                    .is_some_and(|href| href.starts_with("/@") || href.starts_with('@')));
        relation.split(',').map(str::trim).any(is_unasked)
            || is_unused_style
            || self.value("prefix").is_some()
    }

    fn close_start_tag(&mut self) {
        if !self.is_left_out() && !self.points_nowhere() {
            let mut seen = HashSet::new();
            for attribute in &self.attributes {
                let is_first = seen.insert(attribute.name.as_str());
                if attribute.value.is_empty() || !is_first {
                    continue;
                }
                let (name, value) = (attribute.name.as_str(), attribute.value.as_str());
                let texts = if name == "srcset" {
                    srcset(value)
                } else if names_a_link(&self.element, name) {
                    vec![value]
                } else {
                    continue;
                };
                let is_href = name == "href";
                let is_wanted = |text: &&str| {
                    !is_mail(text)
                        || is_href && (text.starts_with("mailto:") || text.starts_with("tel:"))
                };
                self.links
                    .extend(texts.into_iter().filter(is_wanted).map(|text| Raw {
                        text: text.to_owned(),
                        at: attribute.at,
                    }));
            }
        }
        for name in ["id", "name"] {
            if let Some(id) = self.value(name).filter(|id| !id.is_empty()) {
                let id = Anchor::Id(id.to_owned());
                self.anchors.push(id);
            }
        }
        if is_heading(&self.element) {
            self.anchors.push(Anchor::HeadingStart);
        }
        self.attributes.clear();
    }

    fn end_tag(&mut self, name: &str) {
        if name == "style"
            && let Some(style) = self.style.take()
        {
            self.links
                .extend(css(&style.text).into_iter().map(|raw| Raw {
                    at: style.at + raw.at,
                    ..raw
                }));
        }
        if is_heading(name) {
            self.anchors.push(Anchor::HeadingEnd);
        }
        if self.verbatim.last().is_some_and(|last| last == name) {
            _ = self.verbatim.pop();
        }
    }

    fn text(&mut self, value: &str, at: usize) {
        if let Some(style) = &mut self.style {
            if style.text.is_empty() {
                style.at = at;
            }
            style.text.push_str(value);
            return;
        }
        self.anchors.push(Anchor::Text(value.to_owned()));
        if self.includes_verbatim {
            self.links.extend(plain(value).into_iter().map(|raw| Raw {
                at: at + raw.at,
                ..raw
            }));
        }
    }
}

impl Callback<(), usize> for &mut Walk {
    fn handle_event(&mut self, event: CallbackEvent<'_>, span: Span<usize>) -> Option<()> {
        match event {
            CallbackEvent::OpenStartTag { name } => {
                self.attributes.clear();
                self.element = String::from_utf8_lossy(name).into_owned();
                if self.element == "style" {
                    let text = String::new();
                    self.style = Some(Raw { text, at: 0 });
                }
                if !self.includes_verbatim && is_verbatim(&self.element) {
                    self.verbatim.push(self.element.clone());
                }
            }
            CallbackEvent::AttributeName { name } => {
                self.attributes.push(Attribute {
                    name: String::from_utf8_lossy(name).into_owned(),
                    value: String::new(),
                    at: 0,
                });
            }
            CallbackEvent::AttributeValue { value } => {
                if let Some(attribute) = self.attributes.last_mut() {
                    if attribute.value.is_empty() {
                        attribute.at = span.start;
                    }
                    attribute.value.push_str(&String::from_utf8_lossy(value));
                }
            }
            CallbackEvent::CloseStartTag { self_closing } => {
                self.close_start_tag();
                if self_closing && self.verbatim.last() == Some(&self.element) {
                    _ = self.verbatim.pop();
                }
            }
            CallbackEvent::EndTag { name } => self.end_tag(&String::from_utf8_lossy(name)),
            CallbackEvent::String { value } => {
                self.text(&String::from_utf8_lossy(value), span.start);
            }
            CallbackEvent::Comment { .. }
            | CallbackEvent::Doctype { .. }
            | CallbackEvent::Error(_) => {}
        }
        None
    }
}

fn walk(text: &str, includes_verbatim: bool) -> Walk {
    let mut walk = Walk {
        includes_verbatim,
        ..Walk::default()
    };
    read(text, BREATH, &mut walk);
    walk
}

pub(crate) fn links(text: &str, includes_verbatim: bool) -> Vec<Raw> {
    walk(text, includes_verbatim).links
}

pub(crate) fn anchors(text: &str) -> Vec<Anchor> {
    walk(text, true).anchors
}

pub(crate) fn ids(text: &str) -> impl Iterator<Item = String> {
    anchors(text).into_iter().filter_map(|anchor| match anchor {
        Anchor::Id(id) => Some(id),
        _ => None,
    })
}

#[derive(Default)]
struct Shown {
    text: String,
    hidden: Vec<String>,
}

impl Callback<(), usize> for &mut Shown {
    fn handle_event(&mut self, event: CallbackEvent<'_>, _: Span<usize>) -> Option<()> {
        match event {
            CallbackEvent::OpenStartTag { name } => {
                let name = String::from_utf8_lossy(name).into_owned();
                if HIDDEN.contains(&name.as_str()) {
                    self.hidden.push(name);
                }
            }
            CallbackEvent::EndTag { name } => {
                let name = String::from_utf8_lossy(name);
                if self.hidden.last().is_some_and(|last| *last == name) {
                    _ = self.hidden.pop();
                }
            }
            CallbackEvent::String { value } if self.hidden.is_empty() => {
                self.text.push_str(&String::from_utf8_lossy(value));
            }
            _ => {}
        }
        None
    }
}

pub(crate) fn shown_text(text: &str) -> String {
    let mut shown = Shown::default();
    read(text, BREATH, &mut shown);
    let words: Vec<&str> = shown.text.split_whitespace().collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    fn texts(page: &str) -> Vec<String> {
        links(page, false).into_iter().map(|raw| raw.text).collect()
    }

    #[test]
    fn attributes_that_name_a_page_or_a_file_are_links() {
        let page = "<a href=a.html title=x>t</a><img src='b.png' srcset=\"c.png 1x, d.png 2x\" longdesc=e.html><video poster=f.png src=g.mp4></video><form action=/h></form><p title=i.html>https://j.dev</p>";
        assert_eq!(
            texts(page),
            [
                "a.html", "b.png", "c.png", "d.png", "e.html", "f.png", "g.mp4", "/h"
            ]
        );
        let raw = &links("<a\n href=\"x.html\">", false)[0];
        assert_eq!(raw.at, 10);
    }

    #[test]
    fn code_and_unasked_links_are_left_out() {
        for page in [
            "<pre><a href=a.html>x</a></pre>",
            "<code><b><a href=a.html>x</a></b></code>",
            "<script src=a.js></script>",
            "<a rel=nofollow href=a.html>x</a>",
            "<link rel=preconnect href=https://a.dev>",
            "<link rel=stylesheet href=/@id/a.css>",
            "<link rel=stylesheet disabled href=a.css>",
            "<html prefix='og: https://ogp.me/ns#' href=x>",
            "<!-- <a href=a.html>x</a> -->",
            "<img src=v2@1.5x.png>",
            "<a href=''>x</a>",
        ] {
            assert_eq!(texts(page), Vec::<String>::new(), "{page}");
        }
        assert_eq!(texts("<pre>x</pre><a href=a.html>x</a>"), ["a.html"]);
        assert_eq!(texts("<a href=a.html href=b.html>x</a>"), ["a.html"]);
        assert_eq!(texts("<a href=mailto:a@b.dev>x</a>"), ["mailto:a@b.dev"]);
        assert_eq!(
            links("<pre>https://a.dev</pre>", true)[0].text,
            "https://a.dev"
        );
    }

    #[test]
    fn styles_inside_a_page_name_files() {
        let page = "<style>a{background:url(a.png)}</style>";
        let raw = &links(page, false)[0];
        assert_eq!(
            (raw.text.as_str(), raw.at),
            ("a.png", page.find("url").unwrap())
        );
    }

    #[test]
    fn ids_and_names_are_anchors() {
        let page = "<pre id=a><a name=b></a></pre><h2 id='c d'>x</h2>";
        assert_eq!(ids(page).collect::<Vec<_>>(), ["a", "b", "c d"]);
    }

    #[test]
    fn attributes_of_an_end_tag_belong_to_no_other_tag() {
        let page = "<a href=b.md>x</a href=c.md id=x><a href=d.md id=y>y</a>";
        let found: Vec<String> = links(page, false).into_iter().map(|raw| raw.text).collect();
        assert_eq!(found, ["b.md", "d.md"]);
        assert_eq!(ids(page).collect::<Vec<_>>(), ["y"]);
    }

    #[test]
    fn a_pause_of_the_reader_changes_nothing() {
        let parts = [
            "<a href=\"b\">",
            "<p id='c'",
            " d=\"e&amp;f\"",
            " g=h&#65;",
            ">",
            "</a x=\"y\">",
            "\r\n",
            "\r",
            "\n",
            "<!--",
            "-->",
            "&notin;",
            "&#x41",
            "<script>",
            "</script>",
            "</scr",
            "<style>a{}",
            "</style>",
            "<!doctype html>",
            "\"",
            "'",
            "=",
            "/",
            "<",
            "\u{e9}",
            "<![CDATA[",
            "]]>",
            "\0",
            " x ",
        ];
        let told = |text: &str, breath: u32| {
            let mut found = Vec::new();
            read(
                text,
                breath,
                |event: CallbackEvent<'_>, span: Span<usize>| {
                    found.push(format!("{event:?} {span:?}"));
                    None
                },
            );
            found
        };
        let mut seed: usize = 7;
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.push_str(parts[(seed >> 33) % parts.len()]);
            }
            let whole = told(&text, u32::MAX);
            assert_eq!(told(&text, 1), whole, "{text:?}");
            assert_eq!(told(&text, 3), whole, "{text:?}");
        }
    }

    #[test]
    fn a_tag_with_many_attributes_is_read_quickly() {
        let many = (0..200_000).fold(String::new(), |mut many, n| {
            _ = write!(many, " a{n}=\"b.md\"");
            many
        });
        let began = std::time::Instant::now();
        assert_eq!(texts(&format!("<p{many}>")), [""; 0]);
        assert!(began.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn only_shown_text_counts() {
        let page = "<head><title>no</title></head><body><p>one  <b>two</b>\nthree</p><script>no</script></body>";
        assert_eq!(shown_text(page), "one two three");
    }
}
