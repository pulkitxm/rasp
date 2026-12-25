use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::with_children;
use crate::syntax::{
    ExprSyntax, ExpressionPatternSyntax, ForStmtSyntax, ForceUnwrapExprSyntax,
    FunctionCallExprSyntax, IdentifierPatternSyntax, Kinds, MatchingPatternConditionSyntax,
    MemberAccessExprSyntax, OptionalChainingExprSyntax, PatternExprSyntax, PatternSyntax,
    SwitchCaseItemSyntax, Syntax, SyntaxKind, SyntaxRewriter, TokenSyntax, TupleExprSyntax,
    ValueBindingPatternSyntax,
};

pub struct UseLetInEveryBoundCaseVariable<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for UseLetInEveryBoundCaseVariable<'a> {
    const NAME: &'static str = "UseLetInEveryBoundCaseVariable";
    const CHANGES: Kinds = Kinds::of(&[
        SyntaxKind::MatchingPatternCondition,
        SyntaxKind::SwitchCaseItem,
        SyntaxKind::ForStmt,
    ]);
    const PROMISE: Promise = Promise::SameWordsBut(&["let", "var"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if let Some(condition) = node.as_::<MatchingPatternConditionSyntax<'a>>()
            && let Some(pattern) = distribute_binding_through_pattern(condition.pattern())
        {
            return with_children(
                node,
                &[(MatchingPatternConditionSyntax::PATTERN, Some(pattern))],
            );
        }
        if let Some(item) = node.as_::<SwitchCaseItemSyntax<'a>>()
            && let Some(pattern) = distribute_binding_through_pattern(item.pattern())
        {
            return with_children(node, &[(SwitchCaseItemSyntax::PATTERN, Some(pattern))])
                .with_leading_trivia(node.leading_trivia());
        }
        if let Some(statement) = node.as_::<ForStmtSyntax<'a>>()
            && statement.case_keyword().is_some()
            && let Some(pattern) = distribute_binding_through_pattern(statement.pattern())
        {
            return with_children(node, &[(ForStmtSyntax::PATTERN, Some(pattern))]);
        }
        self.visit_children(node)
    }
}

fn distribute_binding_through_pattern(pattern: PatternSyntax<'_>) -> Option<Syntax<'_>> {
    let binding_pattern = pattern.as_::<ValueBindingPatternSyntax<'_>>()?;
    let expression_pattern = binding_pattern
        .pattern()
        .as_::<ExpressionPatternSyntax<'_>>()?;
    let mut binder = IdentifierBinder {
        binding_specifier: binding_pattern.binding_specifier().with_leading_trivia(&[]),
    };
    let expression = binder.bind_in_expression(expression_pattern.expression())?;
    Some(with_children(
        *expression_pattern,
        &[(ExpressionPatternSyntax::EXPRESSION, Some(expression))],
    ))
}

struct IdentifierBinder<'a> {
    binding_specifier: Syntax<'a>,
}

impl<'a> IdentifierBinder<'a> {
    fn bind_in_expression(&mut self, expression: ExprSyntax<'a>) -> Option<Syntax<'a>> {
        if let Some(optional) = expression.as_::<OptionalChainingExprSyntax<'a>>() {
            return self.bind_in_postfix(
                *expression,
                optional.expression(),
                optional.question_mark(),
            );
        }
        if let Some(forced) = expression.as_::<ForceUnwrapExprSyntax<'a>>() {
            return self.bind_in_postfix(
                *expression,
                forced.expression(),
                forced.exclamation_mark(),
            );
        }
        if let Some(call) = expression.as_::<FunctionCallExprSyntax<'a>>()
            && call.called_expression().is::<MemberAccessExprSyntax<'a>>()
        {
            let arguments = self.visit(*call.arguments());
            return Some(with_children(
                *call,
                &[(FunctionCallExprSyntax::ARGUMENTS, Some(arguments))],
            ));
        }
        let tuple = expression.as_::<TupleExprSyntax<'a>>()?;
        let elements = self.visit(*tuple.elements());
        Some(with_children(
            *tuple,
            &[(TupleExprSyntax::ELEMENTS, Some(elements))],
        ))
    }

    fn bind_in_postfix(
        &mut self,
        node: Syntax<'a>,
        expression: ExprSyntax<'a>,
        operator: TokenSyntax<'a>,
    ) -> Option<Syntax<'a>> {
        let expression = self.bind_in_expression(expression)?;
        let operator = operator.with_leading_trivia(&[]);
        Some(with_children(
            node,
            &[(0, Some(expression)), (1, Some(operator))],
        ))
    }
}

impl<'a> SyntaxRewriter<'a> for IdentifierBinder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let identifier = node
            .as_::<PatternExprSyntax<'a>>()
            .map(PatternExprSyntax::pattern)
            .filter(|pattern| pattern.is::<IdentifierPatternSyntax<'a>>());
        let Some(identifier) = identifier else {
            return self.visit_children(node);
        };
        let arena = node.arena();
        let binding = arena.raw_layout(
            SyntaxKind::ValueBindingPattern,
            &[Some(self.binding_specifier.raw()), Some(identifier.raw())],
        );
        with_children(
            node,
            &[(PatternExprSyntax::PATTERN, Some(arena.root(binding)))],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::UseLetInEveryBoundCaseVariable;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    const RULE: &str = UseLetInEveryBoundCaseVariable::NAME;

    #[test]
    fn bindings_move_into_switch_cases() {
        assert_formatting(
            RULE,
            "switch value {
case let .label(x, y)?: break
case var (.a(x), y)!: break
case let .plain: break
case .already(let x), let x as Int: break
}
",
            "switch value {
case .label(let x, let y)?: break
case (.a(var x), var y)!: break
case let .plain: break
case .already(let x), let x as Int: break
}
",
        );
    }

    #[test]
    fn bindings_move_into_conditions_and_loops() {
        assert_formatting(
            RULE,
            "if case let .label(x, _) = value {}
for case let (first, second)? in values {}
for let value in values {}
",
            "if case .label(let x, _) = value {}
for case (let first, let second)? in values {}
for let value in values {}
",
        );
    }
}
