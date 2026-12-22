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
        if ignores_identity && members.is_empty() || !accepts_key_path(closure, restricts) {
            continue;
        }
        let position = closure.start_position();
        report.at(position, REASON);
        if members.iter().any(|member| !is_plain(*member)) || is_base(*closure) {
            continue;
        }
        let key_path = key_path(&members);
        let end = closure.end_position_before_trailing_trivia();
        match trailing_call(closure) {
            Some(call) => {
                let start = call
                    .called_expression()
                    .end_position_before_trailing_trivia();
                let label = name(call).and_then(|name| argument_label(name.text()));
                if call.arguments().is_empty() && file.comments_between(start, end).is_empty() {
                    let label = label.map_or(String::new(), |label| format!("{label}: "));
                    report.edit(position, start..end, format!("({label}{key_path})"));
                }
            }
            None if file.comments_between(position, end).is_empty() => {
                report.edit(position, position..end, key_path);
            }
            None => {}
        }
    }
}

fn accessed_members(closure: ClosureExprSyntax<'_>) -> Option<Vec<DeclReferenceExprSyntax<'_>>> {
    let parameter = closure_parameter(closure)?;
    let mut expression = closure.statements().only()?.item();
    let mut members = Vec::new();
    while let Some(access) = expression.as_::<MemberAccessExprSyntax<'_>>() {
        members.push(access.decl_name());
        expression = *access.base()?;
    }
    members.reverse();
    let base = expression.as_::<DeclReferenceExprSyntax<'_>>()?;
    (base.base_name().text() == parameter).then_some(members)
}

fn is_plain(member: DeclReferenceExprSyntax<'_>) -> bool {
    member.argument_names().is_none()
        && member.module_selector().is_none()
        && !matches!(member.base_name().text(), "init" | "Type")
}

fn key_path(members: &[DeclReferenceExprSyntax<'_>]) -> String {
    if members.is_empty() {
        return r"\.self".to_owned();
    }
    let names = members
        .iter()
        .map(|member| format!(".{}", member.base_name().text()));
    std::iter::once(r"\".to_owned()).chain(names).collect()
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
        argument_label(name.text()).is_some()
            || matches!(
                name.text(),
                "allSatisfy" | "compactMap" | "filter" | "flatMap" | "map"
            )
    })
}

fn argument_label(function: &str) -> Option<&'static str> {
    match function {
        "contains" | "first" => Some("where"),
        "drop" | "prefix" => Some("while"),
        "partition" => Some("by"),
        _ => None,
    }
}

fn is_base(closure: Syntax<'_>) -> bool {
    closure.parent().is_some_and(|parent| {
        matches!(
            parent.kind(),
            SyntaxKind::ForceUnwrapExpr
                | SyntaxKind::MacroExpansionDecl
                | SyntaxKind::MemberAccessExpr
                | SyntaxKind::OptionalChainingExpr
                | SyntaxKind::PostfixOperatorExpr
                | SyntaxKind::SubscriptCallExpr
        )
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_code_that_a_key_path_cannot_replace() {
        assert_eq!(
            fixed("prefer_key_path", "a.map { $0.b(c:) }"),
            "a.map { $0.b(c:) }"
        );
        assert_eq!(
            fixed("prefer_key_path", "a.map { /* why */ $0.b }"),
            "a.map { /* why */ $0.b }"
        );
    }

    #[test]
    fn adds_the_label_of_a_trailing_closure() {
        assert_eq!(
            fixed("prefer_key_path", "a.first { $0.b }"),
            r#"a.first(where: \.b)"#
        );
    }
}
