use super::Rule;
use crate::lint::effects::{function_type, is_untyped_closure_or_nil};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclSyntax, ClosureExprSyntax, DoStmtSyntax, ExprSyntax, ForStmtSyntax,
    FunctionCallExprSyntax, FunctionDeclSyntax, FunctionTypeSyntax, InitializerDeclSyntax,
    MultipleTrailingClosureElementSyntax, PatternBindingSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxVisitor, ThrowsClauseSyntax, TryExprSyntax, VariableDeclSyntax,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("unneeded_throws_rethrows", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut finder = Finder {
        scopes: vec![Scope::default()],
        found: Vec::new(),
    };
    walk(&mut finder, *file.root);
    for unneeded in finder.found {
        let start = unneeded.clause.start_position();
        let subject = unneeded.subject;
        report.at(
            start,
            format!("Superfluous 'throws'; {subject} does not throw any error"),
        );
        if unneeded.is_removable {
            remove(file, unneeded.clause, report);
        }
    }
}

fn remove(file: &File<'_>, clause: ThrowsClauseSyntax<'_>, report: &mut Report<'_, '_>) {
    let start = clause.start_position();
    let end = clause.end_position_before_trailing_trivia();
    let before = &file.source[clause.position().saturating_sub(1)..start];
    let blank = before
        .chars()
        .next_back()
        .filter(|last| last.is_whitespace())
        .map_or(0, char::len_utf8);
    let previous = clause
        .previous_token()
        .map_or(start, |token| token.end_position_before_trailing_trivia());
    if file.comments_between(previous, end).is_empty() {
        report.edit(start, start - blank..end, "");
    } else if file.comments_between(start, end).is_empty() {
        let following = &file.source[end..];
        let blanks = following.len() - following.trim_start_matches([' ', '\t']).len();
        report.edit(start, start..end + blanks, "");
    }
}

#[derive(Clone, Copy)]
struct Clause<'a> {
    clause: ThrowsClauseSyntax<'a>,
    subject: &'static str,
    is_removable: bool,
}

#[derive(Default)]
struct Scope<'a> {
    clause: Option<Clause<'a>>,
    throws: bool,
}

struct Finder<'a> {
    scopes: Vec<Scope<'a>>,
    found: Vec<Clause<'a>>,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if node.kind() == SyntaxKind::ProtocolDecl {
            return VisitorContinueKind::SkipChildren;
        }
        if opens_scope(node) {
            self.scopes.push(Scope {
                clause: checked_clause(node),
                throws: false,
            });
        } else if throws(node)
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.throws = true;
        } else {
            self.found.extend(clause_without_body(node));
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if node.kind() != SyntaxKind::ProtocolDecl
            && opens_scope(node)
            && let Some(scope) = self.scopes.pop()
            && !scope.throws
        {
            self.found.extend(scope.clause);
        }
    }
}

fn opens_scope(node: Syntax<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match node.kind() {
        SyntaxKind::CodeBlock => match parent.kind() {
            SyntaxKind::FunctionDecl | SyntaxKind::InitializerDecl | SyntaxKind::AccessorDecl => {
                true
            }
            SyntaxKind::DoStmt => parent.as_::<DoStmtSyntax<'_>>().is_some_and(catches_all),
            _ => false,
        },
        SyntaxKind::ClosureExpr => {
            is_trailing_closure(node, parent) || clause_of_closure(node).is_some()
        }
        SyntaxKind::InitializerClause => typed_constant(parent).is_some(),
        _ => false,
    }
}

fn is_trailing_closure(closure: Syntax<'_>, parent: Syntax<'_>) -> bool {
    parent.is::<MultipleTrailingClosureElementSyntax<'_>>()
        || parent
            .as_::<FunctionCallExprSyntax<'_>>()
            .and_then(FunctionCallExprSyntax::trailing_closure)
            .is_some_and(|trailing| *trailing == closure)
}

fn catches_all(statement: DoStmtSyntax<'_>) -> bool {
    statement
        .catch_clauses()
        .iter()
        .any(|clause| clause.catch_items().is_empty())
}

fn throws(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::ThrowStmt => true,
        SyntaxKind::TryExpr => node
            .as_::<TryExprSyntax<'_>>()
            .is_some_and(|attempt| attempt.question_or_exclamation_mark().is_none()),
        SyntaxKind::DoStmt => node
            .as_::<DoStmtSyntax<'_>>()
            .is_some_and(|statement| !catches_all(statement)),
        SyntaxKind::ForStmt => node
            .as_::<ForStmtSyntax<'_>>()
            .is_some_and(|iteration| iteration.try_keyword().is_some()),
        _ => false,
    }
}

fn checked_clause(scope: Syntax<'_>) -> Option<Clause<'_>> {
    match scope.kind() {
        SyntaxKind::ClosureExpr => clause_of_closure(scope),
        SyntaxKind::InitializerClause => clause_of_constant(scope.parent()?),
        _ => clause_of_declaration(scope.parent()?),
    }
}

fn clause_without_body(declaration: Syntax<'_>) -> Option<Clause<'_>> {
    let has_body = match declaration.kind() {
        SyntaxKind::FunctionDecl => declaration
            .as_::<FunctionDeclSyntax<'_>>()?
            .body()
            .is_some(),
        SyntaxKind::InitializerDecl => declaration
            .as_::<InitializerDeclSyntax<'_>>()?
            .body()
            .is_some(),
        SyntaxKind::AccessorDecl => declaration
            .as_::<AccessorDeclSyntax<'_>>()?
            .body()
            .is_some(),
        _ => true,
    };
    if has_body {
        return None;
    }
    Some(Clause {
        is_removable: false,
        ..clause_of_declaration(declaration)?
    })
}

fn clause_of_declaration(declaration: Syntax<'_>) -> Option<Clause<'_>> {
    let (clause, subject) = if let Some(function) = declaration.as_::<FunctionDeclSyntax<'_>>() {
        let effects = function.signature().effect_specifiers()?;
        (effects.throws_clause()?, "body of this function")
    } else if let Some(initializer) = declaration.as_::<InitializerDeclSyntax<'_>>() {
        let effects = initializer.signature().effect_specifiers()?;
        (effects.throws_clause()?, "initializer")
    } else {
        let accessor = declaration.as_::<AccessorDeclSyntax<'_>>()?;
        let effects = accessor.effect_specifiers()?;
        (effects.throws_clause()?, "accessor")
    };
    Some(Clause {
        clause,
        subject,
        is_removable: true,
    })
}

fn clause_of_closure(closure: Syntax<'_>) -> Option<Clause<'_>> {
    let signature = closure.as_::<ClosureExprSyntax<'_>>()?.signature()?;
    Some(Clause {
        clause: signature.effect_specifiers()?.throws_clause()?,
        subject: "body of this closure",
        is_removable: true,
    })
}

fn clause_of_constant(binding: Syntax<'_>) -> Option<Clause<'_>> {
    let type_ = typed_constant(binding)?;
    let value = binding
        .as_::<PatternBindingSyntax<'_>>()?
        .initializer()?
        .value();
    if is_reference_or_call(value) {
        return None;
    }
    Some(Clause {
        clause: type_.effect_specifiers()?.throws_clause()?,
        subject: "closure type",
        is_removable: is_untyped_closure_or_nil(value),
    })
}

fn is_reference_or_call(value: ExprSyntax<'_>) -> bool {
    matches!(
        value.kind(),
        SyntaxKind::DeclReferenceExpr | SyntaxKind::MemberAccessExpr | SyntaxKind::FunctionCallExpr
    )
}

fn typed_constant(binding: Syntax<'_>) -> Option<FunctionTypeSyntax<'_>> {
    let binding = binding.as_::<PatternBindingSyntax<'_>>()?;
    let variable = binding
        .ancestors()
        .nth(1)?
        .as_::<VariableDeclSyntax<'_>>()?;
    if variable.binding_specifier().text() != "let" {
        return None;
    }
    function_type(binding.type_annotation()?.type_(), true)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn expects_that_a_block_may_throw() {
        assert_marked(
            "unneeded_throws_rethrows",
            "",
            "func f() throws { do { a() } }\nfunc f() ↓throws { do { a() } catch { } }",
        );
    }

    #[test]
    fn keeps_keywords_apart() {
        assert_eq!(
            fixed("unneeded_throws_rethrows", "func f()throws{ }"),
            "func f(){ }"
        );
    }
}
