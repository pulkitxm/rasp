//! Math flow (`$$`) fence start.

use std::ops::Range;

use crate::parser::syntax::run_len;

use super::trim_range;

/// Opening math fence: 2+ `$`s, then meta text that must not contain `$`.
/// Returns (fence length, meta byte range within `tail`), trimmed like a code fence's info string
/// (micromark keeps the trailing run: oxc-markdown-parser `DIVERGENCES.md`, "Fenced code meta keeps trailing whitespace").
#[expect(clippy::cast_possible_truncation)] // fence runs fit in-line lengths
pub fn math_fence_open(tail: &str) -> Option<(u32, Range<usize>)> {
    let bytes = tail.as_bytes();
    let run = run_len(bytes, b'$');
    if run < 2 {
        return None;
    }
    let rest = &tail[run..];
    if rest.contains('$') {
        return None;
    }
    Some((run as u32, trim_range(tail, run..tail.len())))
}
