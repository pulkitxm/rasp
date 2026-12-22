use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CatchItemSyntax, ExpressionPatternSyntax, ForStmtSyntax, FunctionCallExprSyntax,
    MatchingPatternConditionSyntax, PatternExprSyntax, SwitchCaseItemSyntax, Syntax,
    SyntaxCollection, SyntaxKind, TupleExprSyntax, TuplePatternSyntax, ValueBindingPatternSyntax,
};

pub const RULE: Rule = Rule::warning("pattern_matching_keywords", check).opt_in();

#[derive(Clone, Copy)]
struct Binding<'a> {
    keyword: &'a str,
    start: usize,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for item in file.nodes::<SwitchCaseItemSyntax<'_>>() {
        first_binding(*item.pattern(), report);
    }
    for item in file.nodes::<CatchItemSyntax<'_>>() {
        if let Some(pattern) = item.pattern() {
            first_binding(*pattern, report);
        }
    }
    for condition in file.nodes::<MatchingPatternConditionSyntax<'_>>() {
        first_binding(*condition.pattern(), report);
    }
    for statement in file.nodes::<ForStmtSyntax<'_>>() {
        first_binding(*statement.pattern(), report);
    }
}

fn first_binding<'a>(node: Syntax<'a>, report: &mut Report<'_, '_>) -> Option<Binding<'a>> {
    if let Some(pattern) = node.as_::<ExpressionPatternSyntax<'_>>() {
        return first_binding(*pattern.expression(), report);
    }
    if let Some(expression) = node.as_::<PatternExprSyntax<'_>>() {
        return first_binding(*expression.pattern(), report);
    }
    if let Some(binding) = node.as_::<ValueBindingPatternSyntax<'_>>() {
        first_binding(*binding.pattern(), report);
        return Some(Binding {
            keyword: binding.binding_specifier().text(),
            start: binding.start_position(),
        });
    }
    let (elements, place) = group(node)?;
    let is_blocked = elements.iter().any(|element| is_name(*element));
    let bindings: Vec<_> = elements
        .into_iter()
        .filter_map(|element| first_binding(element, report))
        .collect();
    let first = *bindings.first()?;
    if is_blocked
        || bindings
            .iter()
            .any(|binding| binding.keyword != first.keyword)
    {
        return None;
    }
    if bindings.len() > 1 {
        for binding in &bindings {
            report.at(
                binding.start,
                format!(
                    "Combine multiple pattern bindings by moving binding keywords out of {place}"
                ),
            );
        }
    }
    Some(first)
}

fn group(node: Syntax<'_>) -> Option<(Vec<Syntax<'_>>, &'static str)> {
    if let Some(tuple) = node.as_::<TuplePatternSyntax<'_>>() {
        let elements = tuple.elements().iter().map(|element| *element.pattern());
        return Some((elements.collect(), "tuple"));
    }
    let (list, place) = if let Some(tuple) = node.as_::<TupleExprSyntax<'_>>() {
        (tuple.elements(), "tuple")
    } else {
        let call = node.as_::<FunctionCallExprSyntax<'_>>()?;
        if call.called_expression().kind() != SyntaxKind::MemberAccessExpr {
            return None;
        }
        (call.arguments(), "associated values")
    };
    let elements = list.iter().map(|element| *element.expression());
    Some((elements.collect(), place))
}

fn is_name(element: Syntax<'_>) -> bool {
    match element.kind() {
        SyntaxKind::DeclReferenceExpr | SyntaxKind::IdentifierPattern => true,
        SyntaxKind::ExpressionPattern | SyntaxKind::PatternExpr => element.children().any(is_name),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_the_same_keyword_everywhere() {
        assert_marked(
            "pattern_matching_keywords",
            "",
            "switch a {\ncase .b(↓let c, ↓let d): 1\ncase .b(let c, var d): 1\ncase .b(let c, 2): 1\n}",
        );
    }
}
