use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, IdentifierPatternSyntax, IfExprSyntax, OptionalBindingConditionSyntax,
    Syntax, SyntaxKind, TokenKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("self_binding", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let expected = options.string("bind_identifier").unwrap_or("self");
    for binding in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        let Some(pattern) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>() else {
            continue;
        };
        let name = pattern.identifier();
        let binds_self = match binding.initializer() {
            Some(initializer) => initializer
                .value()
                .as_::<DeclReferenceExprSyntax<'_>>()
                .is_some_and(|value| value.base_name().text() == "self"),
            None => name.text() == "self",
        };
        if !binds_self || name.text() == expected {
            continue;
        }
        let start = name.start_position();
        report.at(
            start,
            format!("`self` should always be re-bound to `{expected}`"),
        );
        let end = name.end_position_before_trailing_trivia();
        if name.text().trim_matches('`') != expected && is_used_after(*binding, name.text()) {
            continue;
        }
        let shorthand = if binding.initializer().is_none() {
            " = self"
        } else {
            ""
        };
        report.edit(start, start..end, format!("{expected}{shorthand}"));
    }
}

fn is_used_after(binding: Syntax<'_>, name: &str) -> bool {
    let end = scope_end(binding);
    std::iter::successors(binding.next_token(), |token| token.next_token())
        .take_while(|token| token.position() < end)
        .any(|token| {
            matches!(token.text(), "self" | "`self`") || token.text() == name && !is_member(token)
        })
}

fn scope_end(binding: Syntax<'_>) -> usize {
    let scope = binding
        .ancestors()
        .find_map(|ancestor| match ancestor.kind() {
            SyntaxKind::IfExpr => ancestor.child(IfExprSyntax::BODY),
            SyntaxKind::CodeBlockItemList | SyntaxKind::WhileStmt => Some(ancestor),
            _ => None,
        });
    scope.map_or(usize::MAX, Syntax::end_position)
}

fn is_member(token: TokenSyntax<'_>) -> bool {
    token
        .previous_token()
        .is_some_and(|previous| previous.token_kind() == TokenKind::Period)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn renames_only_an_unused_name() {
        assert_eq!(
            fixed("self_binding", "if let this = self { a() }"),
            "if let self = self { a() }"
        );
        assert_eq!(
            fixed("self_binding", "if let this = self { this.a() }"),
            "if let this = self { this.a() }"
        );
    }
}
