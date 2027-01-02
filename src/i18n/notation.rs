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
    Lingui,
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
            Some("lingui") => Self::Lingui,
            Some("next-intl" | "formatjs" | "svelte-i18n" | "i18next-icu") => Self::Icu,
            None if has_double => Self::Double,
            _ => Self::Single,
        }
    }

    pub(crate) fn spelled(self, marked: &str) -> String {
        let (open, close) = match self {
            Self::Single | Self::Icu | Self::Lingui | Self::Vue => ("{", "}"),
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
            Self::Icu => quoted(text, is_before_a_name, true).into(),
            Self::Lingui => quoted(text, is_before_a_name, false).into(),
            Self::Vue => vue(text, is_before_a_name),
        }
    }
}

fn vue(text: &str, is_before_a_name: bool) -> Cow<'_, str> {
    let is_special = |c: char| matches!(c, '|' | '@' | '{' | '}' | '%');
    if !text.contains(is_special) {
        return text.into();
    }
    let mut escaped = String::with_capacity(text.len() + 8);
    let mut rest = text;
    while let Some(at) = rest.find(is_special) {
        let (before, special) = rest.split_at(at);
        let percents = special.len() - special.trim_start_matches('%').len();
        let (found, after) = special.split_at(percents.max(1));
        let is_before_a_brace = after.chars().next().map_or(is_before_a_name, is_special);
        escaped.push_str(before);
        if percents == 0 || is_before_a_brace {
            escaped.extend(["{'", found, "'}"]);
        } else {
            escaped.push_str(found);
        }
        rest = after;
    }
    escaped.push_str(rest);
    escaped.into()
}

fn quoted(text: &str, is_before_a_name: bool, has_tags: bool) -> String {
    let is_tag = |at: usize| {
        let after = text.get(at + 1..).and_then(|rest| rest.chars().next());
        has_tags && after.is_some_and(|c| c == '/' || c.is_alphabetic())
    };
    let special: Vec<(usize, char)> = text
        .char_indices()
        .filter(|&(at, c)| matches!(c, '{' | '}') || c == '<' && is_tag(at))
        .collect();
    let brace = special.iter().position(|(_, c)| *c != '<');
    let parts: [&[_]; 2] = special.split_at(brace.unwrap_or(special.len())).into();
    let mut quoted = String::with_capacity(text.len() + 8);
    let mut end = 0;
    for part in parts {
        let (Some((from, _)), Some((last, _))) = (part.first(), part.last()) else {
            continue;
        };
        let before = text.get(end..*from).unwrap_or_default();
        quoted.push_str(&doubled(before, true, end > 0, has_tags));
        end = last + 1;
        let inner = text.get(*from..end).unwrap_or_default();
        quoted.extend(["'", &inner.replace('\'', "''"), "'"]);
    }
    let after = text.get(end..).unwrap_or_default();
    quoted + &doubled(after, is_before_a_name, end > 0, has_tags)
}

fn doubled(text: &str, is_before_syntax: bool, is_after_a_quote: bool, has_tags: bool) -> String {
    let mut doubled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\'') {
        let (before, quotes) = rest.split_at(at);
        let after = quotes.trim_start_matches('\'');
        let count = quotes.len() - after.len();
        let opens = match after.chars().next() {
            Some('{' | '}' | '|' | '#') => true,
            Some('<' | '>') => has_tags,
            Some(_) => false,
            None => is_before_syntax,
        };
        let joins = is_after_a_quote && at == 0 && rest.len() == text.len();
        let is_syntax = count > 1 || opens || joins;
        doubled.push_str(before);
        doubled.push_str(&"'".repeat(if is_syntax { count * 2 } else { count }));
        rest = after;
    }
    doubled + rest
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
        let code = code.ok().filter(|code| matches!(code, 9 | 10 | 13 | 32..));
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
            ("One&#10;two&#x9;three&#13;", "One\ntwo\tthree\r"),
            ("Bell &#7;", "Bell &#7;"),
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
            (Notation::Icu, "'a'>'b' '<3", "'a''>'b' ''<3"),
            (Notation::Icu, "it''s o'clock", "it''''s o'clock"),
            (Notation::Icu, "<b> or {'x'}", "'<'b> or '{''x''}'"),
            (Notation::Icu, "{'s", "'{'''s"),
            (Notation::Icu, "'|'} '#", "''|'''}' ''#"),
            (Notation::Lingui, "the <b> 'a'>'b'", "the <b> 'a'>'b'"),
            (Notation::Lingui, "l'<b> '{x}' ''", "l'<b> '''{x}''' ''''"),
            (
                Notation::Vue,
                "100%\u{0}n\u{1} %@ 5% |",
                "100{'%'}{n} {'%'}{'@'} 5% {'|'}",
            ),
            (Notation::Vue, "%%\u{0}n\u{1}%", "{'%%'}{n}%"),
            (Notation::Double, "{ \u{0}name\u{1}", "{ {{name}}"),
            (Notation::Single, "a | {b}", "a | {b}"),
        ] {
            assert_eq!(notation.spelled(text), expected, "{text}");
        }
    }
}
