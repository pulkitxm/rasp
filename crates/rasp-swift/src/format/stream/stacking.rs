use rustc_hash::FxHashSet;

use super::{LOOSE_CLOSE, TokenStreamCreator};
use crate::format::config::Configuration;
use crate::format::context::Repair;
use crate::format::token::{BreakKind, OpenBreakKind, Token};
use crate::syntax::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperatorRole {
    Assignment,
    Logical,
    RangeFormation,
    Other,
}

pub struct StackedIndentation<'a> {
    pub unindenting_node: Syntax<'a>,
    pub should_reset: bool,
    break_kind: OpenBreakKind,
    should_group: bool,
}

impl<'a> StackedIndentation<'a> {
    pub fn open_tokens(&self) -> Vec<Token<'a>> {
        let mut tokens = vec![Token::brk(BreakKind::Open(self.break_kind), 1)];
        if self.should_group {
            tokens.push(Token::OPEN);
        }
        tokens
    }

    pub fn close_tokens(&self) -> Vec<Token<'a>> {
        let mut tokens = vec![Token::brk(LOOSE_CLOSE, 0)];
        if self.should_group {
            tokens.push(Token::Close);
        }
        tokens
    }
}

impl<'a> TokenStreamCreator<'a> {
    pub fn arrange_initializer_indentation(&mut self, initializer: InitializerClauseSyntax<'a>) {
        match self.stacked_indentation_behavior(None, initializer.value()) {
            Some(stacked) => {
                self.after(initializer.equal(), &stacked.open_tokens());
                self.after(
                    stacked.unindenting_node.last_token(),
                    &stacked.close_tokens(),
                );
            }
            None => self.after(initializer.equal(), &[Token::BREAK]),
        }
    }

    pub fn stacked_indentation_behavior(
        &mut self,
        operator: Option<ExprSyntax<'a>>,
        rhs: ExprSyntax<'a>,
    ) -> Option<StackedIndentation<'a>> {
        if operator.is_some_and(|operator| operator_role(operator) == OperatorRole::Logical) {
            return Some(StackedIndentation {
                unindenting_node: outermost_enclosing_node(&self.closing_delimiter_tokens, *rhs)
                    .unwrap_or(*rhs),
                should_reset: true,
                break_kind: OpenBreakKind::Continuation,
                should_group: true,
            });
        }

        if let Some(ternary) = rhs.as_::<TernaryExprSyntax<'a>>() {
            return Some(StackedIndentation {
                unindenting_node: *ternary.condition(),
                should_reset: false,
                break_kind: OpenBreakKind::Continuation,
                should_group: true,
            });
        }

        if let Some(parenthesized) = parenthesized_leftmost_expr(rhs) {
            return self.parenthesized_indentation(rhs, parenthesized);
        }

        if let Some(string_literal) = leftmost_multiline_string_literal(rhs) {
            self.pending_multiline_string_break_kinds
                .insert(string_literal.id(), BreakKind::Same);
            return Some(StackedIndentation {
                unindenting_node: *string_literal,
                should_reset: false,
                break_kind: OpenBreakKind::Block,
                should_group: false,
            });
        }

        let conditional = leftmost_expr(rhs, |expression| {
            matches!(
                expression.kind(),
                SyntaxKind::IfExpr | SyntaxKind::SwitchExpr
            )
        })?;
        Some(StackedIndentation {
            unindenting_node: *conditional,
            should_reset: false,
            break_kind: OpenBreakKind::Block,
            should_group: true,
        })
    }

    fn precedes_tight_range_operator(&self, parenthesized: TupleExprSyntax<'a>) -> bool {
        parenthesized
            .parent()
            .and_then(|parent| parent.as_::<InfixOperatorExprSyntax<'a>>())
            .is_some_and(|infix| {
                infix.left_operand().id() == parenthesized.id()
                    && !should_require_whitespace(infix.operator(), self.config)
            })
    }

    fn parenthesized_indentation(
        &mut self,
        rhs: ExprSyntax<'a>,
        parenthesized: TupleExprSyntax<'a>,
    ) -> Option<StackedIndentation<'a>> {
        let enclosing = outermost_enclosing_node(&self.closing_delimiter_tokens, *rhs);
        if enclosing.is_none()
            && let Some(string_literal) = parenthesized
                .elements()
                .first()
                .and_then(|element| multiline_string_literal(element.expression()))
        {
            self.pending_multiline_string_break_kinds
                .insert(string_literal.id(), BreakKind::Continue);
            return None;
        }
        if enclosing.is_none()
            && self.repairs.contains(&Repair::KeepRanges)
            && self.precedes_tight_range_operator(parenthesized)
        {
            return None;
        }
        Some(StackedIndentation {
            unindenting_node: enclosing.unwrap_or(*parenthesized),
            should_reset: enclosing.is_some(),
            break_kind: OpenBreakKind::Continuation,
            should_group: false,
        })
    }
}

fn operator_role(operator: ExprSyntax<'_>) -> OperatorRole {
    let Some(binary) = operator.as_::<BinaryOperatorExprSyntax<'_>>() else {
        return OperatorRole::Other;
    };
    match binary.operator().text() {
        "*=" | "&*=" | "/=" | "%=" | "+=" | "&+=" | "-=" | "&-=" | "<<=" | "&<<=" | ">>="
        | "&>>=" | "&=" | "^=" | "|=" => OperatorRole::Assignment,
        "&&" | "||" => OperatorRole::Logical,
        "..." | "..<" => OperatorRole::RangeFormation,
        _ => OperatorRole::Other,
    }
}

pub fn is_assigning_operator(operator: ExprSyntax<'_>) -> bool {
    operator.is::<AssignmentExprSyntax<'_>>() || operator_role(operator) == OperatorRole::Assignment
}

pub fn should_require_whitespace(operator: ExprSyntax<'_>, config: &Configuration) -> bool {
    if config.spaces_around_range_formation_operators
        || operator_role(operator) != OperatorRole::RangeFormation
    {
        return true;
    }
    let follows_postfix_operator = operator
        .previous_token()
        .is_some_and(|token| token.token_kind() == TokenKind::PostfixOperator);
    let precedes_prefix_operator_or_period = operator.next_token().is_some_and(|token| {
        matches!(
            token.token_kind(),
            TokenKind::PrefixOperator | TokenKind::Period
        )
    });
    follows_postfix_operator || precedes_prefix_operator_or_period
}

pub fn keyword_modified_expression(node: Syntax<'_>) -> Option<ExprSyntax<'_>> {
    match node.kind() {
        SyntaxKind::TryExpr => Some(TryExprSyntax::cast_unchecked(node).expression()),
        SyntaxKind::AwaitExpr => Some(AwaitExprSyntax::cast_unchecked(node).expression()),
        SyntaxKind::UnsafeExpr => Some(UnsafeExprSyntax::cast_unchecked(node).expression()),
        _ => None,
    }
}

fn is_compound_expression(expression: ExprSyntax<'_>) -> bool {
    if let Some(inner) = keyword_modified_expression(*expression) {
        return is_compound_expression(inner);
    }
    match expression.kind() {
        SyntaxKind::InfixOperatorExpr
        | SyntaxKind::TernaryExpr
        | SyntaxKind::IsExpr
        | SyntaxKind::AsExpr => true,
        SyntaxKind::TupleExpr => TupleExprSyntax::cast_unchecked(*expression)
            .elements()
            .only()
            .is_some_and(|element| is_compound_expression(element.expression())),
        _ => false,
    }
}

pub fn is_groupable_right_hand_side(expression: ExprSyntax<'_>) -> bool {
    is_compound_expression(expression) && leftmost_multiline_string_literal(expression).is_none()
}

fn parenthesized_leftmost_expr(expression: ExprSyntax<'_>) -> Option<TupleExprSyntax<'_>> {
    match expression.kind() {
        SyntaxKind::TupleExpr => {
            let tuple = TupleExprSyntax::cast_unchecked(*expression);
            (tuple.elements().len() == 1).then_some(tuple)
        }
        SyntaxKind::InfixOperatorExpr => {
            let infix = InfixOperatorExprSyntax::cast_unchecked(*expression);
            parenthesized_leftmost_expr(infix.left_operand())
        }
        SyntaxKind::TernaryExpr => {
            let ternary = TernaryExprSyntax::cast_unchecked(*expression);
            parenthesized_leftmost_expr(ternary.condition())
        }
        _ => None,
    }
}

fn leftmost_expr(
    expression: ExprSyntax<'_>,
    predicate: fn(ExprSyntax<'_>) -> bool,
) -> Option<ExprSyntax<'_>> {
    if predicate(expression) {
        return Some(expression);
    }
    leftmost_expr(leftmost_subexpression(expression)?, predicate)
}

fn leftmost_subexpression(expression: ExprSyntax<'_>) -> Option<ExprSyntax<'_>> {
    let node = *expression;
    match node.kind() {
        SyntaxKind::InfixOperatorExpr => {
            Some(InfixOperatorExprSyntax::cast_unchecked(node).left_operand())
        }
        SyntaxKind::AsExpr => Some(AsExprSyntax::cast_unchecked(node).expression()),
        SyntaxKind::IsExpr => Some(IsExprSyntax::cast_unchecked(node).expression()),
        SyntaxKind::ForceUnwrapExpr => {
            Some(ForceUnwrapExprSyntax::cast_unchecked(node).expression())
        }
        SyntaxKind::OptionalChainingExpr => {
            Some(OptionalChainingExprSyntax::cast_unchecked(node).expression())
        }
        SyntaxKind::PostfixOperatorExpr => {
            Some(PostfixOperatorExprSyntax::cast_unchecked(node).expression())
        }
        SyntaxKind::PrefixOperatorExpr => {
            Some(PrefixOperatorExprSyntax::cast_unchecked(node).expression())
        }
        SyntaxKind::TernaryExpr => Some(TernaryExprSyntax::cast_unchecked(node).condition()),
        SyntaxKind::FunctionCallExpr => {
            Some(FunctionCallExprSyntax::cast_unchecked(node).called_expression())
        }
        SyntaxKind::SubscriptCallExpr => {
            Some(SubscriptCallExprSyntax::cast_unchecked(node).called_expression())
        }
        SyntaxKind::MemberAccessExpr => MemberAccessExprSyntax::cast_unchecked(node).base(),
        SyntaxKind::PostfixIfConfigExpr => PostfixIfConfigExprSyntax::cast_unchecked(node).base(),
        _ => None,
    }
}

fn multiline_string_literal(expression: ExprSyntax<'_>) -> Option<StringLiteralExprSyntax<'_>> {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .filter(|string| string.opening_quote().token_kind() == TokenKind::MultilineStringQuote)
}

pub fn leftmost_multiline_string_literal(
    expression: ExprSyntax<'_>,
) -> Option<StringLiteralExprSyntax<'_>> {
    leftmost_expr(expression, |expression| {
        multiline_string_literal(expression).is_some()
    })
    .and_then(multiline_string_literal)
}

pub fn outermost_enclosing_node<'a>(
    closing_delimiter_tokens: &FxHashSet<u32>,
    node: Syntax<'a>,
) -> Option<Syntax<'a>> {
    let next_closing_delimiter_parent = |node: Syntax<'a>| {
        node.last_token()?
            .next_token()
            .filter(|token| closing_delimiter_tokens.contains(&token.id()))?
            .parent()
    };
    let mut enclosing = next_closing_delimiter_parent(node)?;
    while let Some(parent) = next_closing_delimiter_parent(enclosing) {
        enclosing = parent;
    }
    Some(enclosing)
}
