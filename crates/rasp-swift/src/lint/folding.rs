use crate::operators::{Associativity, PrecedenceGroup, infix_precedence_group};
use crate::syntax::{
    AsExprSyntax, BinaryOperatorExprSyntax, ExprSyntax, InfixOperatorExprSyntax, IsExprSyntax,
};

pub fn folds_without_error(expression: ExprSyntax<'_>) -> bool {
    if let Some(cast) = expression.as_::<AsExprSyntax<'_>>() {
        return folds_without_error(cast.expression());
    }
    if let Some(cast) = expression.as_::<IsExprSyntax<'_>>() {
        return folds_without_error(cast.expression());
    }
    let Some(operation) = expression.as_::<InfixOperatorExprSyntax<'_>>() else {
        return true;
    };
    let Some(group) = precedence_group(operation) else {
        return false;
    };
    let is_ambiguous = group.associativity() == Associativity::None
        && operation
            .left_operand()
            .as_::<InfixOperatorExprSyntax<'_>>()
            .and_then(precedence_group)
            == Some(group);
    !is_ambiguous
        && folds_without_error(operation.left_operand())
        && folds_without_error(operation.right_operand())
}

fn precedence_group(operation: InfixOperatorExprSyntax<'_>) -> Option<PrecedenceGroup> {
    let operator = operation.operator().as_::<BinaryOperatorExprSyntax<'_>>()?;
    infix_precedence_group(operator.operator().text())
}
