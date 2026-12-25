use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, GenericSpecializationExprSyntax,
    MemberAccessExprSyntax, SyntaxCollection, SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("reduce_into", check).opt_in();

const REASON: &str = "Prefer `reduce(into:_:)` over `reduce(_:_:)` for copy-on-write types";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if let Some(name) = called_name(call).filter(|name| name.text() == "reduce")
            && (call.arguments().len() == 2
                || call.arguments().len() == 1 && call.trailing_closure().is_some())
            && let Some(first) = call.arguments().first()
            && first.label().is_none_or(|label| label.text().is_empty())
            && is_copy_on_write(first.expression())
        {
            report.at(name.start_position(), REASON);
        }
    }
}

fn called_name(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    let called = call.called_expression();
    if let Some(access) = called.as_::<MemberAccessExprSyntax<'_>>() {
        return Some(access.decl_name().base_name());
    }
    Some(called.as_::<DeclReferenceExprSyntax<'_>>()?.base_name())
}

fn is_copy_on_write(expression: ExprSyntax<'_>) -> bool {
    matches!(
        expression.kind(),
        SyntaxKind::ArrayExpr | SyntaxKind::DictionaryExpr | SyntaxKind::StringLiteralExpr
    ) || expression
        .as_::<FunctionCallExprSyntax<'_>>()
        .is_some_and(|call| is_copy_on_write_call(call.called_expression()))
}

fn is_copy_on_write_call(called: ExprSyntax<'_>) -> bool {
    if let Some(access) = called.as_::<MemberAccessExprSyntax<'_>>() {
        return access.decl_name().base_name().text() == "init"
            && access.base().is_some_and(is_copy_on_write_type);
    }
    is_copy_on_write(called) || is_copy_on_write_type(called)
}

fn is_copy_on_write_type(expression: ExprSyntax<'_>) -> bool {
    let name = match expression.as_::<GenericSpecializationExprSyntax<'_>>() {
        Some(generic) => generic.expression(),
        None => expression,
    };
    name.as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|name| matches!(name.base_name().text(), "Array" | "Dictionary" | "Set"))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_a_copied_initial_value() {
        assert_marked(
            "reduce_into",
            "",
            "a.↓reduce([]) { $0 + $1 }\na.reduce(0) { $0 + $1 }\na.reduce(into: []) { $0 += $1 }",
        );
    }
}
