use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::operators::infix_precedence_group;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclSyntax, AssignmentExprSyntax, BinaryOperatorExprSyntax,
    ClosureExprSyntax, CodeBlockItemListSyntax, CodeBlockItemSyntax, ExprListSyntax, ExprSyntax,
    FunctionCallExprSyntax, FunctionDeclSyntax, IdentifierTypeSyntax, ReturnClauseSyntax,
    SequenceExprSyntax, SubscriptDeclSyntax, SyntaxCollection, TupleTypeSyntax,
    UnresolvedTernaryExprSyntax,
};

pub const RULE: Rule = Rule::warning("void_function_in_ternary", check);

const REASON: &str = "Using ternary to call Void functions should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for ternary in file.nodes::<UnresolvedTernaryExprSyntax<'_>>() {
        if ternary.then_expression().is::<FunctionCallExprSyntax<'_>>()
            && is_unused_statement(ternary)
        {
            report.at(ternary.question_mark().start_position(), REASON);
        }
    }
}

fn is_unused_statement(ternary: UnresolvedTernaryExprSyntax<'_>) -> bool {
    let Some(elements) = ternary
        .parent()
        .and_then(|parent| parent.as_::<ExprListSyntax<'_>>())
    else {
        return false;
    };
    elements
        .last()
        .is_some_and(|last| last.is::<FunctionCallExprSyntax<'_>>())
        && elements
            .parent()
            .filter(|parent| parent.is::<SequenceExprSyntax<'_>>())
            .and_then(|sequence| sequence.parent()?.as_::<CodeBlockItemSyntax<'_>>())
            .is_some_and(|item| !is_implicit_return(item))
        && !elements.iter().any(is_assignment)
}

fn is_assignment(element: ExprSyntax<'_>) -> bool {
    element.is::<AssignmentExprSyntax<'_>>()
        || element
            .as_::<BinaryOperatorExprSyntax<'_>>()
            .is_some_and(|operator| is_assignment_operator(operator.operator().text()))
}

fn is_assignment_operator(name: &str) -> bool {
    matches!(name, ".&=" | ".|=" | ".^=")
        || infix_precedence_group(name).is_some_and(|group| group.is_assignment())
}

fn is_implicit_return(item: CodeBlockItemSyntax<'_>) -> bool {
    let Some(items) = item
        .parent()
        .and_then(|parent| parent.as_::<CodeBlockItemListSyntax<'_>>())
        .filter(|items| items.len() == 1)
    else {
        return false;
    };
    let Some(block) = items.parent() else {
        return false;
    };
    if block.is::<ClosureExprSyntax<'_>>() {
        return true;
    }
    let Some(owner) = block.parent() else {
        return false;
    };
    if let Some(function) = owner.as_::<FunctionDeclSyntax<'_>>() {
        return function
            .signature()
            .return_clause()
            .is_some_and(returns_value);
    }
    if let Some(subscript) = owner.as_::<SubscriptDeclSyntax<'_>>() {
        return returns_value(subscript.return_clause());
    }
    block.is::<AccessorBlockSyntax<'_>>() || owner.is::<AccessorDeclSyntax<'_>>()
}

fn returns_value(clause: ReturnClauseSyntax<'_>) -> bool {
    let type_ = clause.type_();
    if let Some(tuple) = type_.as_::<TupleTypeSyntax<'_>>() {
        return !tuple.elements().is_empty();
    }
    !type_
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|type_| matches!(type_.name().text(), "Void" | "Never"))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "void_function_in_ternary";

    #[test]
    fn finds_nested_ternaries() {
        assert_eq!(
            positions(RULE, "a ? b() : c() ? d() : e()"),
            [(1, 3), (1, 15)]
        );
        assert!(positions(RULE, "a ? b() : c() + 1").is_empty());
    }

    #[test]
    fn allows_values_that_are_used() {
        for source in [
            "a &+= b ? c() : d()",
            "return a ? b() : c()",
            "f(a ? b() : c())",
            "f { a ? b() : c() }",
            "func f() -> Int { a ? b() : c() }",
            "var x: Int { get { a ? b() : c() } }",
        ] {
            assert!(positions(RULE, source).is_empty(), "{source}");
        }
    }

    #[test]
    fn finds_statements_without_a_value() {
        assert_eq!(
            positions(RULE, "func f() -> () { a ? b() : c() }"),
            [(1, 20)]
        );
        assert_eq!(positions(RULE, "f { a ? b() : c(); d() }"), [(1, 7)]);
        assert_eq!(positions(RULE, "init() { a ? b() : c() }"), [(1, 12)]);
    }
}
