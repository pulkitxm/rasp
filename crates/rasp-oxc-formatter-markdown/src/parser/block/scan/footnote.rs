//! GFM footnote definition start (`[^label]:`).

use std::ops::Range;

use crate::parser::syntax::link_target::footnote_label;

/// GFM footnote definition start: `[^label]:`.
/// Label grammar lives in [`footnote_label`].
/// Returns (label byte-range within `tail`, position past the `:`).
pub fn footnote_definition_start(tail: &str) -> Option<(Range<usize>, usize)> {
    let (label, close) = footnote_label(tail, 0)?;
    (tail.as_bytes().get(close) == Some(&b':')).then(|| (label, close + 1))
}
