use cow_utils::CowUtils;
use oxc_ast::{
    Comment,
    ast::{ArrowFunctionExpression, Expression},
};
use oxc_formatter_core::normalize_newlines_in;
use oxc_span::{GetSpan, Span};

use crate::{
    Format,
    ast_nodes::AstNodes,
    formatter::{prelude::*, trivia::FormatTrailingComments},
    parentheses::verbatim_text_needs_parentheses,
    utils::typecast::{
        format_leading_comments_and_open_paren, is_cast_target, write_suppressed_cast_target,
    },
    write,
};

/// Prints a suppressed expression (`oxfmt-ignore` / `prettier-ignore`):
/// the single owner of the whole suppressed sequence for expression-shaped nodes
/// (leading comments, formatter-added parens, the verbatim range),
/// called by the generated `fmt` before anything of the node is printed,
/// so the cast decision is made once, with every comment still unprinted.
///
/// A cast target keeps its source cast parentheses (see `write_suppressed_cast_target`).
///
/// The comments behind the start of the span are a part of the verbatim range: `(/* c */ a), b`.
///
/// `needs_parentheses` promises a PARENTHESIZED output, not a formatter pair:
/// on the cast path the kept source parens satisfy it (a formatter pair on top would print `((x))`),
/// so callers must not add parens of their own around this call.
pub fn write_suppressed_expression(
    span: Span,
    needs_parentheses: bool,
    f: &mut JsFormatter<'_, '_>,
) {
    if write_suppressed_cast_target(span, f) {
        return;
    }

    format_leading_comments_and_open_paren(span, span.start, needs_parentheses, f);
    FormatSuppressedNode(span).fmt(f);
    if needs_parentheses {
        // Behind the `)`, a comment with a line break in it would end the statement: `type A = (B /*⏎ */)[];`
        let run =
            f.context().comments().comments_before_closing_paren(span.end).unwrap_or_default();
        if run.iter().any(Comment::is_multiline_block) {
            write!(f, FormatTrailingComments::Comments(run));
            if run.last().is_some_and(Comment::is_line) {
                write!(f, hard_line_break());
            }
        }
        write!(f, ")");
    }
}

/// [`write_suppressed_expression`] for the node at `span` in `parent`,
/// in parentheses also where only its source text needs them.
pub fn write_suppressed_node(
    span: Span,
    parent: &AstNodes<'_, '_>,
    needs_parentheses: bool,
    f: &mut JsFormatter<'_, '_>,
) {
    let needs_parentheses = needs_parentheses || verbatim_text_needs_parentheses(span, parent, f);
    write_suppressed_expression(span, needs_parentheses, f);
}

/// Whether the ignore comment behind the sequence or assignment at `span` ignores only its last expression
/// or its right side, where Prettier keeps the comment in the parentheses:
/// `x = (a, b /* prettier-ignore */)`.
pub fn is_ignore_comment_of_last_operand(
    span: Span,
    parent: &AstNodes<'_, '_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let comments = f.comments();
    matches!(
        parent,
        AstNodes::ArrowFunctionExpression(_)
            | AstNodes::AssignmentExpression(_)
            | AstNodes::ReturnStatement(_)
            | AstNodes::VariableDeclarator(_)
    ) && !comments.is_suppressed(span.start)
        && !is_cast_target(span, f)
        && comments
            .comments_before_closing_paren(span.end)
            .is_some_and(|run| !run.iter().any(Comment::preceded_by_newline))
}

/// Prints a suppressed node whose terminator the formatter owns: the source text up to `content_end`,
/// the caller's `terminator` (per `semi`), then the same-line comments right after the content
/// (they stay on the content's line, behind the terminator as when not suppressed: `c; /* c */`);
/// the ones after a source `;` are the caller's trailing pass.
/// Without a content end (no terminator of its own) the whole span prints and nothing follows.
pub fn write_suppressed_content<'a>(
    span: Span,
    content_end: Option<u32>,
    terminator: impl Format<'a, JsFormatContext<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let Some(content_end) = content_end else {
        FormatSuppressedNode(span).fmt(f);
        return;
    };
    FormatSuppressedNode(Span::new(span.start, content_end)).fmt(f);
    terminator.fmt(f);
    let comments = f.context().comments().end_of_line_comments_after(content_end);
    FormatTrailingComments::Comments(comments).fmt(f);
}

pub struct FormatSuppressedNode(pub Span);

impl<'a> Format<'a, JsFormatContext<'a>> for FormatSuppressedNode {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // The IR only supports `\n` as a line break. Normalize CRLF / CR to LF;
        // the printer will re-emit the configured `LineEnding` at the final stage.
        // LS / PS stay as written, as Prettier keeps them: a line break would end a string they're in.
        // As the host wrote it where it masks its syntax (`host_markup::verbatim`)
        let raw = crate::print::host_markup::verbatim(self.0, f);
        let normalized = normalize_newlines_in(raw, f.allocator());
        let printed = if f.options().mark_verbatim_lines && normalized.contains('\n') {
            f.allocator().alloc_str(&normalized.cow_replace('\n', "\n\0"))
        } else {
            normalized
        };
        write!(f, [unbroken_text(printed)]);

        // The suppressed node contains comments that should be marked as printed.
        f.context_mut().comments_mut().skip_comments_in_verbatim_text(self.0.end);
        if raw.ends_with(';') {
            f.context_mut().comments_mut().mark_semicolon_in_place(self.0.end - 1);
        }
    }
}

/// Whether a comment on a line of its own around the `=` ignores `left = right`:
/// that comment goes in front of the whole default value.
pub fn is_default_ignored(left: Span, right: Span, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.comments();
    comments.has_suppressions()
        && comments.all_comments_in_range(left.end, right.start).any(|comment| {
            comment.preceded_by_newline() && comments.is_suppression_comment(comment)
        })
}

/// Whether a comment in front of the `=>` ignores the whole function: `(a) /* prettier-ignore */ => b`
pub fn is_arrow_ignored_in_head(
    arrow: &ArrowFunctionExpression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let comments = f.comments();
    if !comments.has_suppressions() {
        return false;
    }
    let head_end = arrow
        .return_type
        .as_ref()
        .map_or(arrow.params.span.end, |return_type| return_type.span.end);
    comments.all_comments_in_range(head_end, arrow.body.span().start).any(|comment| {
        comments.is_suppression_comment(comment)
            && f.source_text()
                .slice_range(comments.start_of_code_behind(comment.span.end), arrow.span.end)
                .starts_with("=>")
    })
}

/// Whether a comment in front of `arrow` or in its head ignores it.
pub fn is_arrow_ignored(arrow: &ArrowFunctionExpression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    f.comments().has_suppression_in_front(arrow.span.start) || is_arrow_ignored_in_head(arrow, f)
}

/// Whether the comments of `expression` put it on a line of its own behind an operator, Prettier's `hasLeadingOwnLineComment`:
/// for JSX, which prints comments in its own parentheses, any comment that ignores it, and for others one that ends its line.
pub fn has_comment_that_breaks_behind_operator(
    expression: &Expression<'_>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let comments = f.comments();
    let span = expression.span();
    if expression.is_jsx() {
        comments.is_span_suppressed(span)
    } else {
        comments.has_leading_own_line_comment(span.start)
    }
}
