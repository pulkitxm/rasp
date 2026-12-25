use std::ops::Range;

use crate::cop::Cx;
use crate::cops::shared::uri::{self, Validity};
use crate::source::{RubyStr, is_space};
use crate::util::signed;

#[must_use]
pub fn indentation_difference(cx: &Cx<'_>, line: &str) -> i64 {
    let tabs = line.len() - line.trim_start_matches('\t').len();
    let has_unindented_line = line
        .match_indices('\n')
        .any(|(at, _)| !matches!(line.as_bytes().get(at + 1), None | Some(b'\t')));
    if tabs == 0 || tabs == line.len() || has_unindented_line {
        return 0;
    }
    let width = cx
        .all
        .for_cop("Layout/IndentationStyle")
        .int("IndentationWidth")
        .unwrap_or_else(|| signed(cx.indentation_width()));
    signed(tabs) * (width - 1)
}

#[must_use]
pub fn line_length(cx: &Cx<'_>, line: &str) -> i64 {
    signed(line.char_len()) + indentation_difference(cx, line)
}

#[must_use]
pub fn last_uri(cx: &Cx<'_>, line: &str, schemes: Option<&[String]>) -> Option<Range<usize>> {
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

#[must_use]
pub fn excessive_range(
    cx: &Cx<'_>,
    line: &str,
    bytes: Range<usize>,
    max: i64,
) -> Option<Range<i64>> {
    let difference = indentation_difference(cx, line);
    let position = |byte: usize| signed(line[..byte].char_len()) + difference;
    let (begin, end) = (
        position(bytes.start),
        position(extended_end(line, bytes.end)),
    );
    (begin >= max || end >= max).then_some(begin..end)
}
