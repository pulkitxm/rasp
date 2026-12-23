use crate::lint::scopes::is_local_name_in_type;
use crate::syntax::{
    ArrayElementSyntax, AssignmentExprSyntax, ClosureExprSyntax, CodeBlockItemListSyntax,
    DeclReferenceExprSyntax, DictionaryElementSyntax, ExprSyntax, FunctionCallExprSyntax,
    FunctionDeclSyntax, IdentifierPatternSyntax, InfixOperatorExprSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, PatternBindingSyntax, ReturnStmtSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxVisitor, TernaryExprSyntax, TokenSyntax, TupleExprSyntax, TuplePatternSyntax,
    VariableDeclSyntax, VisitorContinueKind, walk,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escape {
    Certain,
    Possible,
    Impossible,
}

pub fn escape_of(name: &str, is_autoclosure: bool, body: Syntax<'_>) -> Escape {
    let mut finder = Finder {
        is_autoclosure,
        names: vec![name.trim_matches('`')],
        functions: Vec::new(),
        escape: Escape::Impossible,
    };
    walk(&mut finder, body);
    finder.escape
}

struct Finder<'a> {
    is_autoclosure: bool,
    names: Vec<&'a str>,
    functions: Vec<&'a str>,
    escape: Escape,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if self.is_certain_escape(node) {
            self.escape = Escape::Certain;
        }
        if self.escape == Escape::Certain {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(assignment) = node.as_::<InfixOperatorExprSyntax<'_>>() {
            self.follow_assignment(assignment);
        } else if let Some(reference) = node.as_::<DeclReferenceExprSyntax<'_>>() {
            self.check_use(reference);
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            for binding in variable.bindings().iter() {
                self.follow_binding(binding);
            }
        } else if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>()
            && self.is_used_in(node)
        {
            self.functions.push(plain(function.name()));
        }
    }
}

impl<'a> Finder<'a> {
    fn is_certain_escape(&self, node: Syntax<'a>) -> bool {
        if let Some(statements) = node.as_::<CodeBlockItemListSyntax<'_>>() {
            let only = statements.only().and_then(|item| item.item().as_());
            return only.is_some_and(|value| self.hands_out(value));
        }
        if let Some(statement) = node.as_::<ReturnStmtSyntax<'_>>() {
            return statement
                .expression()
                .is_some_and(|value| self.hands_out(value));
        }
        if let Some(call) = node.as_::<FunctionCallExprSyntax<'_>>() {
            return call.arguments().iter().any(|argument| {
                let value = argument.expression();
                self.hands_out(value) || self.is_autoclosure && self.is_plain_call(value)
            });
        }
        if let Some(element) = node.as_::<ArrayElementSyntax<'_>>() {
            return self.names_it(element.expression());
        }
        if let Some(element) = node.as_::<DictionaryElementSyntax<'_>>() {
            return self.names_it(element.key()) || self.names_it(element.value());
        }
        if let Some(assignment) = node.as_::<InfixOperatorExprSyntax<'_>>() {
            return is_assignment(assignment)
                && self.hands_out(assignment.right_operand())
                && assignment.left_operand().kind() != SyntaxKind::DiscardAssignmentExpr
                && assigned_local(assignment.left_operand()).is_none();
        }
        node.as_::<ClosureExprSyntax<'_>>()
            .is_some_and(|closure| self.is_used_in(*closure))
    }

    fn names_it(&self, value: ExprSyntax<'a>) -> bool {
        value
            .as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|name| self.names.contains(&plain(name.base_name())))
    }

    fn is_plain_call(&self, value: ExprSyntax<'a>) -> bool {
        value
            .as_::<FunctionCallExprSyntax<'_>>()
            .is_some_and(|call| {
                call.arguments().is_empty() && self.names_it(call.called_expression())
            })
    }

    fn hands_out(&self, value: ExprSyntax<'a>) -> bool {
        if let Some(tuple) = value.as_::<TupleExprSyntax<'_>>() {
            return tuple
                .elements()
                .iter()
                .any(|element| self.hands_out(element.expression()));
        }
        if let Some(choice) = value.as_::<TernaryExprSyntax<'_>>() {
            return self.hands_out(choice.then_expression())
                || self.hands_out(choice.else_expression());
        }
        if let Some(chain) = value.as_::<OptionalChainingExprSyntax<'_>>() {
            return self.hands_out(chain.expression());
        }
        self.names_it(value)
    }

    fn is_used_in(&self, node: Syntax<'a>) -> bool {
        node.tokens().any(|token| {
            self.names.contains(&plain(token))
                && token
                    .parent()
                    .is_some_and(|parent| parent.is::<DeclReferenceExprSyntax<'_>>())
        })
    }

    fn follow_assignment(&mut self, assignment: InfixOperatorExprSyntax<'a>) {
        if is_assignment(assignment)
            && self.hands_out(assignment.right_operand())
            && let Some(local) = assigned_local(assignment.left_operand())
        {
            self.names.push(local);
            self.escape = Escape::Possible;
        }
    }

    fn follow_binding(&mut self, binding: PatternBindingSyntax<'a>) {
        let Some(initializer) = binding.initializer() else {
            return;
        };
        let value = initializer.value();
        let Some(pattern) = binding.pattern().as_::<TuplePatternSyntax<'_>>() else {
            if let Some(name) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>()
                && self.hands_out(value)
            {
                self.names.push(plain(name.identifier()));
                if binding.type_annotation().is_some() {
                    self.escape = Escape::Possible;
                }
            }
            return;
        };
        let values: Vec<_> = value
            .as_::<TupleExprSyntax<'_>>()
            .into_iter()
            .flat_map(|tuple| tuple.elements().iter())
            .collect();
        for (index, element) in pattern.elements().iter().enumerate() {
            let value = if values.is_empty() {
                Some(value)
            } else {
                values.get(index).map(|element| element.expression())
            };
            if let Some(name) = element.pattern().as_::<IdentifierPatternSyntax<'_>>()
                && value.is_some_and(|value| self.hands_out(value))
            {
                self.names.push(plain(name.identifier()));
            }
        }
    }

    fn check_use(&mut self, reference: DeclReferenceExprSyntax<'a>) {
        let name = plain(reference.base_name());
        let is_member = reference
            .parent()
            .and_then(Syntax::as_::<MemberAccessExprSyntax<'_>>)
            .is_some_and(|member| member.decl_name() == reference);
        let may_escape = !is_member
            && (self.names.contains(&name) && !is_kept_inside(*reference)
                || self.functions.contains(&name) && !is_called(*reference));
        if may_escape {
            self.escape = Escape::Possible;
        }
    }
}

fn plain<'a>(name: TokenSyntax<'a>) -> &'a str {
    name.text().trim_matches('`')
}

fn is_assignment(operation: InfixOperatorExprSyntax<'_>) -> bool {
    operation.operator().is::<AssignmentExprSyntax<'_>>()
}

fn assigned_local(target: ExprSyntax<'_>) -> Option<&str> {
    let mut base = target;
    while let Some(member) = base.as_::<MemberAccessExprSyntax<'_>>() {
        base = member.base()?;
    }
    let name = plain(base.as_::<DeclReferenceExprSyntax<'_>>()?.base_name());
    let is_in_type = target
        .ancestors()
        .any(|node| node.kind() == SyntaxKind::MemberBlock);
    (!is_in_type && is_local_name_in_type(*target, name)).then_some(name)
}

fn is_called(reference: Syntax<'_>) -> bool {
    let callee = unwrapped(reference);
    let is_callee = callee
        .parent()
        .and_then(Syntax::as_::<FunctionCallExprSyntax<'_>>)
        .is_some_and(|call| *call.called_expression() == callee);
    is_callee && !is_in_async_binding(callee)
}

fn is_kept_inside(reference: Syntax<'_>) -> bool {
    if is_called(reference) {
        return true;
    }
    let value = unwrapped(reference);
    let Some(parent) = value.parent() else {
        return false;
    };
    if let Some(operation) = parent.as_::<InfixOperatorExprSyntax<'_>>() {
        return is_assignment(operation)
            || [operation.left_operand(), operation.right_operand()]
                .iter()
                .any(|operand| operand.kind() == SyntaxKind::NilLiteralExpr);
    }
    parent.kind() == SyntaxKind::InitializerClause && !is_in_async_binding(value)
}

fn unwrapped(reference: Syntax<'_>) -> Syntax<'_> {
    reference
        .ancestors_or_self()
        .take_while(|node| {
            matches!(
                node.kind(),
                SyntaxKind::DeclReferenceExpr
                    | SyntaxKind::TupleExpr
                    | SyntaxKind::LabeledExprList
                    | SyntaxKind::LabeledExpr
                    | SyntaxKind::OptionalChainingExpr
                    | SyntaxKind::ForceUnwrapExpr
            )
        })
        .filter(|node| {
            !matches!(
                node.kind(),
                SyntaxKind::LabeledExprList | SyntaxKind::LabeledExpr
            )
        })
        .last()
        .unwrap_or(reference)
}

fn is_in_async_binding(node: Syntax<'_>) -> bool {
    node.ancestors()
        .find_map(Syntax::as_::<VariableDeclSyntax<'_>>)
        .is_some_and(|variable| {
            variable
                .modifiers()
                .iter()
                .any(|modifier| modifier.name().text() == "async")
        })
}
