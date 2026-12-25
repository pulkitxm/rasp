use super::Rule;
use crate::lint::calls::called_member;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, FunctionCallExprSyntax, IdentifierTypeSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, OptionalTypeSyntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("discouraged_optional_boolean", check).opt_in();

const REASON: &str = "Prefer non-optional booleans over optional booleans";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for optional in file.nodes::<OptionalTypeSyntax<'_>>() {
        if optional
            .wrapped_type()
            .as_::<IdentifierTypeSyntax<'_>>()
            .is_some_and(|name| name.name().text() == "Bool")
        {
            report.at(optional.start_position(), REASON);
        }
    }
    for chain in file.nodes::<OptionalChainingExprSyntax<'_>>() {
        if chain
            .expression()
            .as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|name| name.base_name().text() == "Bool")
        {
            report.at(chain.start_position(), REASON);
        }
    }
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if wraps_a_boolean(call) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn wraps_a_boolean(call: FunctionCallExprSyntax<'_>) -> bool {
    called_member(call).is_some_and(|name| name.text() == "some")
        && call
            .called_expression()
            .as_::<MemberAccessExprSyntax<'_>>()
            .and_then(|access| access.base()?.as_::<DeclReferenceExprSyntax<'_>>())
            .is_some_and(|base| base.base_name().text() == "Optional")
        && call
            .arguments()
            .only()
            .is_some_and(|argument| argument.expression().kind() == SyntaxKind::BooleanLiteralExpr)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn reports_nested_types() {
        assert_marked(
            "discouraged_optional_boolean",
            "",
            "let a: [↓Bool?]\nlet b: ↓Bool? = nil\nlet c: Bool",
        );
    }
}
