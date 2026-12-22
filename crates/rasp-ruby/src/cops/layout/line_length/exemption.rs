use std::ops::Range;

use crate::config::Value;
use crate::cop::Cx;
use crate::cops::shared::line_length::{indentation_difference, line_length};
use crate::cops::shared::uri::{self, Validity};
use crate::source::{RubyStr, is_space};
use crate::util::signed;

crate::regexes! {
    QUALIFIED_NAME = r"\b(?:[A-Z][A-Za-z0-9_]*::)+[A-Za-z_][A-Za-z0-9_]*\b";
}

pub enum Exemption {
    Allowed,
    Until(Option<Range<i64>>),
}

pub struct Exemptions {
    allow_uris: bool,
    schemes: Option<Vec<String>>,
    allow_names: bool,
}

impl Exemptions {
    pub fn new(cx: &Cx<'_>) -> Self {
        Self {
            allow_uris: cx.config.truthy("AllowURI"),
            schemes: cx
                .config
                .get("URISchemes")
                .filter(|schemes| schemes.truthy())
                .map(Value::strings),
            allow_names: cx.config.truthy("AllowQualifiedName"),
        }
    }

    pub fn check(&self, cx: &Cx<'_>, line: &str, max: i64) -> Exemption {
        let last_uri = if self.allow_uris {
            last_uri(cx, line, self.schemes.as_deref())
        } else {
            None
        };
        let last_name = if self.allow_names && line.contains("::") {
            QUALIFIED_NAME.find_iter(line).last().map(|m| m.range())
        } else {
            None
        };
        let excessive =
            |found: Option<Range<usize>>| found.and_then(|bytes| excessive(cx, line, bytes, max));
        let (uri, name) = (excessive(last_uri), excessive(last_name));
        let length = line_length(cx, line);
        let is_allowed = |range: &Range<i64>| range.start < max && range.end == length;
        let mut found = uri.iter().chain(&name).peekable();
        if found.peek().is_some() && found.all(is_allowed) {
            Exemption::Allowed
        } else {
            Exemption::Until(uri.or(name))
        }
    }
}

fn last_uri(cx: &Cx<'_>, line: &str, schemes: Option<&[String]>) -> Option<Range<usize>> {
    let mut last = None;
    for found in uri::find_uris(line, schemes) {
        match uri::validity(&line[found.clone()]) {
            Validity::Valid => last = Some(found),
            Validity::Invalid => {}
            Validity::Raises => {
                cx.abort();
                return None;
            }
        }
    }
    last
}

fn extended_end(line: &str, mut end: usize) -> usize {
    if line.ends_with('}')
        && line.find('{').is_some_and(|open| open < line.len() - 1)
        && let Some(close) = line[end..].rfind('}')
    {
        end += close + 1;
    }
    let rest = &line[end..];
    end + rest.find(is_space).unwrap_or(rest.len())
}

fn excessive(cx: &Cx<'_>, line: &str, bytes: Range<usize>, max: i64) -> Option<Range<i64>> {
    let difference = indentation_difference(cx, line);
    let position = |byte: usize| signed(line[..byte].char_len()) + difference;
    let (begin, end) = (
        position(bytes.start),
        position(extended_end(line, bytes.end)),
    );
    (begin >= max || end >= max).then_some(begin..end)
}
