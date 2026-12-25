use super::Rule;
use crate::lint::declarations::enclosing_type;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, Keyword, MemberAccessExprSyntax,
    Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("prefer_self_type_over_type_of_self", check).opt_in();

const REASON: &str =
    "Prefer `Self` over `type(of: self)` when accessing properties or calling methods";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for access in file.nodes::<MemberAccessExprSyntax<'_>>() {
        let Some(base) = access
            .base()
            .and_then(|base| base.as_::<FunctionCallExprSyntax<'_>>())
            .filter(|call| is_type_of_self(*call))
        else {
            continue;
        };
        let start = base.start_position();
        report.at(start, REASON);
        let end = base.end_position_before_trailing_trivia();
        if base.trailing_closure().is_none()
            && file.comments_between(start, end).is_empty()
            && is_in_declared_type(*access)
        {
            report.edit(start, start..end, "Self");
        }
    }
}

fn is_in_declared_type(node: Syntax<'_>) -> bool {
    enclosing_type(node).is_some_and(|owner| {
        matches!(
            owner.node.kind(),
            SyntaxKind::ActorDecl
                | SyntaxKind::ClassDecl
                | SyntaxKind::EnumDecl
                | SyntaxKind::StructDecl
        )
    })
}

fn is_type_of_self(call: FunctionCallExprSyntax<'_>) -> bool {
    is_type_function(call.called_expression())
        && call.arguments().only().is_some_and(|argument| {
            argument.label().is_some_and(|label| label.text() == "of")
                && argument
                    .expression()
                    .as_::<DeclReferenceExprSyntax<'_>>()
                    .is_some_and(|name| name.base_name().is_keyword(Keyword::SelfKw))
        })
}

fn is_type_function(called: ExprSyntax<'_>) -> bool {
    let name = if let Some(access) = called.as_::<MemberAccessExprSyntax<'_>>() {
        let is_standard = access
            .base()
            .and_then(|base| base.as_::<DeclReferenceExprSyntax<'_>>())
            .is_some_and(|base| base.base_name().text() == "Swift");
        is_standard.then(|| access.decl_name())
    } else {
        called.as_()
    };
    name.is_some_and(|name| name.base_name().text() == "type")
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed(
                "prefer_self_type_over_type_of_self",
                "_ = type(of: self /* why */).a"
            ),
            "_ = type(of: self /* why */).a"
        );
    }

    #[test]
    fn keeps_the_call_outside_the_declaration_of_a_type() {
        let source = "extension P { func f() -> String { type(of: self).id } }";
        assert_eq!(fixed("prefer_self_type_over_type_of_self", source), source);
        assert_eq!(
            fixed(
                "prefer_self_type_over_type_of_self",
                "struct S { func f() { type(of: self).g() } }"
            ),
            "struct S { func f() { Self.g() } }"
        );
    }
}
