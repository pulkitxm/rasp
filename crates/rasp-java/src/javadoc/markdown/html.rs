/*! Ported from commonmark-java 0.29.0 (Copyright Atlassian Pty Ltd), BSD 2-Clause License, modified: rewritten in Rust. See LICENSE-commonmark-java. */
use super::super::text::{is_space, run_end, starts_with_ignore_case};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Closer {
    RawText,
    Text(&'static str),
    BlankLine,
}

impl Closer {
    pub(super) fn closes(self, line: &str) -> bool {
        match self {
            Self::BlankLine => false,
            Self::Text(text) => line.contains(text),
            Self::RawText => line.match_indices("</").any(|(at, _)| {
                RAW_TEXT_ELEMENTS.iter().any(|name| {
                    let after = line.as_bytes().get(at + 2..).unwrap_or_default();
                    starts_with_ignore_case(after, name) && after.get(name.len()) == Some(&b'>')
                })
            }),
        }
    }
}

const RAW_TEXT_ELEMENTS: [&str; 4] = ["script", "pre", "style", "textarea"];

const BLOCK_ELEMENTS: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

pub(super) fn block_start(line: &str, may_interrupt: bool) -> Option<Closer> {
    let bytes = line.as_bytes();
    if starts_raw_text(line) {
        return Some(Closer::RawText);
    }
    if line.starts_with("<!--") {
        return Some(Closer::Text("-->"));
    }
    if line.starts_with("<?") {
        return Some(Closer::Text("?>"));
    }
    if line.starts_with("<!") && bytes.get(2).is_some_and(u8::is_ascii_uppercase) {
        return Some(Closer::Text(">"));
    }
    if line.starts_with("<![CDATA[") {
        return Some(Closer::Text("]]>"));
    }
    let any_tag = || may_interrupt && (is_open_tag(line) || is_closing_tag(line));
    (starts_block_element(line) || any_tag()).then_some(Closer::BlankLine)
}

fn starts_raw_text(line: &str) -> bool {
    let name_end = run_end(line.as_bytes(), 1, |byte| byte.is_ascii_alphabetic());
    let known = RAW_TEXT_ELEMENTS.iter().any(|name| {
        line.get(1..name_end)
            .is_some_and(|tag| name.eq_ignore_ascii_case(tag))
    });
    known
        && line
            .get(name_end..)
            .is_some_and(|rest| rest.starts_with('>') || starts_space_or_end(rest))
}

fn starts_block_element(line: &str) -> bool {
    let bytes = line.as_bytes();
    let name = 1 + usize::from(bytes.get(1) == Some(&b'/'));
    let name_end = run_end(bytes, name, |byte| byte.is_ascii_alphanumeric());
    let (Some(tag), Some(rest)) = (line.get(name..name_end), line.get(name_end..)) else {
        return false;
    };
    (rest.starts_with('>') || rest.starts_with("/>") || starts_space_or_end(rest))
        && BLOCK_ELEMENTS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(tag))
}

fn starts_space_or_end(rest: &str) -> bool {
    rest.bytes().next().is_some_and(is_space) || is_end(rest)
}

fn is_end(rest: &str) -> bool {
    matches!(rest, "" | "\u{85}" | "\u{2028}" | "\u{2029}")
}

fn tag_name_end(bytes: &[u8], start: usize) -> Option<usize> {
    bytes.get(start)?.is_ascii_alphabetic().then(|| {
        run_end(bytes, start, |byte| {
            byte.is_ascii_alphanumeric() || byte == b'-'
        })
    })
}

fn is_closing_tag(line: &str) -> bool {
    let bytes = line.as_bytes();
    if !line.starts_with("</") {
        return false;
    }
    let Some(name_end) = tag_name_end(bytes, 2) else {
        return false;
    };
    ends_line(line, run_end(bytes, name_end, is_space))
}

fn ends_line(line: &str, at: usize) -> bool {
    let bytes = line.as_bytes();
    bytes.get(at) == Some(&b'>')
        && line
            .get(run_end(bytes, at + 1, is_space)..)
            .is_some_and(is_end)
}

fn is_open_tag(line: &str) -> bool {
    let bytes = line.as_bytes();
    let Some(mut end) = tag_name_end(bytes, 1) else {
        return false;
    };
    loop {
        let name = run_end(bytes, end, is_space);
        let starts_name = |byte: &u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b':');
        if name == end || !bytes.get(name).is_some_and(starts_name) {
            end = name;
            break;
        }
        end = run_end(bytes, name, |byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'-')
        });
        let equals = run_end(bytes, end, is_space);
        if bytes.get(equals) == Some(&b'=') {
            let Some(value_end) = attribute_value_end(bytes, run_end(bytes, equals + 1, is_space))
            else {
                return false;
            };
            end = value_end;
        }
    }
    ends_line(line, end + usize::from(bytes.get(end) == Some(&b'/')))
}

fn attribute_value_end(bytes: &[u8], start: usize) -> Option<usize> {
    let quote = *bytes.get(start)?;
    if matches!(quote, b'"' | b'\'') {
        let end = run_end(bytes, start + 1, |byte| byte != quote);
        return (end < bytes.len()).then_some(end + 1);
    }
    let end = run_end(bytes, start, |byte| {
        !matches!(byte, b'"' | b'\'' | b'=' | b'<' | b'>' | b'`' | 1..=b' ')
    });
    (end > start).then_some(end)
}
