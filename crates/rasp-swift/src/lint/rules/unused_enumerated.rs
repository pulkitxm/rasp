use super::Rule;
use crate::lint::calls::as_call;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, ClosureShorthandParameterListSyntax, DeclReferenceExprSyntax, ForStmtSyntax,
    ForceUnwrapExprSyntax, FunctionCallExprSyntax, InitializerClauseSyntax, LabeledExprListSyntax,
    LabeledExprSyntax, MemberAccessExprSyntax, OptionalChainingExprSyntax, PatternBindingSyntax,
    Syntax, SyntaxCollection, SyntaxVisitor, TokenKind, TokenSyntax, TupleExprSyntax,
    TuplePatternSyntax, VisitorContinueKind, WildcardPatternSyntax, walk,
};

pub const RULE: Rule = Rule::warning("unused_enumerated", check);

const UNUSED_ITEM: &str =
    "When the item is not used, `.indices` should be used instead of `.enumerated()`";
const UNUSED_INDEX: &str = "When the index is not used, `.enumerated()` can be removed";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<ForStmtSyntax<'_>>() {
        check_loop(statement, report);
    }
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        check_call(call, report);
    }
}

fn check_loop(statement: ForStmtSyntax<'_>, report: &mut Report<'_, '_>) {
    let Some(pattern) = statement.pattern().as_::<TuplePatternSyntax<'_>>() else {
        return;
    };
    let elements: Vec<_> = pattern.elements().iter().collect();
    if let [index, item] = elements[..]
        && as_call(statement.sequence())
            .and_then(enumerated_name)
            .is_some()
    {
        report_unused(
            (*index, index.pattern().is::<WildcardPatternSyntax<'_>>()),
            (*item, item.pattern().is::<WildcardPatternSyntax<'_>>()),
            report,
        );
    }
}

fn check_call(call: FunctionCallExprSyntax<'_>, report: &mut Report<'_, '_>) {
    let Some(enumerated) = enumerated_name(call) else {
        return;
    };
    let Some((closure, consumer)) = consuming_closure(call) else {
        return;
    };
    let parameters = closure
        .signature()
        .and_then(|signature| signature.parameter_clause());
    if let Some(parameters) = parameters {
        check_parameters(parameters, report);
        return;
    }
    let mut usage = Usage::default();
    for child in closure.children() {
        walk(&mut usage, child);
    }
    usage.add_member_of(consumer);
    match (usage.uses_index, usage.uses_item) {
        (true, false) => report.at(enumerated.start_position(), UNUSED_ITEM),
        (false, true) => report.at(enumerated.start_position(), UNUSED_INDEX),
        _ => {}
    }
}

fn enumerated_name(call: FunctionCallExprSyntax<'_>) -> Option<TokenSyntax<'_>> {
    let called = call
        .called_expression()
        .as_::<MemberAccessExprSyntax<'_>>()?;
    let name = called.decl_name().base_name();
    let is_enumerated = name.text() == "enumerated"
        && called.base().is_some()
        && call.arguments().is_empty()
        && call.trailing_closure().is_none();
    is_enumerated.then_some(name)
}

fn consuming_closure(
    call: FunctionCallExprSyntax<'_>,
) -> Option<(ClosureExprSyntax<'_>, Syntax<'_>)> {
    let access = call.parent()?.as_::<MemberAccessExprSyntax<'_>>()?;
    if access.decl_name().base_name().text() == "filter" {
        return None;
    }
    let consumer = access.parent()?.as_::<FunctionCallExprSyntax<'_>>()?;
    Some((consumer.trailing_closure()?, *consumer))
}

fn check_parameters(parameters: Syntax<'_>, report: &mut Report<'_, '_>) {
    let Some(parameters) = parameters.as_::<ClosureShorthandParameterListSyntax<'_>>() else {
        return;
    };
    let names: Vec<_> = parameters
        .iter()
        .map(|parameter| parameter.name())
        .collect();
    if let [index, item] = names[..] {
        let is_wildcard = |name: TokenSyntax<'_>| name.token_kind() == TokenKind::Wildcard;
        report_unused(
            (*index, is_wildcard(index)),
            (*item, is_wildcard(item)),
            report,
        );
    }
}

fn report_unused(index: (Syntax<'_>, bool), item: (Syntax<'_>, bool), report: &mut Report<'_, '_>) {
    if index.1 {
        report.at(index.0.start_position(), UNUSED_INDEX);
    } else if item.1 {
        report.at(item.0.start_position(), UNUSED_ITEM);
    }
}

#[derive(Default)]
struct Usage {
    uses_index: bool,
    uses_item: bool,
}

impl<'a> SyntaxVisitor<'a> for Usage {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if node.is::<ClosureExprSyntax<'_>>() {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(reference) = node.as_::<DeclReferenceExprSyntax<'_>>() {
            self.add_reference(reference);
        }
        VisitorContinueKind::VisitChildren
    }
}

impl Usage {
    fn add_reference(&mut self, reference: DeclReferenceExprSyntax<'_>) {
        match reference.base_name().text() {
            "$0" if is_split_in_pair(reference) => {
                self.uses_index = true;
                self.uses_item = true;
            }
            "$0" if is_item(reference) => self.uses_item = true,
            "$0" => self.uses_index = true,
            "$1" => self.uses_item = true,
            _ => {}
        }
    }

    fn add_member_of(&mut self, consumer: Syntax<'_>) {
        for parent in consumer.ancestors() {
            if let Some(access) = parent.as_::<MemberAccessExprSyntax<'_>>() {
                match access.decl_name().base_name().text() {
                    "offset" | "0" => {
                        self.uses_index = true;
                        return;
                    }
                    "element" | "1" => {
                        self.uses_item = true;
                        return;
                    }
                    _ => {}
                }
            } else if !is_transparent(parent) {
                return;
            }
        }
    }
}

fn is_item(reference: DeclReferenceExprSyntax<'_>) -> bool {
    reference
        .parent()
        .and_then(|parent| parent.as_::<MemberAccessExprSyntax<'_>>())
        .is_some_and(|access| matches!(access.decl_name().base_name().text(), "element" | "1"))
}

fn is_split_in_pair(reference: DeclReferenceExprSyntax<'_>) -> bool {
    let pattern = reference
        .parent()
        .and_then(|parent| parent.as_::<InitializerClauseSyntax<'_>>())
        .and_then(|initializer| initializer.parent())
        .and_then(|parent| parent.as_::<PatternBindingSyntax<'_>>())
        .and_then(|binding| binding.pattern().as_::<TuplePatternSyntax<'_>>());
    pattern.is_some_and(|pattern| {
        pattern.elements().len() == 2
            && !pattern
                .elements()
                .iter()
                .any(|element| element.pattern().is::<WildcardPatternSyntax<'_>>())
    })
}

fn is_transparent(node: Syntax<'_>) -> bool {
    node.is::<OptionalChainingExprSyntax<'_>>()
        || node.is::<ForceUnwrapExprSyntax<'_>>()
        || node.is::<LabeledExprSyntax<'_>>()
        || node.is::<LabeledExprListSyntax<'_>>()
        || node
            .as_::<TupleExprSyntax<'_>>()
            .is_some_and(|tuple| tuple.elements().len() == 1)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn counts_the_parts_of_the_pair() {
        assert_eq!(
            positions("unused_enumerated", "a.enumerated().map { $0.1 }"),
            [(1, 3)]
        );
        assert!(positions("unused_enumerated", "a.enumerated().map { $0.offset + $1 }").is_empty());
        assert!(
            positions(
                "unused_enumerated",
                "a.enumerated().map { let (i, x) = $0 }"
            )
            .is_empty()
        );
        assert_eq!(
            positions(
                "unused_enumerated",
                "a.enumerated().map { let (i, _) = $0 }"
            ),
            [(1, 3)]
        );
    }

    #[test]
    fn follows_the_member_of_the_result() {
        assert!(
            positions(
                "unused_enumerated",
                "(a.enumerated().min { $0.1 < $1.1 })?.x.offset"
            )
            .is_empty()
        );
        assert_eq!(
            positions(
                "unused_enumerated",
                "a.enumerated().min { $0.1 < $1.1 }?.element"
            ),
            [(1, 3)]
        );
    }

    #[test]
    fn separates_nested_closures() {
        let source = "a.enumerated().map { b.enumerated().map { $0 }; return $0.element }";
        assert_eq!(positions("unused_enumerated", source), [(1, 3), (1, 24)]);
        let source = "a.enumerated().map { $0.offset }.enumerated().map { $1 }";
        assert_eq!(positions("unused_enumerated", source), [(1, 3), (1, 34)]);
    }
}
