use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::syntax::{
    ConditionElementSyntax, DiscardAssignmentExprSyntax, ExprSyntax, ExpressionPatternSyntax,
    Keyword, Kinds, OptionalBindingConditionSyntax, Syntax, SyntaxKind, SyntaxRewriter, TokenKind,
    TriviaPiece,
};

#[derive(Debug)]
pub struct UseExplicitNilCheckInConditions<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseExplicitNilCheckInConditions<'a> {
    const NAME: &'static str = "UseExplicitNilCheckInConditions";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::ConditionElement]);
    const PROMISE: Promise = Promise::SameWordsBut(&["let", "_", "=", "!=", "nil", "(", ")"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(element) = node.as_::<ConditionElementSyntax<'a>>() else {
            return self.visit_children(node);
        };
        discarded_value(element).map_or(node, |value| {
            let condition = make_inequality(value)
                .with_leading_trivia(node.leading_trivia())
                .with_trailing_trivia(value.trailing_trivia());
            node.with(ConditionElementSyntax::CONDITION, Some(condition))
        })
    }
}

fn discarded_value(element: ConditionElementSyntax<'_>) -> Option<ExprSyntax<'_>> {
    let binding = element
        .condition()
        .as_::<OptionalBindingConditionSyntax<'_>>()?;
    let initializer = binding.initializer()?;
    let is_discarded = binding
        .pattern()
        .as_::<ExpressionPatternSyntax<'_>>()
        .is_some_and(|pattern| pattern.expression().is::<DiscardAssignmentExprSyntax<'_>>());
    (is_discarded && binding.type_annotation().is_none()).then(|| initializer.value())
}

fn make_inequality(value: ExprSyntax<'_>) -> Syntax<'_> {
    let arena = value.arena();
    let space = [TriviaPiece::Spaces(1)];
    let left_operand = adding_parentheses_if_necessary(value.with_trailing_trivia(&space));
    let operator = arena.token(
        TokenKind::BinaryOperator,
        "!=",
        &[],
        &[TriviaPiece::Spaces(1)],
    );
    let operator = arena.raw_layout(SyntaxKind::BinaryOperatorExpr, &[Some(operator.raw())]);
    let nil_keyword = arena.keyword(Keyword::Nil, &[], &[]);
    let nil = arena.raw_layout(SyntaxKind::NilLiteralExpr, &[Some(nil_keyword.raw())]);
    arena.root(arena.raw_layout(
        SyntaxKind::InfixOperatorExpr,
        &[Some(left_operand.raw()), Some(operator), Some(nil)],
    ))
}

fn adding_parentheses_if_necessary(expr: Syntax<'_>) -> Syntax<'_> {
    match expr.kind() {
        SyntaxKind::TryExpr | SyntaxKind::TernaryExpr | SyntaxKind::InfixOperatorExpr => {
            adding_parentheses(expr)
        }
        _ => expr,
    }
}

fn adding_parentheses(expr: Syntax<'_>) -> Syntax<'_> {
    let arena = expr.arena();
    let left_paren = arena.punctuation(TokenKind::LeftParen, expr.leading_trivia(), &[]);
    let right_paren = arena.punctuation(TokenKind::RightParen, &[], expr.trailing_trivia());
    let element = arena.raw_layout(
        SyntaxKind::LabeledExpr,
        &[None, None, Some(expr.trimmed().raw()), None],
    );
    let elements = arena.raw_layout(SyntaxKind::LabeledExprList, &[Some(element)]);
    arena.root(arena.raw_layout(
        SyntaxKind::TupleExpr,
        &[
            Some(left_paren.raw()),
            Some(elements),
            Some(right_paren.raw()),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::UseExplicitNilCheckInConditions;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = UseExplicitNilCheckInConditions::NAME;

    #[test]
    fn if_expressions() {
        assert_exact_formatting(
            RULE,
            "if let _ = x {}
if let x = y, let _ = x.m {}
if let x = y {} else if let _ = z {}",
            "if x != nil {}
if let x = y, x.m != nil {}
if let x = y {} else if z != nil {}",
        );
    }

    #[test]
    fn guard_statements() {
        assert_exact_formatting(
            RULE,
            "guard let _ = x else {}
guard let x = y, let _ = x.m else {}",
            "guard x != nil else {}
guard let x = y, x.m != nil else {}",
        );
    }

    #[test]
    fn while_statements() {
        assert_exact_formatting(
            RULE,
            "while let _ = x {}
while let x = y, let _ = x.m {}",
            "while x != nil {}
while let x = y, x.m != nil {}",
        );
    }

    #[test]
    fn trivia_preservation() {
        assert_exact_formatting(
            RULE,
            "if /*comment*/ let _ = x /*comment*/ {}
if let _ = x // comment
{}",
            "if /*comment*/ x != nil /*comment*/ {}
if x != nil // comment
{}",
        );
    }

    #[test]
    fn do_not_drop_trailing_comma_in_condition_list() {
        assert_exact_formatting(
            RULE,
            "if let _ = x, let _ = y {}",
            "if x != nil, y != nil {}",
        );
    }

    #[test]
    fn add_necessary_parentheses_around_try_expr() {
        assert_exact_formatting(
            RULE,
            "if let _ = try? x {}
if let _ = try x {}",
            "if (try? x) != nil {}
if (try x) != nil {}",
        );
    }

    #[test]
    fn add_necessary_parentheses_around_ternary_expr() {
        assert_exact_formatting(RULE, "if let _ = x ? y : z {}", "if (x ? y : z) != nil {}");
    }

    #[test]
    fn add_necessary_parentheses_around_same_or_lower_precedence_operator() {
        assert_exact_formatting(
            RULE,
            "if let _ = x && y {}
if let _ = x == y {}",
            "if (x && y) != nil {}
if (x == y) != nil {}",
        );
    }

    #[test]
    fn type_annotations() {
        assert_exact_formatting(
            RULE,
            "if let _: F = foo() {}
if let _: S? = foo() {}",
            "if let _: F = foo() {}
if let _: S? = foo() {}",
        );
    }
}
