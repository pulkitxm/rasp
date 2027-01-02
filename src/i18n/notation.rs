use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use super::message::pattern;

pub(crate) const OPEN: char = '\u{0}';
pub(crate) const CLOSE: char = '\u{1}';

static DOUBLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{\{\s*[\w.$-]+\s*\}\}"));
static SINGLE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:^|[^{])\{\s*[\w.$-]+\s*\}(?:[^}]|$)"));
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| pattern("&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[A-Za-z][A-Za-z0-9]{1,30});"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notation {
    Single,
    Double,
    Icu,
    Vue,
}

impl Notation {
    pub(crate) fn of<'t>(
        framework: Option<&str>,
        texts: impl IntoIterator<Item = &'t String>,
    ) -> Self {
        let (mut has_double, mut has_single) = (false, false);
        for text in texts {
            has_double |= DOUBLE.is_match(text);
            has_single |= SINGLE.is_match(text);
        }
        match framework {
            Some("i18next") if has_single && !has_double => Self::Single,
            Some("i18next") => Self::Double,
            Some("vue-i18n") => Self::Vue,
            Some("next-intl" | "formatjs" | "svelte-i18n" | "lingui" | "i18next-icu") => Self::Icu,
            None if has_double => Self::Double,
            _ => Self::Single,
        }
    }

    pub(crate) fn spelled(self, marked: &str) -> String {
        let (open, close) = match self {
            Self::Single | Self::Icu | Self::Vue => ("{", "}"),
            Self::Double => ("{{", "}}"),
        };
        let mut spelled = String::with_capacity(marked.len());
        let mut rest = marked;
        while let Some((text, after)) = rest.split_once(OPEN) {
            let (name, after) = after.split_once(CLOSE).unwrap_or((after, ""));
            spelled.push_str(&self.escaped(text, true));
            spelled.extend([open, name, close]);
            rest = after;
        }
        spelled + &self.escaped(rest, false)
    }

    fn escaped(self, text: &str, is_before_a_name: bool) -> Cow<'_, str> {
        match self {
            Self::Single | Self::Double => text.into(),
            Self::Icu => icu(text, is_before_a_name).into(),
            Self::Vue => vue(text),
        }
    }
}

fn vue(text: &str) -> Cow<'_, str> {
    if !text.contains(['|', '@', '{', '}']) {
        return text.into();
    }
    let mut escaped = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if matches!(c, '|' | '@' | '{' | '}') {
            escaped.push_str("{'");
            escaped.push(c);
            escaped.push_str("'}");
        } else {
            escaped.push(c);
        }
    }
    escaped.into()
}

fn icu(text: &str, is_before_a_name: bool) -> String {
    let is_special = |&(at, c): &(usize, char)| {
        let after = || text.get(at + 1..).and_then(|rest| rest.chars().next());
        let is_tag = || after().is_some_and(|c| c == '/' || c.is_alphabetic());
        matches!(c, '{' | '}') || c == '<' && is_tag()
    };
    let plain = |text: &str| {
        let quotes = text.len() - text.trim_end_matches('\'').len();
        let doubled = if is_before_a_name { quotes } else { 0 };
        format!("{text}{}", "'".repeat(doubled))
    };
    let mut special = text.char_indices().filter(is_special).map(|(at, _)| at);
    let Some(first) = special.next() else {
        return plain(text);
    };
    let last = special.next_back().unwrap_or(first);
    let (head, rest) = text.split_at(first);
    let (middle, tail) = rest.split_at(last + 1 - first);
    let before = head.trim_end_matches('\'');
    let after = tail.trim_start_matches('\'');
    let doubled = |outer: &str, inner: &str| "''".repeat(outer.len() - inner.len());
    format!(
        "{before}'{}{}{}'{}",
        doubled(head, before),
        middle.replace('\'', "''"),
        doubled(tail, after),
        plain(after)
    )
}

pub(crate) fn encoded(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => encoded.push_str("&amp;"),
            c if c.is_whitespace() && !c.is_ascii() => {
                _ = write!(encoded, "&#{};", u32::from(c));
            }
            c => encoded.push(c),
        }
    }
    encoded
}

pub(crate) fn decoded(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    ENTITY.replace_all(text, |found: &regex::Captures<'_>| {
        let whole = found.get(0).map_or("", |whole| whole.as_str());
        let name = found.get(1).map_or("", |name| name.as_str());
        character(name, whole).unwrap_or_else(|| whole.to_owned())
    })
}

fn character(name: &str, whole: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let code = hex.map_or_else(|| number.parse(), |hex| u32::from_str_radix(hex, 16));
        let code = code.ok().filter(|code| *code >= 32);
        return code.and_then(char::from_u32).map(String::from);
    }
    let common = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        _ => return rarer(whole),
    };
    Some(common.to_owned())
}

#[cfg(feature = "js")]
fn rarer(entity: &str) -> Option<String> {
    use markdown::mdast::Node;

    let root = markdown::to_mdast(entity, &markdown::ParseOptions::default()).ok()?;
    let [Node::Paragraph(paragraph)] = root.children()?.as_slice() else {
        return None;
    };
    match paragraph.children.as_slice() {
        [Node::Text(text)] => Some(text.value.clone()),
        _ => None,
    }
}

#[cfg(not(feature = "js"))]
fn rarer(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::{Notation, decoded};

    #[test]
    fn entities_become_the_characters_they_stand_for() {
        for (text, expected) in [
            ("Fish &amp; chips&nbsp;today", "Fish & chips\u{a0}today"),
            ("&quot;a&#39; &#x2014; &lt;b&gt;", "\"a' \u{2014} <b>"),
            ("&amp;lt; R&D; a & b &nothing;", "&lt; R&D; a & b &nothing;"),
        ] {
            assert_eq!(decoded(text), expected);
        }
    }

    #[test]
    fn what_is_syntax_in_a_message_is_escaped_in_text() {
        for (notation, text, expected) in [
            (
                Notation::Vue,
                "a | b @c {d}",
                "a {'|'} b {'@'}c {'{'}d{'}'}",
            ),
            (Notation::Icu, "it's {d} <b> 1 < 2", "it's '{d} <'b> 1 < 2"),
            (Notation::Icu, "'{'", "'''{'''"),
            (Notation::Icu, "'\u{0}name\u{1}' is", "''{name}' is"),
            (Notation::Double, "{ \u{0}name\u{1}", "{ {{name}}"),
            (Notation::Single, "a | {b}", "a | {b}"),
        ] {
            assert_eq!(notation.spelled(text), expected, "{text}");
        }
    }
}
