//! Container-directive (`:::`) fence start.
//!
//! The opening line is `:::` (3+) then anything that reads as a name or attribute list;
//! it is kept verbatim, the grammars the dialects disagree on:
//! - micromark-extension-directive: `:::name[label]{attrs}` (no space after `:::`)
//! - VitePress / markdown-it-container: `::: name title`
//! - Pandoc: `::: {.class}`
//!
//! See oxc-markdown-parser AGENTS.md "Dialects".

use crate::parser::syntax::run_len;

/// Opening container-directive fence:
/// 3+ `:`s, optional spaces / tabs, then a name-like start (alphanumeric, `_`, `{` or `[`)
/// and anything to the end of the line.
/// A bare run (a closing fence) or one followed by other punctuation (`:::)`) is not an opener.
/// Returns the fence length.
#[expect(clippy::cast_possible_truncation)] // fence runs fit in-line lengths
pub fn directive_fence_open(tail: &str) -> Option<u32> {
    let run = run_len(tail.as_bytes(), b':');
    if run < 3 {
        return None;
    }
    tail[run..]
        .trim_start_matches([' ', '\t'])
        .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '{' | '['))
        .then_some(run as u32)
}
