/*! Ported from `src/tools/rustfmt/src/source_map.rs` and `src/tools/rustfmt/src/visitor.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use memchr::memchr_iter;
use std::cell::OnceCell;
use std::collections::BTreeSet;

use crate::bug;
use crate::comment::FindUncommented;
use crate::syntax::span::{BytePos, Span};
use crate::used::{defined_functions_and_macros, functions_and_macros};
use crate::utils::starts_with_newline;

pub(crate) struct SnippetProvider {
    source: String,
    line_starts: Vec<u32>,
    used: OnceCell<BTreeSet<String>>,
    defined: OnceCell<Option<BTreeSet<String>>>,
}

impl SnippetProvider {
    pub(crate) fn new(text: &str) -> Self {
        let source = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .replace("\r\n", "\n");
        let line_starts = std::iter::once(0)
            .chain(
                memchr_iter(b'\n', source.as_bytes())
                    .map(|index| BytePos::from_usize(index).0.saturating_add(1)),
            )
            .collect();
        Self {
            source,
            line_starts,
            used: OnceCell::new(),
            defined: OnceCell::new(),
        }
    }

    pub(crate) fn entire_snippet(&self) -> &str {
        &self.source
    }

    pub(crate) fn used_functions_and_macros(&self) -> &BTreeSet<String> {
        self.used.get_or_init(|| functions_and_macros(&self.source))
    }

    pub(crate) fn defined_functions_and_macros(&self) -> Option<&BTreeSet<String>> {
        self.defined
            .get_or_init(|| defined_functions_and_macros(&self.source))
            .as_ref()
    }

    pub(crate) fn start_pos() -> BytePos {
        BytePos(0)
    }

    pub(crate) fn end_pos(&self) -> BytePos {
        BytePos::from_usize(self.source.len())
    }

    pub(crate) fn opt_span_to_snippet(&self, span: Span) -> Option<&str> {
        self.source.get(span.lo().to_usize()..span.hi().to_usize())
    }

    #[track_caller]
    pub(crate) fn span_to_snippet(&self, span: Span) -> &str {
        self.opt_span_to_snippet(span).unwrap_or_else(|| {
            bug::report();
            ""
        })
    }

    pub(crate) fn line_of_byte_pos(&self, pos: BytePos) -> usize {
        self.line_starts.partition_point(|start| *start <= pos.0)
    }

    pub(crate) fn column_of_byte_pos(&self, pos: BytePos) -> usize {
        let before = self.source.get(..pos.to_usize()).unwrap_or_default();
        before
            .chars()
            .rev()
            .take_while(|c| *c != '\n')
            .count()
            .plus(1)
    }

    pub(crate) fn line_range(&self, span: Span) -> (usize, usize) {
        let offset = usize::from(starts_with_newline(self.span_to_snippet(span)));
        (
            self.line_of_byte_pos(span.lo()).plus(offset),
            self.line_of_byte_pos(span.hi()).plus(offset),
        )
    }

    #[track_caller]
    pub(crate) fn span_after(&self, original: Span, needle: &str) -> BytePos {
        self.opt_span_after(original, needle).unwrap_or_else(|| {
            bug::report();
            original.hi()
        })
    }

    #[track_caller]
    pub(crate) fn span_before(&self, original: Span, needle: &str) -> BytePos {
        self.opt_span_before(original, needle).unwrap_or_else(|| {
            bug::report();
            original.hi()
        })
    }

    pub(crate) fn span_after_last(&self, original: Span, needle: &str) -> BytePos {
        original.lo() + BytePos::from_usize(self.end_of_last(original, needle))
    }

    pub(crate) fn span_before_last(&self, original: Span, needle: &str) -> BytePos {
        let end = self.end_of_last(original, needle);
        original.lo() + BytePos::from_usize(end.saturating_sub(1))
    }

    fn end_of_last(&self, original: Span, needle: &str) -> usize {
        let mut rest = self.span_to_snippet(original);
        let mut end = 0;
        while let Some(offset) = rest.find_uncommented(needle) {
            let step = offset.plus(needle.len());
            end = end.plus(step);
            rest = rest.get(step..).unwrap_or_default();
        }
        end
    }

    pub(crate) fn opt_span_after(&self, original: Span, needle: &str) -> Option<BytePos> {
        self.opt_span_before(original, needle)
            .map(|pos| pos + BytePos::from_usize(needle.len()))
    }

    pub(crate) fn opt_span_before(&self, original: Span, needle: &str) -> Option<BytePos> {
        let snippet = self.opt_span_to_snippet(original)?;
        let offset = snippet.find_uncommented(needle)?;
        Some(original.lo() + BytePos::from_usize(offset))
    }
}
