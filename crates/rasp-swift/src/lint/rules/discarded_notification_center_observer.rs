use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclSyntax, CodeBlockItemListSyntax, FunctionCallExprSyntax, FunctionDeclSyntax,
    Keyword, MemberAccessExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("discarded_notification_center_observer", check).opt_in();

const REASON: &str = "When registering for a notification using a block, the opaque observer that is returned should be stored so it can be removed later";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if adds_observer(call) && !is_assigned(*call) && !is_passed_on(*call) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn adds_observer(call: FunctionCallExprSyntax<'_>) -> bool {
    let is_named = call
        .called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()
        .is_some_and(|access| {
            access.base().is_some() && access.decl_name().base_name().text() == "addObserver"
        });
    is_named
        && call
            .arguments()
            .iter()
            .map(|argument| argument.label().map_or("", |label| label.text()))
            .take(3)
            .eq(["forName", "object", "queue"])
}

fn is_assigned(call: Syntax<'_>) -> bool {
    call.previous_token()
        .filter(|token| token.text() == "=")
        .and_then(|equal| equal.previous_token())
        .is_some_and(|target| target.text() != "_")
}

fn is_passed_on(call: Syntax<'_>) -> bool {
    let Some(parent) = call.parent() else {
        return false;
    };
    match parent.kind() {
        SyntaxKind::ArrayElement | SyntaxKind::LabeledExpr => true,
        SyntaxKind::ReturnStmt => is_returned(parent),
        SyntaxKind::CodeBlockItem => is_implicitly_returned(parent),
        _ => false,
    }
}

fn is_returned(statement: Syntax<'_>) -> bool {
    statement
        .ancestors()
        .find_map(|ancestor| match ancestor.kind() {
            SyntaxKind::ClosureExpr => Some(true),
            SyntaxKind::DeinitializerDecl | SyntaxKind::InitializerDecl => Some(false),
            SyntaxKind::FunctionDecl => ancestor
                .as_()
                .map(|function: FunctionDeclSyntax<'_>| !is_discardable(function)),
            SyntaxKind::AccessorDecl => Some(is_getter(ancestor)),
            SyntaxKind::AccessorBlock => Some(true),
            _ => None,
        })
        .unwrap_or(false)
}

fn is_implicitly_returned(statement: Syntax<'_>) -> bool {
    let list = statement
        .parent()
        .and_then(|list| list.as_::<CodeBlockItemListSyntax<'_>>())
        .filter(|list| list.len() == 1);
    let Some(scope) = list.and_then(|list| list.parent()) else {
        return false;
    };
    match scope.kind() {
        SyntaxKind::AccessorBlock | SyntaxKind::ClosureExpr => true,
        SyntaxKind::CodeBlock => scope.parent().is_some_and(|owner| {
            is_getter(owner)
                || owner
                    .as_::<FunctionDeclSyntax<'_>>()
                    .is_some_and(|function| {
                        function.signature().return_clause().is_some() && !is_discardable(function)
                    })
        }),
        _ => false,
    }
}

fn is_getter(node: Syntax<'_>) -> bool {
    node.as_::<AccessorDeclSyntax<'_>>()
        .is_some_and(|accessor| accessor.accessor_specifier().is_keyword(Keyword::Get))
}

fn is_discardable(function: FunctionDeclSyntax<'_>) -> bool {
    has_attribute(function.attributes(), "discardableResult")
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn accepts_a_kept_token() {
        assert_marked(
            "discarded_notification_center_observer",
            "",
            "let token = nc.addObserver(forName: a, object: nil, queue: nil) { }\n↓nc.addObserver(forName: a, object: nil, queue: nil) { }",
        );
    }
}
