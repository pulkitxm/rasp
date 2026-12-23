//! Line-level scanners for block starts.
//!
//! Every function takes the tail of a physical line
//! (container prefixes and leading indent already consumed by the caller)
//! and answers "does a block of this kind start here", returning byte ranges relative to the tail.
//! They are pure lexical facts, the interrupt/priority ordering between them lives in the engine.
//!
//! One file per construct family; everything is re-exported flat
//! so the engine's probe table reads as one list.

use std::ops::Range;

mod commonmark;
mod directive;
mod footnote;
mod html;
mod math;
mod table;

pub use commonmark::*;
pub use directive::*;
pub use footnote::*;
pub use html::*;
pub use math::*;
pub use table::*;

/// Only spaces and tabs to the end.
pub fn is_blank(tail: &str) -> bool {
    tail.bytes().all(|b| b == b' ' || b == b'\t')
}

/// Shrinks a byte range over `s` past its leading/trailing spaces and tabs.
fn trim_range(s: &str, range: Range<usize>) -> Range<usize> {
    let slice = &s[range.clone()];
    let start = range.start + (slice.len() - slice.trim_start_matches([' ', '\t']).len());
    let end = range.start + slice.trim_end_matches([' ', '\t']).len();
    // An all-whitespace range trims to empty (end would land before start)
    start..end.max(start)
}
