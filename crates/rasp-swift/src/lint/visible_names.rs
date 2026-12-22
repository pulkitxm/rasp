use rustc_hash::FxHashMap;

use crate::syntax::{
    AccessorBlockSyntax, CatchClauseSyntax, ClosureExprSyntax, ClosureParameterClauseSyntax,
    ClosureShorthandParameterListSyntax, CodeBlockItemListSyntax, ConditionElementListSyntax,
    ExprSyntax, ExpressionPatternSyntax, ForStmtSyntax, FunctionCallExprSyntax, FunctionDeclSyntax,
    FunctionParameterClauseSyntax, GuardStmtSyntax, IdentifierPatternSyntax, IfExprSyntax,
    InitializerDeclSyntax, OptionalBindingConditionSyntax, PatternExprSyntax, PatternSyntax,
    SubscriptDeclSyntax, SwitchCaseLabelSyntax, SwitchCaseSyntax, Syntax, SyntaxCollection,
    SyntaxKind, TokenSyntax, TuplePatternSyntax, ValueBindingPatternSyntax, VariableDeclSyntax,
    WhileStmtSyntax,
};

#[derive(Default)]
pub struct Declarations<'a> {
    names: Vec<&'a str>,
    counts: FxHashMap<&'a str, usize>,
    scopes: Vec<usize>,
}

impl<'a> Declarations<'a> {
    pub fn contains(&self, name: &str) -> bool {
        self.counts.get(name).is_some_and(|count| *count > 0)
    }

    pub fn open_scope(&mut self, names: impl IntoIterator<Item = &'a str>) {
        self.scopes.push(self.names.len());
        for name in names {
            self.declare(name);
        }
    }

    pub fn close_scope(&mut self) {
        let start = self.scopes.pop().unwrap_or_default();
        for name in self.names.drain(start..) {
            if let Some(count) = self.counts.get_mut(name) {
                *count -= 1;
            }
        }
    }

    pub fn enter(&mut self, node: Syntax<'a>) {
        if node.is::<CodeBlockItemListSyntax<'_>>() {
            self.open_scope(names_beside(node));
        } else if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>()
            && !is_member(node)
        {
            self.declare(function.name().text());
        }
    }

    pub fn leave(&mut self, node: Syntax<'a>) {
        if node.is::<CodeBlockItemListSyntax<'_>>() {
            self.close_scope();
        } else if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>()
            && !is_member(node)
        {
            for binding in variable.bindings().iter() {
                for name in pattern_names(binding.pattern()) {
                    self.declare(name.text());
                }
            }
        } else if let Some(guard) = node.as_::<GuardStmtSyntax<'_>>() {
            for name in condition_names(guard.conditions()) {
                self.declare(name);
            }
        }
    }

    fn declare(&mut self, name: &'a str) {
        let name = name.trim_matches('`');
        self.names.push(name);
        *self.counts.entry(name).or_default() += 1;
    }
}

pub fn pattern_names(pattern: PatternSyntax<'_>) -> Vec<TokenSyntax<'_>> {
    if let Some(name) = pattern.as_::<IdentifierPatternSyntax<'_>>() {
        return vec![name.identifier()];
    }
    pattern
        .as_::<TuplePatternSyntax<'_>>()
        .into_iter()
        .flat_map(|tuple| tuple.elements().iter())
        .flat_map(|element| pattern_names(element.pattern()))
        .collect()
}

fn is_member(declaration: Syntax<'_>) -> bool {
    declaration
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem)
}

fn names_beside(list: Syntax<'_>) -> Vec<&str> {
    let Some(parent) = list.parent() else {
        return Vec::new();
    };
    if let Some(closure) = parent.as_::<ClosureExprSyntax<'_>>() {
        return closure_names(closure);
    }
    if let Some(case) = parent.as_::<SwitchCaseSyntax<'_>>() {
        return case_names(case);
    }
    let Some(owner) = parent.parent() else {
        return Vec::new();
    };
    if parent.is::<AccessorBlockSyntax<'_>>() {
        return owner
            .as_::<SubscriptDeclSyntax<'_>>()
            .map_or_else(Vec::new, |subscript| {
                parameter_names(subscript.parameter_clause())
            });
    }
    if let Some(function) = owner.as_::<FunctionDeclSyntax<'_>>() {
        return parameter_names(function.signature().parameter_clause());
    }
    if let Some(initializer) = owner.as_::<InitializerDeclSyntax<'_>>() {
        return parameter_names(initializer.signature().parameter_clause());
    }
    if let Some(condition) = owner.as_::<IfExprSyntax<'_>>() {
        if *condition.body() == parent {
            return condition_names(condition.conditions());
        }
    } else if let Some(condition) = owner.as_::<WhileStmtSyntax<'_>>() {
        return condition_names(condition.conditions());
    } else if let Some(iteration) = owner.as_::<ForStmtSyntax<'_>>() {
        let names = pattern_names(iteration.pattern()).into_iter();
        return names.map(TokenSyntax::text).collect();
    } else if let Some(clause) = owner.as_::<CatchClauseSyntax<'_>>() {
        return error_names(clause);
    }
    Vec::new()
}

fn parameter_names(clause: FunctionParameterClauseSyntax<'_>) -> Vec<&str> {
    let parameters = clause.parameters().iter();
    parameters
        .map(|parameter| {
            parameter
                .second_name()
                .unwrap_or(parameter.first_name())
                .text()
        })
        .collect()
}

fn closure_names(closure: ClosureExprSyntax<'_>) -> Vec<&str> {
    let Some(clause) = closure
        .signature()
        .and_then(|signature| signature.parameter_clause())
    else {
        return Vec::new();
    };
    if let Some(parameters) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
        return parameters
            .iter()
            .map(|parameter| parameter.name().text())
            .collect();
    }
    clause
        .as_::<ClosureParameterClauseSyntax<'_>>()
        .into_iter()
        .flat_map(|clause| clause.parameters().iter())
        .map(|parameter| {
            parameter
                .second_name()
                .unwrap_or(parameter.first_name())
                .text()
        })
        .collect()
}

fn condition_names(conditions: ConditionElementListSyntax<'_>) -> Vec<&str> {
    conditions
        .iter()
        .filter_map(|element| {
            element
                .condition()
                .as_::<OptionalBindingConditionSyntax<'_>>()
        })
        .filter_map(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
        .map(|pattern| pattern.identifier().text())
        .collect()
}

fn error_names(clause: CatchClauseSyntax<'_>) -> Vec<&str> {
    if clause.catch_items().is_empty() {
        return vec!["error"];
    }
    clause
        .catch_items()
        .iter()
        .filter_map(|item| item.pattern()?.as_::<ValueBindingPatternSyntax<'_>>())
        .filter_map(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
        .map(|pattern| pattern.identifier().text())
        .collect()
}

fn case_names(case: SwitchCaseSyntax<'_>) -> Vec<&str> {
    case.label()
        .as_::<SwitchCaseLabelSyntax<'_>>()
        .into_iter()
        .flat_map(|label| label.case_items().iter())
        .filter_map(|item| {
            let pattern = item.pattern();
            pattern
                .as_::<ValueBindingPatternSyntax<'_>>()
                .map_or(pattern, |binding| binding.pattern())
                .as_::<ExpressionPatternSyntax<'_>>()?
                .expression()
                .as_::<FunctionCallExprSyntax<'_>>()
        })
        .flat_map(|call| call.arguments().iter())
        .filter_map(|argument| associated_value_name(argument.expression()))
        .collect()
}

fn associated_value_name(value: ExprSyntax<'_>) -> Option<&str> {
    let pattern = value.as_::<PatternExprSyntax<'_>>()?.pattern();
    let name = pattern
        .as_::<ValueBindingPatternSyntax<'_>>()
        .map_or(pattern, |binding| binding.pattern());
    let name = name.as_::<IdentifierPatternSyntax<'_>>()?;
    Some(name.identifier().text())
}
