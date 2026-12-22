use std::ops::Range;

use crate::config::Value;
use crate::cop::Cx;
use crate::cops::shared::line_length::{excessive_range, last_uri, line_length};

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
        let excessive = |found: Option<Range<usize>>| {
            found.and_then(|bytes| excessive_range(cx, line, bytes, max))
        };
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
