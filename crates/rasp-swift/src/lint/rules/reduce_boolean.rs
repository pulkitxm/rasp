use super::Rule;
use crate::lint::calls::called_member;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{BooleanLiteralExprSyntax, FunctionCallExprSyntax, Keyword, SyntaxCollection};

pub const RULE: Rule = Rule::warning("reduce_boolean", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(name) = called_member(call).filter(|name| name.text() == "reduce") else {
            continue;
        };
        if let Some(initial) = initial_boolean(call) {
            let suggested = if initial { "allSatisfy" } else { "contains" };
            report.at(name.start_position(), format!("Use `{suggested}` instead"));
        }
    }
}

fn initial_boolean(call: FunctionCallExprSyntax<'_>) -> Option<bool> {
    let argument = call.arguments().first()?;
    if argument.label().is_some_and(|label| label.text() != "into") {
        return None;
    }
    let literal = argument
        .expression()
        .as_::<BooleanLiteralExprSyntax<'_>>()?;
    Some(literal.literal().is_keyword(Keyword::True))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::violations;

    #[test]
    fn names_the_replacement() {
        let found = violations(
            "reduce_boolean",
            "{}",
            "a.reduce(into: true) {}\nb.reduce(false, f)\n",
        );
        let reasons: Vec<_> = found
            .iter()
            .map(|violation| violation.reason.as_str())
            .collect();
        assert_eq!(
            reasons,
            ["Use `allSatisfy` instead", "Use `contains` instead"]
        );
    }

    #[test]
    fn needs_a_plain_literal() {
        assert!(
            violations(
                "reduce_boolean",
                "{}",
                "a.reduce((true)) {}\nreduce(true) {}"
            )
            .is_empty()
        );
    }
}
