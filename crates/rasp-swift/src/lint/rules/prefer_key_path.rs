use super::Rule;
use crate::lint::calls::{called_function, called_member, closure_parameter};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    BinaryOperatorExprSyntax, ClosureExprSyntax, DeclReferenceExprSyntax, FunctionCallExprSyntax,
    MemberAccessExprSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("prefer_key_path", check).opt_in();

const REASON: &str = "Use a key path argument instead of a closure with property access";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let restricts = options.bool("restrict_to_standard_functions", true);
    let ignores_identity = options.bool("ignore_identity_closures", false);
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        let Some(members) = accessed_members(closure) else {
            continue;
        };
        if ignores_identity && members == 0 || !accepts_key_path(closure, restricts) {
            continue;
        }
        report.at(closure.start_position(), REASON);
    }
}

fn accessed_members(closure: ClosureExprSyntax<'_>) -> Option<usize> {
    let parameter = closure_parameter(closure)?;
    let mut expression = closure.statements().only()?.item();
    let mut members = 0;
    while let Some(access) = expression.as_::<MemberAccessExprSyntax<'_>>() {
        members += 1;
        expression = *access.base()?;
    }
    let base = expression.as_::<DeclReferenceExprSyntax<'_>>()?;
    (base.base_name().text() == parameter).then_some(members)
}

fn accepts_key_path(closure: ClosureExprSyntax<'_>, restricts: bool) -> bool {
    let Some(parent) = closure.parent() else {
        return false;
    };
    match parent.kind() {
        SyntaxKind::FunctionCallExpr => trailing_call(closure).is_some_and(|call| {
            call.additional_trailing_closures().is_empty()
                && (!restricts || call.arguments().is_empty() && is_standard(call))
        }),
        SyntaxKind::LabeledExpr => {
            let call = parent
                .parent()
                .and_then(Syntax::parent)
                .and_then(|owner| owner.as_::<FunctionCallExprSyntax<'_>>());
            !restricts
                || call.is_none_or(|call| {
                    call.arguments().len() == 1
                        && call.trailing_closure().is_none()
                        && is_standard(call)
                })
        }
        SyntaxKind::MacroExpansionExpr | SyntaxKind::MultipleTrailingClosureElement => false,
        _ => !closure
            .previous_sibling()
            .and_then(|sibling| sibling.as_::<BinaryOperatorExprSyntax<'_>>())
            .is_some_and(|operator| operator.operator().text() == "??"),
    }
}

fn trailing_call(closure: ClosureExprSyntax<'_>) -> Option<FunctionCallExprSyntax<'_>> {
    closure
        .parent()?
        .as_::<FunctionCallExprSyntax<'_>>()
        .filter(|call| call.trailing_closure() == Some(closure))
}

fn name(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    called_member(call).or_else(|| called_function(call))
}

fn is_standard(call: FunctionCallExprSyntax<'_>) -> bool {
    name(call).is_some_and(|name| {
        matches!(
            name.text(),
            "allSatisfy"
                | "compactMap"
                | "contains"
                | "drop"
                | "filter"
                | "first"
                | "flatMap"
                | "map"
                | "partition"
                | "prefix"
        )
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_what_only_types_could_rewrite_safely() {
        for source in [
            "let f = { (s: String) in s.count }",
            "let sink: (S) -> Void = { $0.n }",
            "a.map { $0.hello }",
            "a.first { $0.b }",
        ] {
            assert_eq!(fixed("prefer_key_path", source), source);
        }
    }
}
