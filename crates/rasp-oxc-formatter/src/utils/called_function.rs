use oxc_span::{GetSpan, Span};

use crate::{
    Format,
    ast_nodes::{AstNode, AstNodes},
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{format_leading_comments, format_trailing_comments},
    },
    print::FormatWrite,
    utils::{
        suppressed::FormatSuppressedNode,
        typecast::{TypeCast, classify_type_cast},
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
    let has_arguments = match node.parent() {
        AstNodes::CallExpression(call) if call.is_callee_span(span) => !call.arguments.is_empty(),
        AstNodes::TaggedTemplateExpression(tagged) if tagged.tag.span() == span => false,
        _ => return false,
    };
    if !matches!(classify_type_cast(span, f), TypeCast::None) {
        return false;
    }
    let trailing = has_trailing_comment(span, node.parent().span().end, has_arguments, f);
    if !trailing && f.comments().comments_before(span.start).is_empty() {
        return false;
    }
    let suppressed = f.comments().is_span_suppressed(span);
    let trailing_comments =
        format_trailing_comments(node.parent().span(), span, node.following_span_start);
    let content = format_with(|f: &mut JsFormatter<'_, 'a>| {
        write!(f, format_leading_comments(Span::new(node.leading_comments_start(), span.end)));
        if suppressed {
            FormatSuppressedNode(span).fmt(f);
        } else {
            node.write(f);
        }
        if trailing {
            trailing_comments.fmt(f);
        }
    });
    write!(f, ["(", soft_block_indent(&content), ")"]);
    if !trailing {
        trailing_comments.fmt(f);
    }
    true
}

fn has_trailing_comment(
    span: Span,
    parent_end: u32,
    has_arguments: bool,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let mut end = span.end;
    let mut found = false;
    for comment in f.comments().all_comments_in_range(span.end, parent_end) {
        let after_function = f.source_text().all_bytes_match(end, comment.span.start, |byte| {
            byte.is_ascii_whitespace() || matches!(byte, b')' | b'?' | b'.')
        });
        if !after_function {
            break;
        }
        if has_arguments && comment.preceded_by_newline() {
            return false;
        }
        found = true;
        end = comment.span.end;
    }
    found
}
