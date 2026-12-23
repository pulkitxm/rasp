use crate::lint::scopes::is_local_name_in_type;
use crate::syntax::{
    ArrayElementSyntax, AssignmentExprSyntax, ClosureExprSyntax, CodeBlockItemListSyntax,
    DeclReferenceExprSyntax, DictionaryElementSyntax, ExprSyntax, FunctionCallExprSyntax,
    IdentifierPatternSyntax, InfixOperatorExprSyntax, MemberAccessExprSyntax,
    OptionalChainingExprSyntax, PatternBindingSyntax, ReturnStmtSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxVisitor, TernaryExprSyntax, TokenSyntax, TupleExprSyntax, TuplePatternSyntax,
    VariableDeclSyntax, VisitorContinueKind, walk,
};

pub fn escapes(name: &str, is_autoclosure: bool, body: Syntax<'_>) -> bool {
    let mut finder = Finder {
        is_autoclosure,
        names: vec![name.trim_matches('`')],
        escapes: false,
    };
    walk(&mut finder, body);
    finder.escapes
}

struct Finder<'a> {
    is_autoclosure: bool,
    names: Vec<&'a str>,
    escapes: bool,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if self.is_certain_escape(node) {
            self.escapes = true;
        }
        if self.escapes {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(assignment) = node.as_::<InfixOperatorExprSyntax<'_>>() {
            self.follow_assignment(assignment);
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            for binding in variable.bindings().iter() {
                self.follow_binding(binding);
            }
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
