use oxc_ast::Comment;
use oxc_formatter_core::SourceText;
use oxc_span::{GetSpan, Span};

use crate::{
    Format,
    ast_nodes::{AstNode, AstNodes},
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{FormatTrailingComments, format_leading_comments, format_trailing_comments},
    },
    print::FormatWrite,
    utils::{
        call_expression::comments_kept_in_front_of,
        suppressed::FormatSuppressedNode,
        typecast::{TypeCast, classify_type_cast, is_cast_target},
    },
    write,
};

pub fn write_called_function<'parent, 'a, T>(
    node: &AstNode<'parent, 'a, T>,
    f: &mut JsFormatter<'_, 'a>,
) -> bool
where
    T: GetSpan,
    AstNode<'parent, 'a, T>: FormatWrite<'a>,
{
    let span = node.span();
    let is_called = match node.parent() {
        AstNodes::CallExpression(call) => call.is_callee_span(span),
        AstNodes::TaggedTemplateExpression(tagged) => tagged.tag.span() == span,
        _ => false,
    };
    if !is_called
        || is_cast_target(span, f)
        || !matches!(classify_type_cast(span, f), TypeCast::None)
    {
        return false;
    }
    let trailing_end = trailing_comments_end(span, node.parent(), f);
    if trailing_end.is_none() && f.comments().comments_before(span.start).is_empty() {
        return false;
    }
    let suppressed = f.comments().is_span_suppressed(span);
    let content = format_with(|f: &mut JsFormatter<'_, 'a>| {
        write!(f, format_leading_comments(Span::new(node.leading_comments_start(), span.end)));
        if suppressed {
            FormatSuppressedNode(span).fmt(f);
        } else {
            node.write(f);
        }
        if let Some(end) = trailing_end {
            let comments = f.context_mut().comments_mut();
            comments.restore_view_limit(None);
            comments.limit_comments_up_to(end);
            let comments = f.context().comments().comments_before(end);
            FormatTrailingComments::Comments(comments).fmt(f);
        }
    });
    write!(f, ["(", soft_block_indent(&content), ")"]);
    if trailing_end.is_none() {
        format_trailing_comments(node.parent().span(), span, node.following_span_start).fmt(f);
    }
    true
}

/// The end of the comments that print inside the parentheses: those in front of the `)`,
/// and those behind it that stay with the callee.
fn trailing_comments_end<'a>(
    span: Span,
    parent: &AstNodes<'_, 'a>,
    f: &JsFormatter<'_, 'a>,
) -> Option<u32> {
    let comments =
        f.context().comments().all_comments_in_range(span.end, parent.span().end).as_slice();
    let source = f.source_text();
    let (argument, optional) = match parent {
        AstNodes::CallExpression(call) => (call.arguments.first(), call.optional),
        _ => return leading_run(comments, span.end, b"", source).last().map(|it| it.span.end),
    };
    if argument.is_none() {
        return leading_run(comments, span.end, b")?.", source).last().map(|it| it.span.end);
    }
    let inside = leading_run(comments, span.end, b"", source);
    let inside_end = inside.last().map_or(span.end, |comment| comment.span.end);
    let inside = if source.next_non_whitespace_byte_is(inside_end, b')') { inside } else { &[] };
    if inside.iter().any(Comment::preceded_by_newline) {
        return None;
    }
    let inside_end = inside.last().map_or(span.end, |comment| comment.span.end);
    let behind = leading_run(&comments[inside.len()..], inside_end, b")?.", source);
    let same_line_count =
        behind.iter().take_while(|comment| !comment.preceded_by_newline()).count();
    let same_line = &behind[..same_line_count];
    let kept = if same_line.is_empty() {
        same_line
    } else if same_line.last().is_some_and(Comment::followed_by_newline) {
        // Inside of the parentheses, they do not end up in front of the argument the next time
        same_line
    } else {
        let is_in_front_of_dot =
            optional && !source.bytes_contain(inside_end, behind[0].span.start, b'?');
        comments_kept_in_front_of(behind, argument, is_in_front_of_dot, f)
    };
    kept.last().or(inside.last()).map(|comment| comment.span.end)
}

/// The comments behind `end` with only whitespace and `skipped` in front of each.
fn leading_run<'a>(
    comments: &'a [Comment],
    mut end: u32,
    skipped: &[u8],
    source: SourceText<'_>,
) -> &'a [Comment] {
    let count = comments
        .iter()
        .take_while(|comment| {
            let is_adjacent = source.all_bytes_match(end, comment.span.start, |byte| {
                byte.is_ascii_whitespace() || skipped.contains(&byte)
            });
            end = comment.span.end;
            is_adjacent
        })
        .count();
    &comments[..count]
}
