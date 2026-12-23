use crate::text::span;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Replacement {
    pub range: Range<usize>,
    pub text: String,
}

#[must_use]
pub(crate) fn apply(source: &str, replacements: &[Replacement]) -> String {
    let mut out = String::with_capacity(source.len() + 64);
    let mut at = 0;
    for replacement in replacements {
        out.push_str(span(source, at, replacement.range.start));
        out.push_str(&replacement.text);
        at = replacement.range.end;
    }
    out.push_str(span(source, at, source.len()));
    out
}
