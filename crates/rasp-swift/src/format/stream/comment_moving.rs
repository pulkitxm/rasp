use super::ignore::{should_formatter_ignore, should_formatter_ignore_file};
use crate::format::convenience::{
    contains_newlines, has_any_preceding_comment, has_line_comment, joined,
};
use crate::syntax::{
    InfixOperatorExprSyntax, Kinds, SourceFileSyntax, Syntax, SyntaxKind, SyntaxNode,
    SyntaxRewriter, Trivia,
};

pub struct CommentMovingRewriter;

impl<'a> SyntaxRewriter<'a> for CommentMovingRewriter {
    const WANTED: Kinds = Kinds::one(SyntaxKind::InfixOperatorExpr);

    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        match node.kind() {
            SyntaxKind::Token => node,
            SyntaxKind::SourceFile
                if should_formatter_ignore_file(SourceFileSyntax::cast_unchecked(node)) =>
            {
                node
            }
            SyntaxKind::CodeBlockItem | SyntaxKind::MemberBlockItem
                if should_formatter_ignore(node) =>
            {
                node
            }
            SyntaxKind::InfixOperatorExpr => {
                let node = self.visit_children(node);
                move_comments_before_operator(InfixOperatorExprSyntax::cast_unchecked(node))
            }
            _ => self.visit_children(node),
        }
    }
}

fn move_comments_before_operator(node: InfixOperatorExprSyntax<'_>) -> Syntax<'_> {
    if !has_any_preceding_comment(*node.right_operand()) {
        return *node;
    }
    let arena = node.arena();
    let operator = node.operator();
    let operator_leading = operator.leading_trivia();
    let rhs_leading = node.right_operand().leading_trivia();
    let (operator_trailing, line_comment) = split_line_comment(operator.trailing_trivia());

    let mut left_operand = *node.left_operand();
    let new_operator_leading = if contains_newlines(operator_leading) {
        joined(
            arena,
            joined(arena, operator_leading, line_comment),
            rhs_leading,
        )
    } else {
        let trailing = joined(arena, left_operand.trailing_trivia(), line_comment);
        left_operand = left_operand.with_trailing_trivia(trailing);
        rhs_leading
    };
    let operator = operator
        .with_leading_trivia(new_operator_leading)
        .with_trailing_trivia(operator_trailing);
    let right_operand = node.right_operand().with_leading_trivia(&[]);

    node.with(InfixOperatorExprSyntax::LEFT_OPERAND, Some(left_operand))
        .with(InfixOperatorExprSyntax::OPERATOR, Some(operator))
        .with(InfixOperatorExprSyntax::RIGHT_OPERAND, Some(right_operand))
}

fn split_line_comment(trailing: Trivia<'_>) -> (Trivia<'_>, Trivia<'_>) {
    if has_line_comment(trailing) {
        trailing.split_at(trailing.len() - 1)
    } else {
        (trailing, &[])
    }
}
