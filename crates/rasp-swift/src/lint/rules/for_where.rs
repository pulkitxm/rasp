use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    BinaryOperatorExprSyntax, ConditionElementSyntax, ExpressionStmtSyntax, ForStmtSyntax,
    IfExprSyntax, MatchingPatternConditionSyntax, OptionalBindingConditionSyntax, ReturnStmtSyntax,
    SequenceExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("for_where", check);

const REASON: &str = "`where` clauses are preferred over a single `if` inside a `for`";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_filters = options.bool("allow_for_as_filter", false);
    for statement in file.nodes::<ForStmtSyntax<'_>>() {
        if let Some(body) = only_if(statement)
            && statement.where_clause().is_none()
            && body.else_body().is_none()
            && body.conditions().only().is_some_and(is_simple)
            && !(allows_filters && returns(body))
        {
            report.at(body.start_position(), REASON);
        }
    }
}

fn only_if(statement: ForStmtSyntax<'_>) -> Option<IfExprSyntax<'_>> {
    let item = statement.body().statements().only()?.item();
    item.as_::<ExpressionStmtSyntax<'_>>()?.expression().as_()
}

fn is_simple(element: ConditionElementSyntax<'_>) -> bool {
    let condition = element.condition();
    !condition.is::<OptionalBindingConditionSyntax<'_>>()
        && !condition.is::<MatchingPatternConditionSyntax<'_>>()
        && condition
            .as_::<SequenceExprSyntax<'_>>()
            .is_none_or(|sequence| !has_logical_operator(sequence))
}

fn has_logical_operator(sequence: SequenceExprSyntax<'_>) -> bool {
    sequence.elements().iter().any(|element| {
        element
            .as_::<BinaryOperatorExprSyntax<'_>>()
            .is_some_and(|operator| matches!(operator.operator().text(), "&&" | "||"))
    })
}

fn returns(body: IfExprSyntax<'_>) -> bool {
    body.body()
        .statements()
        .iter()
        .any(|statement| statement.item().is::<ReturnStmtSyntax<'_>>())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "for_where";

    #[test]
    fn only_operators_of_the_condition_itself_matter() {
        assert_marked(RULE, "", "for a in b { ↓if (a && b) {} }");
        assert_marked(RULE, "", "for a in b { if try a && b {} }");
    }

    #[test]
    fn filters_return_at_their_own_level() {
        let options = "{allow_for_as_filter: true}";
        assert_marked(RULE, options, "for a in b { if a { c(); return } }");
        assert_marked(RULE, options, "for a in b { ↓if a { do { return } } }");
    }

    #[test]
    fn nested_loops_are_found() {
        assert_marked(RULE, "", "for a in b { for c in d { ↓if e {} } }");
        assert_marked(RULE, "", "while a { if b {} }");
    }
}
