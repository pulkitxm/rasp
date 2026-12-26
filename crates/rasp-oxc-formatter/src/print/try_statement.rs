use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    ast_nodes::{AstNode, AstNodes},
    formatter::{
        JsFormatter,
        prelude::*,
        trivia::{FormatLeadingComments, FormatTrailingComments, format_leading_comments},
    },
    write,
};

use super::{FormatWrite, block_statement::write_block_with_first_comments};
use crate::utils::{
    format_node_without_trailing_comments::FormatNodeWithoutTrailingComments,
    statement_body::{
        is_own_line_or_end_of_line_comment, write_comments_between_blocks,
        write_head_body_separator_moving_into_body,
    },
    suppressed::FormatSuppressedNode,
};

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TryStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let block = self.block();
        let handler = self.handler();
        let finalizer = self.finalizer();

        write!(f, "try");
        write_head_body_separator_moving_into_body(
            block.span.start,
            is_own_line_or_end_of_line_comment,
            f,
        );
        if !write_block_with_first_comments(&block, f) {
            write_block_before_keyword(&block, handler.is_some() || finalizer.is_some(), f);
        }

        if let Some(handler) = handler {
            write!(f, space());
            write_block_before_keyword(&handler, finalizer.is_some(), f);
        }
        if let Some(finalizer) = finalizer {
            // Lexical scan for the keyword's first byte: the gap holds only trivia and `finally`.
            let previous_end = handler.map_or(block.span().end, |handler| handler.span().end);
            let before_keyword =
                f.context().comments().comments_before_character(previous_end, b'f');
            let head_has_comments =
                f.context().comments().comments_before(finalizer.span.start).len()
                    > before_keyword.len();
            let kept_len = if head_has_comments {
                before_keyword.len()
            } else {
                before_keyword
                    .iter()
                    .position(is_own_line_or_end_of_line_comment)
                    .unwrap_or(before_keyword.len())
            };
            // The pending space is dropped at a line start and coalesced otherwise
            write_comments_between_blocks(&before_keyword[..kept_len], f);
            write!(f, [space(), "finally"]);
            if kept_len < before_keyword.len() {
                write!(f, space());
                write_block_with_first_comments(&finalizer, f);
            } else {
                write_block_after_keyword(&finalizer, f);
            }
        }
    }
}

/// Prints the block of a `finally` or of a `catch` without a parameter.
/// A comment that ends its line or has a line of its own moves behind the `{`.
fn write_block_after_keyword<'a>(
    block: &AstNode<'_, 'a, BlockStatement<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let comments = f.context().comments().comments_before(block.span.start);
    let moves_into_block = comments.iter().any(is_own_line_or_end_of_line_comment);
    write_head_body_separator_moving_into_body(block.span.start, |_| moves_into_block, f);
    if !write_block_with_first_comments(block, f) {
        write!(f, block);
    }
}

/// Prints `node`, suppressing its generic trailing pass when a keyword (`catch`/`finally`) follows,
/// so it cannot claim a line comment past that keyword; the keyword site splits the comments instead.
fn write_block_before_keyword<'a, T>(node: &T, keyword_follows: bool, f: &mut JsFormatter<'_, 'a>)
where
    T: Format<'a, JsFormatContext<'a>> + GetSpan,
{
    if keyword_follows {
        FormatNodeWithoutTrailingComments(node).fmt(f);
    } else {
        node.fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, CatchClause<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let leading_comments = f.context().comments().comments_before(self.span.start);
        let block = self.body();
        let head_has_comments =
            f.context().comments().comments_before(block.span.start).len() > leading_comments.len();
        let kept_len = if head_has_comments {
            leading_comments.len()
        } else {
            leading_comments
                .iter()
                .position(is_own_line_or_end_of_line_comment)
                .unwrap_or(leading_comments.len())
        };
        if write_comments_between_blocks(&leading_comments[..kept_len], f) {
            write!(f, space());
        }

        if kept_len < leading_comments.len() {
            let snapshot = f.context().comments().snapshot();
            f.context_mut().comments_mut().skip_comments_before(self.span.start);
            write!(f, ["catch", space(), self.param()]);
            f.context_mut().comments_mut().restore(snapshot);
            write!(f, space());
            write_block_with_first_comments(&block, f);
        } else {
            write!(f, ["catch", space(), self.param()]);
            if self.param().is_some() {
                write_head_body_separator_moving_into_body(block.span.start, |_| false, f);
                write!(f, block);
            } else {
                write_block_after_keyword(&block, f);
            }
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, CatchParameter<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "(");

        let span = self.pattern.span();
        let is_suppressed = f.comments().is_span_suppressed(self.span());
        // The span ends in front of the `)`, so the parentheses are not part of the verbatim text
        let format_parameter = format_with(|f| {
            if is_suppressed {
                write!(f, [format_leading_comments(span), FormatSuppressedNode(self.span())]);
            } else {
                write!(f, [self.pattern(), self.type_annotation()]);
            }
        });

        let leading_comments = f.context().comments().comments_before(span.start);
        let leading_comment_with_break = leading_comments
            .iter()
            .any(|comment| comment.is_line() || comment.followed_by_newline());

        let trailing_comments =
            f.context().comments().comments_before_character(self.span().end, b')');
        let trailing_comment_with_break = trailing_comments
            .iter()
            .any(|comment| comment.is_line() || comment.preceded_by_newline());
        // `catch (e) // c`: a comment that ends its line or has a line of its own belongs to the parameter
        let comments_behind_paren = match self.parent() {
            AstNodes::CatchClause(clause) => {
                let comments = f.context().comments().comments_before(clause.body.span.start);
                let behind_param =
                    comments.partition_point(|comment| comment.span.start < self.span().end);
                let comments = &comments[(behind_param + trailing_comments.len())..];
                if comments.iter().any(is_own_line_or_end_of_line_comment) { comments } else { &[] }
            }
            _ => &[],
        };

        // Re-queried after the cursor advanced:
        // the pattern may have printed part of the earlier `trailing_comments` slice already.
        // One run: a block comment behind a line comment waits with it for the end of the line
        let write_trailing = |f: &mut JsFormatter<'_, 'a>| {
            let comments = f.context().comments();
            let trailing = match comments_behind_paren.last() {
                Some(last) => comments.comments_before(last.span.end),
                None => comments.comments_before_character(self.span().end, b')'),
            };
            write!(f, FormatTrailingComments::Comments(trailing));
        };

        if leading_comment_with_break
            || trailing_comment_with_break
            || comments_behind_paren
                .iter()
                .any(|comment| comment.is_line() || comment.preceded_by_newline())
        {
            write!(
                f,
                soft_block_indent(&format_with(|f| {
                    write!(f, [FormatLeadingComments::Comments(leading_comments)]);
                    write!(f, format_parameter);
                    write_trailing(f);
                }))
            );
        } else {
            write!(f, format_parameter);
            write_trailing(f);
        }

        // Bound the trailing print at the `)`:
        // the generic pass would claim an end-of-line comment past it and flush it beyond the catch body's `{`.
        // (Re-queried again: the branch above advances the cursor.)
        let remaining = f.context().comments().comments_before_character(self.span().end, b')');
        write!(f, FormatTrailingComments::Comments(remaining));

        write!(f, ")");
    }
}
