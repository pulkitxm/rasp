use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CatchClauseSyntax, ExpressionPatternSyntax, IdentifierPatternSyntax, PatternExprSyntax,
    PatternSyntax, SyntaxCollection, TupleExprSyntax, ValueBindingPatternSyntax,
};

pub const RULE: Rule = Rule::warning("untyped_error_in_catch", check).opt_in();

const REASON: &str = "Catch statements should not declare error variables without type casting";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for clause in file.nodes::<CatchClauseSyntax<'_>>() {
        let Some(item) = clause.catch_items().only() else {
            continue;
        };
        if item.where_clause().is_some() {
            continue;
        }
        let Some(binding) = item.pattern().and_then(as_binding) else {
            continue;
        };
        let Some(name) = binding
            .pattern()
            .as_::<IdentifierPatternSyntax<'_>>()
            .map(|pattern| pattern.identifier().text().trim_matches('`'))
        else {
            continue;
        };
        let position = clause.start_position();
        report.at(position, REASON);

        let is_unused = clause.body().tokens().all(|token| {
            let used = token.text().trim_matches('`');
            used != name && used != "error"
        });
        let start = clause.catch_keyword().end_position_before_trailing_trivia();
        let end = clause.body().start_position();
        if is_unused && file.comments_between(start, end).is_empty() {
            report.edit(position, start..end, " ");
        }
    }
}

fn as_binding(pattern: PatternSyntax<'_>) -> Option<ValueBindingPatternSyntax<'_>> {
    if let Some(binding) = pattern.as_() {
        return Some(binding);
    }
    pattern
        .as_::<ExpressionPatternSyntax<'_>>()?
        .expression()
        .as_::<TupleExprSyntax<'_>>()?
        .elements()
        .only()?
        .expression()
        .as_::<PatternExprSyntax<'_>>()?
        .pattern()
        .as_()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_a_name_when_the_body_could_read_another_error() {
        let source = "do {} catch let failure { print(error) }";
        assert_eq!(fixed("untyped_error_in_catch", source), source);
        assert_eq!(
            fixed("untyped_error_in_catch", "do {} catch let failure {}"),
            "do {} catch {}"
        );
    }
}
