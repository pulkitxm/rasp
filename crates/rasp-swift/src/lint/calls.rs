use super::file::File;
use crate::syntax::{
    BinaryOperatorExprSyntax, ClosureExprSyntax, ClosureParameterClauseSyntax,
    ClosureParameterListSyntax, ClosureShorthandParameterListSyntax, DeclReferenceExprSyntax,
    ExprSyntax, ForceUnwrapExprSyntax, FunctionCallExprSyntax, IntegerLiteralExprSyntax,
    LabeledExprListSyntax, LabeledExprSyntax, MemberAccessExprSyntax, OptionalChainingExprSyntax,
    PrefixOperatorExprSyntax, StringLiteralExprSyntax, StringSegmentSyntax,
    SubscriptCallExprSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenSyntax, TupleExprSyntax,
};

pub fn as_call(expression: ExprSyntax<'_>) -> Option<FunctionCallExprSyntax<'_>> {
    let inner = match expression.as_::<TupleExprSyntax<'_>>() {
        Some(tuple) => tuple.elements().only()?.expression(),
        None => expression,
    };
    inner.as_()
}

pub fn called_member(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    let called = call
        .called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()?;
    Some(called.decl_name().base_name())
}

pub fn called_function(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    let called = call
        .called_expression()
        .as_::<DeclReferenceExprSyntax<'_>>()?;
    Some(called.base_name())
}

pub fn calls_without_message<'a>(
    file: &File<'a>,
    function: &str,
) -> impl Iterator<Item = FunctionCallExprSyntax<'a>> {
    file.nodes::<FunctionCallExprSyntax<'_>>()
        .filter(move |call| called_function(*call).is_some_and(|name| name.text() == function))
        .filter(|call| {
            call.arguments().is_empty()
                || call
                    .arguments()
                    .only()
                    .is_some_and(|argument| is_empty_string(argument.expression()))
        })
}

pub fn is_empty_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .and_then(|literal| literal.segments().only())
        .and_then(|segment| segment.as_::<StringSegmentSyntax<'_>>())
        .is_some_and(|segment| segment.content().text().is_empty())
}

pub fn called_before<'a>(
    access: MemberAccessExprSyntax<'a>,
    method: &str,
) -> Option<FunctionCallExprSyntax<'a>> {
    access
        .base()
        .and_then(as_call)
        .filter(|call| called_member(*call).is_some_and(|name| name.text() == method))
}

pub fn is_scalar_literal(expression: ExprSyntax<'_>) -> bool {
    matches!(
        expression.kind(),
        SyntaxKind::BooleanLiteralExpr
            | SyntaxKind::FloatLiteralExpr
            | SyntaxKind::IntegerLiteralExpr
            | SyntaxKind::NilLiteralExpr
            | SyntaxKind::StringLiteralExpr
    ) || expression
        .as_::<PrefixOperatorExprSyntax<'_>>()
        .is_some_and(|negation| {
            negation.operator().text() == "-"
                && matches!(
                    negation.expression().kind(),
                    SyntaxKind::FloatLiteralExpr | SyntaxKind::IntegerLiteralExpr
                )
        })
}

pub fn is_plain_value(expression: ExprSyntax<'_>) -> bool {
    let mut inner = expression;
    while let Some(member) = inner.as_::<MemberAccessExprSyntax<'_>>() {
        let Some(base) = member.base() else {
            return false;
        };
        inner = base;
    }
    inner
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|name| name.argument_names().is_none())
        || is_scalar_literal(inner)
}

pub fn is_zero(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<IntegerLiteralExprSyntax<'_>>()
        .is_some_and(|literal| {
            let text = literal.literal().text();
            let digits = ["0x", "0b", "0o"]
                .iter()
                .find_map(|prefix| text.strip_prefix(prefix))
                .unwrap_or(text);
            digits.bytes().all(|byte| matches!(byte, b'0' | b'_'))
        })
}

pub fn compared_literals<'a>(file: &File<'a>) -> impl Iterator<Item = (usize, ExprSyntax<'a>)> {
    file.nodes::<BinaryOperatorExprSyntax<'_>>()
        .filter(|operator| matches!(operator.operator().text(), "==" | "!="))
        .filter_map(|operator| {
            let before = operator.previous_sibling()?;
            let after = operator.next_sibling()?;
            Some((
                before.end_position_before_trailing_trivia(),
                leftmost_literal(after)?,
            ))
        })
}

fn leftmost_literal(expression: Syntax<'_>) -> Option<ExprSyntax<'_>> {
    called_node(expression).map_or_else(|| expression.as_(), leftmost_literal)
}

pub fn called_node(node: Syntax<'_>) -> Option<Syntax<'_>> {
    node.child(match node.kind() {
        SyntaxKind::ForceUnwrapExpr => ForceUnwrapExprSyntax::EXPRESSION,
        SyntaxKind::FunctionCallExpr => FunctionCallExprSyntax::CALLED_EXPRESSION,
        SyntaxKind::MemberAccessExpr => MemberAccessExprSyntax::BASE,
        SyntaxKind::OptionalChainingExpr => OptionalChainingExprSyntax::EXPRESSION,
        SyntaxKind::SubscriptCallExpr => SubscriptCallExprSyntax::CALLED_EXPRESSION,
        _ => return None,
    })
}

pub fn only_closure(call: FunctionCallExprSyntax<'_>) -> Option<ClosureExprSyntax<'_>> {
    let arguments = call.arguments();
    if arguments.is_empty() {
        return call.trailing_closure();
    }
    arguments.only()?.expression().as_()
}

pub fn starts_uppercase(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

pub fn labeled_argument<'a>(
    arguments: LabeledExprListSyntax<'a>,
    label: &str,
) -> Option<LabeledExprSyntax<'a>> {
    arguments
        .iter()
        .find(|argument| argument.label().is_some_and(|name| name.text() == label))
}

pub fn closure_parameters(
    closure: ClosureExprSyntax<'_>,
) -> Option<ClosureParameterListSyntax<'_>> {
    let clause = closure.signature()?.parameter_clause()?;
    Some(
        clause
            .as_::<ClosureParameterClauseSyntax<'_>>()?
            .parameters(),
    )
}

pub fn closure_parameter(closure: ClosureExprSyntax<'_>) -> Option<&str> {
    let Some(clause) = closure
        .signature()
        .and_then(|signature| signature.parameter_clause())
    else {
        return Some("$0");
    };
    if let Some(names) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
        return Some(names.only()?.name().text());
    }
    let parameters = closure_parameters(closure)?;
    if parameters.is_empty() {
        return Some("$0");
    }
    let parameter = parameters.only()?;
    let name = parameter.second_name().unwrap_or(parameter.first_name());
    Some(name.text())
}

pub fn is_plain_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .is_some_and(|literal| {
            literal
                .segments()
                .iter()
                .all(|segment| segment.kind() == SyntaxKind::StringSegment)
        })
}
