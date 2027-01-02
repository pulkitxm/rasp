use std::borrow::Cow;

use oxc_formatter_yaml::yaml_parser::Span;
use oxc_formatter_yaml::yaml_parser::ast::{Content, Node};
use rustc_hash::FxHashMap;
use saphyr_parser::{Event, Parser};

pub(super) const MERGE: Key<'static> = Key::Plain("<<");
pub(super) const NULL: Key<'static> = Key::Plain("null");
const TEMPLATE_MARKS: [&str; 3] = ["{{", "{%", "<%"];
const LONGEST_WORD: usize = 5;
const WORDS: [&str; 15] = [
    "", "<<", "=", "null", "~", "true", "false", "yes", "no", "on", "off", "y", "n", ".inf", ".nan",
];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Key<'a> {
    Text(Cow<'a, str>),
    Plain(&'a str),
    Number(u128),
    Tagged(&'a str, Cow<'a, str>),
    Source(&'a str),
}

impl<'a> Key<'a> {
    pub(super) fn of(
        source: &'a str,
        node: &Node<'_>,
        anchors: &FxHashMap<&'a str, Option<Self>>,
    ) -> Option<Self> {
        let written = slice(source, node.content.span());
        if written.contains(['{', '<']) && TEMPLATE_MARKS.iter().any(|mark| written.contains(mark))
        {
            return None;
        }
        let text = match &node.content {
            Content::Alias(_) => {
                return anchors
                    .get(written.trim_start_matches('*'))
                    .cloned()
                    .flatten();
            }
            Content::Plain(_) => Cow::Borrowed(written),
            Content::QuoteSingle(_) | Content::QuoteDouble(_) => value_of(written)?,
            _ => {
                let whole = slice(source, node.span);
                return (!whole.contains('*')).then_some(Self::Source(whole));
            }
        };
        let is_plain = matches!(node.content, Content::Plain(_));
        Some(match node.props.tag.map(|tag| slice(source, tag.span)) {
            Some("!" | "!!str" | "!<tag:yaml.org,2002:str>") => Self::Text(text),
            Some(tag) => Self::Tagged(tag, text),
            None if is_plain && may_be_no_text(written) => value_or_source(written),
            None => Self::Text(text),
        })
    }
}

pub(super) fn slice(source: &str, span: Span) -> &str {
    source
        .get(span.start as usize..span.end as usize)
        .unwrap_or_default()
}

fn value_of(quoted: &str) -> Option<Cow<'_, str>> {
    let inner = quoted.get(1..quoted.len().checked_sub(1)?)?;
    if !inner.contains(['\\', '\'', '\n', '\r']) {
        return Some(Cow::Borrowed(inner));
    }
    Parser::new_from_str(quoted)
        .map_while(Result::ok)
        .find_map(|(event, _)| match event {
            Event::Scalar(value, ..) => Some(Cow::Owned(value.into_owned())),
            _ => None,
        })
}

fn value_or_source(plain: &str) -> Key<'_> {
    match plain {
        "" | "~" | "null" | "Null" | "NULL" => return NULL,
        "true" | "True" | "TRUE" => return Key::Plain("true"),
        "false" | "False" | "FALSE" => return Key::Plain("false"),
        _ => {}
    }
    let number = match plain.get(..2) {
        Some("0x") => number_of(plain.get(2..).unwrap_or_default(), 16),
        Some("0o") => number_of(plain.get(2..).unwrap_or_default(), 8),
        _ => {
            let digits = plain.strip_prefix('+').unwrap_or(plain);
            let is_decimal = digits == "0" || !digits.starts_with('0');
            is_decimal.then(|| number_of(digits, 10)).flatten()
        }
    };
    number.map_or(Key::Plain(plain), Key::Number)
}

fn number_of(digits: &str, radix: u32) -> Option<u128> {
    (!digits.starts_with(['+', '-']))
        .then(|| u128::from_str_radix(digits, radix).ok())
        .flatten()
}

fn may_be_no_text(plain: &str) -> bool {
    plain.len() <= LONGEST_WORD && WORDS.iter().any(|word| plain.eq_ignore_ascii_case(word))
        || plain.starts_with(|first: char| first.is_ascii_digit() || "+-.".contains(first))
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_WORD, WORDS};

    #[test]
    fn no_word_is_longer_than_the_longest() {
        assert_eq!(
            WORDS.iter().map(|word| word.len()).max(),
            Some(LONGEST_WORD)
        );
    }
}
