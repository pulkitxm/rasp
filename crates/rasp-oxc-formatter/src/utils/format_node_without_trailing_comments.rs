use oxc_ast::{Comment, ast::TSType};
use oxc_span::{GetSpan, Span};

use crate::{
    Format, format_args,
    formatter::{JsFormatContext, JsFormatter, prelude::*, trivia::FormatTrailingComments},
    print::{sole_member, union_operand},
    utils::typecast::cast_target_end,
    write,
};

/// Generic wrapper for formatting a node without its trailing comments.
///
/// This wrapper temporarily hides comments that appear after the node's span end position,
/// effectively preventing trailing comments from being formatted while preserving all other
/// comment formatting behavior (leading comments, internal comments).
pub struct FormatNodeWithoutTrailingComments<'b, T>(pub &'b T);

impl<'a, T> Format<'a, JsFormatContext<'a>> for FormatNodeWithoutTrailingComments<'_, T>
where
    T: Format<'a, JsFormatContext<'a>> + GetSpan,
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // A JSDoc cast target's hidden range starts past its cast parens (see `cast_target_end`);
        // a suppression comment there keeps the plain span for the suppressed path below.
        let node_end = cast_target_end(self.0.span(), f)
            .filter(|end| !f.comments().has_trailing_suppression_comment(*end))
            .unwrap_or(self.0.span().end);

        if f.comments().has_suppression_comment_behind(Span::new(self.0.span().start, node_end)) {
            format_suppressed_content(self.0, Span::new(self.0.span().start, node_end), f);
            return;
        }

        format_content_without_comments_after(self.0, node_end, f);
    }
}

pub fn format_before_directive<'a>(
    content: &impl Format<'a, JsFormatContext<'a>>,
    end: u32,
    next_start: u32,
    f: &mut JsFormatter<'_, 'a>,
) {
    let Some(directive) = f.comments().next_line_directive_before(end, next_start) else {
        content.fmt(f);
        return;
    };
    let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(directive);
    content.fmt(f);
    f.context_mut().comments_mut().restore_view_limit(previous_limit);
}

pub fn is_suppressed_across_lines(start: u32, next_start: u32, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.comments().comments_in_range(start, next_start);
    if !comments.iter().any(Comment::is_multiline_block) {
        return false;
    }
    let (_, behind_token) = f.comments().split_at_token_before(next_start);
    let before_token = &comments[..comments.len().saturating_sub(behind_token.len())];
    before_token.iter().any(Comment::is_multiline_block)
        && before_token.iter().any(|comment| f.comments().is_suppression_comment(comment))
}

/// `is_suppressed_across_lines` for a type, also when the suppression comment stands behind the `|` of a union of one member.
pub fn is_type_suppressed_across_lines(
    ty: &TSType<'_>,
    next_start: u32,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let member = sole_member(ty).span();
    let comments = f.comments();
    is_suppressed_across_lines(member.end, next_start, f)
        || comments
            .comments_in_range(ty.span().start, member.start)
            .iter()
            .any(|comment| comments.is_suppression_comment(comment))
            && comments
                .comments_in_range(member.end, next_start)
                .iter()
                .any(Comment::is_multiline_block)
}

pub struct FormatBeforeSameLineToken<'b, T> {
    pub node: &'b T,
    pub node_end: u32,
    pub next_start: u32,
    pub keeps_comments_in_parentheses: bool,
}

impl<T> FormatBeforeSameLineToken<'_, T> {
    pub fn hidden_comments_start(&self, f: &JsFormatter<'_, '_>) -> Option<u32> {
        let comments = f.comments().comments_in_range(self.node_end, self.next_start);
        if !comments.iter().any(Comment::is_multiline_block) {
            return None;
        }
        let (_, behind_token) = f.comments().split_at_token_before(self.next_start);
        let before_len = comments.len().saturating_sub(behind_token.len());
        let (before_token, behind_token) = comments.split_at(before_len);
        let first = before_token.iter().find(|comment| {
            !self.keeps_comments_in_parentheses
                && (comment.is_multiline_block() || comment.preceded_by_newline())
        });
        if first.is_none() && !behind_token.iter().any(Comment::is_multiline_block) {
            return None;
        }
        first.or(behind_token.first()).map(|comment| comment.span.start)
    }

    pub fn directive_run_start(&self, f: &JsFormatter<'_, '_>) -> Option<u32> {
        let run = f.comments().split_at_token_before(self.next_start).1;
        let last = run.last()?;
        (last.is_line() && f.comments().is_next_line_directive(last)).then(|| run[0].span.start)
    }

    pub fn line_comment_run_start(&self, f: &JsFormatter<'_, '_>) -> Option<u32> {
        if let Some(start) = self.directive_run_start(f) {
            return Some(start);
        }
        match f.comments().split_at_token_before(self.next_start).1 {
            // A lone line comment ends the line behind the type, unless a block of several lines follows it
            [init @ .., last]
                if init.iter().any(Comment::is_line)
                    && (last.is_line()
                        || init.iter().filter(|comment| comment.is_line()).count() > 1
                        || init.iter().chain([last]).any(Comment::is_multiline_block)) =>
            {
                Some(init.first().unwrap_or(last).span.start)
            }
            _ => None,
        }
    }

    pub fn leaves_line_comments_to(&self, right: &TSType<'_>, f: &JsFormatter<'_, '_>) -> bool {
        union_operand(right).is_some()
            && !f
                .comments()
                .comments_before(self.next_start)
                .iter()
                .any(|comment| f.comments().is_suppression_comment(comment))
    }
}

impl<'a, T> Format<'a, JsFormatContext<'a>> for FormatBeforeSameLineToken<'_, T>
where
    T: Format<'a, JsFormatContext<'a>>,
{
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let Some(hidden_start) = self.hidden_comments_start(f) else {
            self.node.fmt(f);
            return;
        };
        let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(hidden_start);
        self.node.fmt(f);
        f.context_mut().comments_mut().restore_view_limit(previous_limit);
    }
}

pub fn write_type_behind_line_comments<'a, T>(
    left: &FormatBeforeSameLineToken<'_, T>,
    run_start: u32,
    token: &impl Format<'a, JsFormatContext<'a>>,
    right: &impl Format<'a, JsFormatContext<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) where
    T: Format<'a, JsFormatContext<'a>>,
{
    let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(run_start);
    write!(f, left);
    f.context_mut().comments_mut().restore_view_limit(previous_limit);

    let comments = f.context().comments().comments_before(left.next_start);
    if comments.iter().any(|comment| f.comments().is_suppression_comment(comment)) {
        f.context_mut().comments_mut().mark_suppressed(Some(left.next_start));
    }
    write!(
        f,
        [
            token,
            indent(&format_args!(
                FormatTrailingComments::Comments(comments),
                hard_line_break(),
                right
            ))
        ]
    );
}

/// Formats `content` while hiding comments that start at or after `end`,
/// for content that has no usable span (e.g. `format_with` closures) or
/// when the limit position differs from the content's span end.
///
/// Prefer [`FormatNodeWithoutTrailingComments`] when the content implements [`GetSpan`];
/// it also handles trailing suppression comments.
pub fn format_content_without_comments_after<'a, T>(
    content: &T,
    end: u32,
    f: &mut JsFormatter<'_, 'a>,
) where
    T: Format<'a, JsFormatContext<'a>>,
{
    // Save the current comment view limit and temporarily restrict it
    // to hide comments that start at or after the end position.
    let previous_limit = f.context_mut().comments_mut().limit_comments_up_to(end);

    // Format the content with the restricted comment view.
    // This allows all comments within the content's span to be formatted normally,
    // but hides any trailing comments that come after it.
    content.fmt(f);

    // Restore the previous comment view limit
    f.context_mut().comments_mut().restore_view_limit(previous_limit);
}

/// Prints the node at `span` as it stands in the source, for an ignore comment behind it that only the caller sees.
/// The comments behind it are left to the caller.
pub fn format_suppressed_content<'a, T>(content: &T, span: Span, f: &mut JsFormatter<'_, 'a>)
where
    T: Format<'a, JsFormatContext<'a>>,
{
    let comments = f.context_mut().comments_mut();
    let previous_mark = comments.mark_suppressed(Some(span.start));
    let previous_limit = comments.limit_comments_up_to(span.end);
    content.fmt(f);
    let comments = f.context_mut().comments_mut();
    comments.restore_view_limit(previous_limit);
    comments.mark_suppressed(previous_mark);
}
