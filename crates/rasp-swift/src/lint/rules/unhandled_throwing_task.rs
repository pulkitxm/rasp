use super::Rule;
use crate::lint::calls::called_function;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemListSyntax, DeclReferenceExprSyntax, DoStmtSyntax, FunctionCallExprSyntax,
    FunctionDeclSyntax, GenericSpecializationExprSyntax, IdentifierPatternSyntax,
    MemberAccessExprSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxVisitor, TryExprSyntax,
    ValueBindingPatternSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::error("unhandled_throwing_task", check).opt_in();

const REASON: &str = "Errors thrown inside this task are not handled, which may be unexpected. \
    Handle errors inside the task, or use `try await` to access the Tasks value and handle \
    errors. See this forum thread for more details: \
    https://forums.swift.org/t/task-initializer-with-throwing-closure-swallows-error/56066";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if creates_task(call) && !is_result_used(call) && throws(call) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn creates_task(call: FunctionCallExprSyntax<'_>) -> bool {
    let called = call.called_expression();
    if let Some(specialized) = called.as_::<GenericSpecializationExprSyntax<'_>>() {
        let infers_error = specialized
            .generic_argument_clause()
            .arguments()
            .last()
            .is_some_and(|argument| argument.tokens().map(|token| token.text()).eq(["_"]));
        return infers_error
            && specialized
                .expression()
                .as_::<DeclReferenceExprSyntax<'_>>()
                .is_some_and(|name| name.base_name().text() == "Task");
    }
    called_function(call).is_some_and(|name| name.text() == "Task")
}

fn is_result_used(call: FunctionCallExprSyntax<'_>) -> bool {
    let Some(parent) = call.parent() else {
        return false;
    };
    match parent.kind() {
        SyntaxKind::InitializerClause | SyntaxKind::ReturnStmt => true,
        SyntaxKind::ExprList => call
            .previous_sibling()
            .is_some_and(|before| before.kind() == SyntaxKind::AssignmentExpr),
        SyntaxKind::MemberAccessExpr => {
            parent
                .as_::<MemberAccessExprSyntax<'_>>()
                .is_some_and(|member| {
                    matches!(member.decl_name().base_name().text(), "value" | "result")
                })
        }
        SyntaxKind::CodeBlockItem => is_implicitly_returned(parent),
        _ => false,
    }
}

fn is_implicitly_returned(item: Syntax<'_>) -> bool {
    let mut owners = item.ancestors();
    let is_only = owners
        .next()
        .and_then(Syntax::as_::<CodeBlockItemListSyntax<'_>>)
        .is_some_and(|items| items.len() == 1);
    is_only
        && owners
            .nth(1)
            .and_then(Syntax::as_::<FunctionDeclSyntax<'_>>)
            .is_some_and(|function| function.signature().return_clause().is_some())
}

fn throws(call: FunctionCallExprSyntax<'_>) -> bool {
    let mut finder = Finder { throws: false };
    walk(&mut finder, *call);
    finder.throws
}

struct Finder {
    throws: bool,
}

impl<'a> SyntaxVisitor<'a> for Finder {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        self.throws |= match node.kind() {
            SyntaxKind::ThrowStmt => true,
            SyntaxKind::TryExpr => node
                .as_::<TryExprSyntax<'_>>()
                .is_some_and(|attempt| attempt.question_or_exclamation_mark().is_none()),
            _ => false,
        };
        if self.throws || is_handled(node) {
            VisitorContinueKind::SkipChildren
        } else {
            VisitorContinueKind::VisitChildren
        }
    }
}

fn catches_errors(statement: DoStmtSyntax<'_>) -> bool {
    let Some(last) = statement.catch_clauses().last() else {
        return false;
    };
    last.catch_items()
        .last()
        .and_then(|item| item.pattern()?.as_::<ValueBindingPatternSyntax<'_>>())
        .is_none_or(|binding| binding.pattern().is::<IdentifierPatternSyntax<'_>>())
}

fn is_handled(node: Syntax<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match node.kind() {
        SyntaxKind::CodeBlock => parent.as_::<DoStmtSyntax<'_>>().is_some_and(catches_errors),
        SyntaxKind::ClosureExpr => parent
            .as_::<FunctionCallExprSyntax<'_>>()
            .and_then(called_function)
            .is_some_and(|name| name.text() == "Result"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_a_clause_for_every_error() {
        assert_marked(
            "unhandled_throwing_task",
            "",
            "↓Task { do { try a() } catch let e as E { } }\nTask { do { try a() } catch let e as E { } catch { } }",
        );
    }
}
