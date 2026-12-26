use oxc_span::{GetSpan, Span};

use super::{JsFormatContext, prelude::*, separated::FormatSeparatedIter};
use crate::{TrailingSeparator, source_text::SourceTextExt as _, write};

// Re-export the language-agnostic builders that live in `oxc_formatter_core`.
// `FormatWith` / `FormatOnce` structs are re-exported too; the corresponding
// `format_with` / `format_once` constructor helpers are defined below to
// pin the closure context to `JsFormatContext` for type inference.
pub use oxc_formatter_core::builders::*;

/// Wraps a re-entrant JS closure in a [`FormatWith`].
#[inline]
pub const fn format_with<'ast, T>(formatter: T) -> FormatWith<T>
where
    T: Fn(&mut JsFormatter<'_, 'ast>),
{
    FormatWith::new(formatter)
}

/// Wraps a single-use JS closure in a [`FormatOnce`].
#[inline]
pub const fn format_once<'ast, T>(formatter: T) -> FormatOnce<T>
where
    T: FnOnce(&mut JsFormatter<'_, 'ast>),
{
    FormatOnce::new(formatter)
}

/// Extension trait that adds JS-specific helper methods on [`JoinBuilder`].
///
/// [`JoinBuilder`] itself lives in `oxc_formatter_core` and is generic over the
/// format context, so adding inherent methods here would violate the orphan
/// rule. The trait is blanket-implemented for the JS-bound specialization.
pub trait JoinBuilderJsExt<'ast, Separator> {
    fn entries_with_trailing_separator<F, I>(
        &mut self,
        entries: I,
        separator: &'static str,
        trailing_separator: TrailingSeparator,
    ) -> &mut Self
    where
        F: Format<'ast, JsFormatContext<'ast>> + GetSpan,
        I: IntoIterator<Item = F>;
}

impl<'ast, Separator> JoinBuilderJsExt<'ast, Separator>
    for JoinBuilder<'_, '_, 'ast, Separator, JsFormatContext<'ast>>
where
    Separator: Format<'ast, JsFormatContext<'ast>>,
{
    fn entries_with_trailing_separator<F, I>(
        &mut self,
        entries: I,
        separator: &'static str,
        trailing_separator: TrailingSeparator,
    ) -> &mut Self
    where
        F: Format<'ast, JsFormatContext<'ast>> + GetSpan,
        I: IntoIterator<Item = F>,
    {
        let iter = FormatSeparatedIter::new(entries.into_iter(), separator)
            .with_trailing_separator(trailing_separator);

        for entry in iter {
            self.entry(&entry);
        }

        self
    }
}

/// Builder to join together nodes that ensures that nodes separated by empty lines continue
/// to be separated by empty lines in the formatted output.
#[must_use = "must eventually call `finish()` on Format builders"]
pub struct JoinNodesBuilder<'fmt, 'buf, 'ast, Separator> {
    /// The separator to insert between nodes. Either a soft or hard line break
    separator: Separator,
    fmt: &'fmt mut JsFormatter<'buf, 'ast>,
    has_elements: bool,
    /// Where the previous node ends: with its `;`, and without it.
    previous_ends: Option<(u32, u32)>,
    is_array: bool,
    is_hard: bool,
}

impl<'fmt, 'buf, 'ast, Separator> JoinNodesBuilder<'fmt, 'buf, 'ast, Separator>
where
    Separator: Format<'ast, JsFormatContext<'ast>>,
{
    pub(super) fn new(separator: Separator, fmt: &'fmt mut JsFormatter<'buf, 'ast>) -> Self {
        Self {
            separator,
            fmt,
            has_elements: false,
            previous_ends: None,
            is_array: false,
            is_hard: false,
        }
    }

    /// The separator always breaks the line.
    pub(super) fn hard(mut self) -> Self {
        self.is_hard = true;
        self
    }

    /// The nodes are array elements: a blank line prints only when it follows the `,`,
    /// and only when the enclosing group breaks, which it does not cause.
    pub fn array_elements(mut self) -> Self {
        self.is_array = true;
        self
    }

    /// Returns a reference to the formatter.
    pub fn fmt(&self) -> &JsFormatter<'buf, 'ast> {
        self.fmt
    }

    /// Returns a mutable reference to the formatter.
    pub fn fmt_mut(&mut self) -> &mut JsFormatter<'buf, 'ast> {
        self.fmt
    }

    /// Adds a new node with the specified formatted content to the output, respecting any new lines
    /// that appear after the previous node in the input source.
    pub fn entry(&mut self, span: Span, content: &dyn Format<'ast, JsFormatContext<'ast>>) {
        self.entry_with_content_end(span.end, span.end, content);
    }

    /// Adds a node whose content ends at `content_end`, before the `;` that ends the node.
    pub fn entry_with_content_end(
        &mut self,
        end: u32,
        content_end: u32,
        content: &dyn Format<'ast, JsFormatContext<'ast>>,
    ) {
        self.write_separator();
        self.entry_no_separator(end, content_end, content);
    }

    /// Adds a hole, which no empty line follows.
    pub fn hole(&mut self, content: &dyn Format<'ast, JsFormatContext<'ast>>) {
        self.write_separator();
        self.has_elements = true;
        self.previous_ends = None;
        write!(self.fmt, content);
    }

    /// Writes an entry without adding a separating line break or empty line.
    pub fn entry_no_separator(
        &mut self,
        end: u32,
        content_end: u32,
        content: &dyn Format<'ast, JsFormatContext<'ast>>,
    ) {
        self.has_elements = true;
        self.previous_ends = Some((end, content_end));
        write!(self.fmt, content);
    }

    /// Writes the separator after the previous node, without adding an entry.
    pub fn write_separator(&mut self) {
        if self.has_elements {
            if self.is_next_line_empty() {
                if self.is_array {
                    self.separator.fmt(self.fmt);
                    write!(self.fmt, if_group_breaks(&empty_line().without_expand_parent()));
                } else {
                    write!(self.fmt, empty_line());
                }
            } else {
                self.separator.fmt(self.fmt);
            }
            if self.is_hard {
                self.fmt.context_mut().comments_mut().end_line();
            }
        }
    }

    /// Adds an iterator of entries to the output. Each entry is a `(node, content)` tuple.
    pub fn entries<'a, F, I>(&mut self, entries: I) -> &mut Self
    where
        F: Format<'ast, JsFormatContext<'ast>> + GetSpan + 'a,
        I: IntoIterator<Item = F>,
    {
        for content in entries {
            self.entry(content.span(), &content);
        }
        self
    }

    pub fn entries_with_trailing_separator<'a, F, I>(
        &mut self,
        entries: I,
        separator: &'static str,
        trailing_separator: TrailingSeparator,
    ) -> &mut Self
    where
        F: Format<'ast, JsFormatContext<'ast>> + GetSpan + 'a,
        I: IntoIterator<Item = F>,
    {
        let iter = FormatSeparatedIter::new(entries.into_iter(), separator)
            .with_trailing_separator(trailing_separator);

        for content in iter {
            self.entry(content.span(), &content);
        }
        self
    }

    fn is_next_line_empty(&mut self) -> bool {
        self.previous_ends.is_some_and(|(end, content_end)| {
            let source_text = self.fmt.source_text();
            if let Some(end) = self.fmt.comments().moved_comments_end(end) {
                return source_text.lines_after(end) > 1;
            }
            if self.is_array {
                return source_text.is_next_line_empty(source_text.next_comma(end));
            }
            let is_empty_behind = source_text.is_next_line_empty(end);
            let comments = self.fmt.context().comments().comments_before(end);
            if let Some(first) = comments.first() {
                let is_empty_before = self.fmt.lines_before_comment(first) > 1;
                // Comments in parentheses that end the previous node still belong to it, an empty line follows them
                let is_in_parentheses = comments.iter().enumerate().any(|(index, comment)| {
                    let gap_end = comments.get(index + 1).map_or(end, |next| next.span.start);
                    let gap = source_text.slice_range(comment.span.end, gap_end);
                    gap.trim_start().starts_with(')')
                });
                if is_in_parentheses {
                    return is_empty_before;
                }
                if is_empty_behind {
                    self.fmt.context_mut().comments_mut().mark_empty_line_behind(end);
                }
                if is_empty_before {
                    return true;
                }
            }
            if is_empty_behind || content_end == end {
                return is_empty_behind;
            }
            // A comment on its own line in front of the `;` has printed the empty line in front of it
            let last_printed = self
                .fmt
                .comments()
                .all_comments_in_range(content_end, end)
                .filter(|comment| comments.is_empty() && comment.preceded_by_newline())
                .last();
            source_text
                .is_next_line_empty(last_printed.map_or(content_end, |comment| comment.span.end))
        })
    }
}
