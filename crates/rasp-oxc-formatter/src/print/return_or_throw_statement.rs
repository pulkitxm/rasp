use oxc_ast::ast::*;
use oxc_span::{GetSpan, Span};

use crate::{
    Format,
    ast_nodes::AstNode,
    format_args,
    formatter::{
        prelude::*,
        trivia::{DanglingIndentMode, FormatDanglingComments},
    },
    print::{
        comments_leading_member,
        semicolon::{OptionalSemicolon, assignment_chain_leaf_end},
    },
    utils::{
        experimental_conditional::has_nested_conditional, expression::LeftSide,
        format_node_without_trailing_comments::format_content_without_comments_after,
        typecast::is_cast_target,
    },
    write,
};

use super::FormatWrite;

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ReturnStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ReturnAndThrowStatement::ReturnStatement(self).fmt(f);
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, ThrowStatement<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        ReturnAndThrowStatement::ThrowStatement(self).fmt(f);
    }
}

// `yield` lays out its argument as `return` and `throw` do
impl<'a> FormatWrite<'a> for AstNode<'_, 'a, YieldExpression<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, ["yield", self.delegate().then_some("*")]);
        if let Some(argument) = &self.argument() {
            write!(f, [space(), FormatAdjacentArgument(argument)]);
        }
    }
}

/// Unified enum for statements that have an optional argument (return/throw)
pub enum ReturnAndThrowStatement<'a, 'b> {
    ReturnStatement(&'b AstNode<'b, 'a, ReturnStatement<'a>>),
    ThrowStatement(&'b AstNode<'b, 'a, ThrowStatement<'a>>),
}

impl<'a, 'b> ReturnAndThrowStatement<'a, 'b> {
    /// Get the keyword token for this statement
    fn keyword(&self) -> &'static str {
        match self {
            Self::ReturnStatement(_) => "return",
            Self::ThrowStatement(_) => "throw",
        }
    }

    /// Get the argument expression if present
    fn argument(&self) -> Option<AstNode<'b, 'a, Expression<'a>>> {
        match self {
            Self::ReturnStatement(node) => node.argument(),
            Self::ThrowStatement(node) => Some(node.argument()),
        }
    }

    fn span(&self) -> Span {
        match self {
            Self::ReturnStatement(node) => node.span,
            Self::ThrowStatement(node) => node.span,
        }
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for ReturnAndThrowStatement<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, self.keyword());

        if let Some(argument) = self.argument() {
            write!(f, space());
            let argument_leaf_end = assignment_chain_leaf_end(argument.as_ref(), f);
            if f.comments().has_comment_in_range(argument_leaf_end, self.span().end) {
                // Comments inside the argument's source parentheses belong to the argument
                // and stay in place (`return (\n  a && b // c\n);` keeps the comment inside, like Prettier);
                // only comments after the closing paren are dangling comments.
                // Unlike `FormatContentWithSemicolon` they move even without a source `;` (ASI),
                // matching Prettier's dangling-comment handling for return/throw.
                // ... except when the chain-leaf walk descended into the argument:
                // the chain's inner parens are dropped, so comments inside them move too
                let argument_end = if argument_leaf_end < argument.span().end {
                    argument_leaf_end
                } else {
                    f.comments().end_including_source_parens(argument.span().end, self.span().end)
                };
                if f.comments().has_trailing_suppression_comment(argument_end) {
                    // Keep a trailing suppression comment visible to the argument,
                    // so it preserves its original text.
                    write!(f, FormatAdjacentArgument(&argument));
                } else {
                    // Hide the argument's dangling comments so they are printed
                    // after the semicolon by the dangling comments logic below.
                    format_content_without_comments_after(
                        &FormatAdjacentArgument(&argument),
                        argument_end,
                        f,
                    );
                }
            } else {
                // The common case:
                // no comment between the argument and the end of the statement, nothing to relocate.
                write!(f, FormatAdjacentArgument(&argument));
            }
        }

        // The semicolon goes before the dangling comments, like Prettier:
        // `return foo /* comment */;` -> `return foo; /* comment */`
        // Own-line comments stay own-line:
        // from the first one on, comments are left for a later pass (the next node's leading comments),
        // also like Prettier, whose statement `locEnd` excludes the trailing `;`.
        let dangling_comments = f.context().comments().comments_before(self.span().end);
        let same_line_count =
            dangling_comments.iter().take_while(|c| !c.preceded_by_newline()).count();
        let dangling_comments = &dangling_comments[..same_line_count];

        write!(f, OptionalSemicolon);

        if !dangling_comments.is_empty() {
            write!(
                f,
                [
                    space(),
                    FormatDanglingComments::Comments {
                        comments: dangling_comments,
                        indent: DanglingIndentMode::None
                    }
                ]
            );
        }
    }
}

struct FormatAdjacentArgument<'a, 'b>(pub &'b AstNode<'b, 'a, Expression<'a>>);

impl<'a> Format<'a, JsFormatContext<'a>> for FormatAdjacentArgument<'a, '_> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let argument = self.0;

        // JSX brings its own parentheses, ignored code does not
        let needs_parentheses = if argument.is_jsx() {
            let comments = f.comments();
            let Span { start, end, .. } = argument.span();
            comments.is_span_suppressed(argument.span())
                && (comments.has_comment_before(start)
                    || comments.has_comment_in_range(
                        end,
                        comments.end_including_source_parens(end, argument.parent().span().end),
                    ))
        } else {
            has_argument_leading_comments(argument, f)
        };
        if needs_parentheses {
            write!(f, [token("("), &block_indent(&argument), token(")")]);
        } else if is_cast_target(argument.span(), f) {
            write!(f, argument);
        } else if argument.is_binaryish()
            || matches!(argument.as_ref(), Expression::PrivateInExpression(_))
            || is_nested_experimental_ternary(argument, f)
        {
            write!(
                f,
                [group(&format_args!(
                    if_group_breaks(&token("(")),
                    soft_block_indent(&argument),
                    if_group_breaks(&token(")"))
                ))]
            );
        } else if matches!(argument.as_ref(), Expression::SequenceExpression(_))
            && !is_cast_target(argument.span(), f)
        {
            write!(f, [group(&format_args!(token("("), soft_block_indent(&argument), token(")")))]);
        } else {
            write!(f, argument);
        }
    }
}

fn is_nested_experimental_ternary(argument: &Expression<'_>, f: &JsFormatter<'_, '_>) -> bool {
    f.options().experimental_ternaries
        && matches!(
            argument,
            Expression::ConditionalExpression(conditional) if has_nested_conditional(conditional, f)
        )
}

/// Tests if the passed in argument has any leading comments. This is the case if
/// * the argument has any leading comment
/// * the argument's left side has any leading comment.
///
/// Traversing the left nodes is necessary in case the first node is parenthesized because
/// parentheses will be removed (and be re-added by the return statement, but only if the argument breaks)
pub fn has_argument_leading_comments(
    argument: &AstNode<Expression>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let comments = f.context().comments();

    // Comments inside type cast parens (e.g., `/** @type {X} */ (/* here */ expr)`) are handled
    // by `format_type_cast_comment_node` and should not trigger outer parenthesization.
    let type_cast_comment_end = comments
        .get_type_cast_comment_index(argument.span())
        .map(|idx| comments.unprinted_comments()[idx].span.end);

    for left_side in LeftSide::Expression(argument.inner()).iter() {
        let start = left_side.span().start;
        let leading_comments = comments.comments_before(start);

        if leading_comments.iter().any(|comment| {
            (comment.is_multiline_block() || comment.followed_by_newline())
                && type_cast_comment_end.is_none_or(|end| comment.span.start < end)
        }) {
            return true;
        }

        // Prettier attaches an own-line comment behind a member's object to the whole member,
        // so it prints in front of the argument and would end the statement without the parentheses:
        // ```js
        // return (
        //   // c
        //   a.b++
        // );
        // ```
        if let Some(member) = left_side.as_member_expression() {
            let has_leading_own_line_comment = !comments_leading_member(member, f).is_empty()
                || !member.is_computed()
                    && comments
                        .comments_in_range(member.object().span().end, member.span().end)
                        .iter()
                        .any(|comment| {
                            comment.preceded_by_newline()
                                && type_cast_comment_end.is_none_or(|end| comment.span.start < end)
                        });

            if has_leading_own_line_comment {
                return true;
            }
        }
    }

    false
}
