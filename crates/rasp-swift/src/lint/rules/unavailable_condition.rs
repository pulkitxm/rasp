use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{AvailabilityConditionSyntax, IfExprSyntax, SyntaxCollection, TokenKind};

pub const RULE: Rule = Rule::warning("unavailable_condition", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<IfExprSyntax<'_>>() {
        let condition = statement
            .conditions()
            .only()
            .and_then(|element| element.condition().as_::<AvailabilityConditionSyntax<'_>>());
        let Some(condition) = condition else {
            continue;
        };
        if !statement.body().statements().is_empty() || has_other_availability(statement) {
            continue;
        }
        let keyword = condition.availability_keyword();
        let reason = if keyword.token_kind() == TokenKind::PoundAvailable {
            "Use #unavailable instead of #available with an empty body"
        } else {
            "Use #available instead of #unavailable with an empty body"
        };
        report.at(keyword.start_position(), reason);
    }
}

fn has_other_availability(statement: IfExprSyntax<'_>) -> bool {
    std::iter::successors(else_if(statement), |branch| else_if(*branch)).any(|branch| {
        branch
            .conditions()
            .iter()
            .any(|element| element.condition().is::<AvailabilityConditionSyntax<'_>>())
    })
}

fn else_if(statement: IfExprSyntax<'_>) -> Option<IfExprSyntax<'_>> {
    statement.else_body()?.as_()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::violations;

    #[test]
    fn suggests_the_opposite_condition() {
        let source =
            "if #available(iOS 14, *) {} else { f() }\nif #unavailable(iOS 14) { /* why */ }";
        let found = violations("unavailable_condition", "{}", source);
        let reasons: Vec<_> = found
            .iter()
            .map(|violation| violation.reason.as_str())
            .collect();
        assert_eq!(
            reasons,
            [
                "Use #unavailable instead of #available with an empty body",
                "Use #available instead of #unavailable with an empty body"
            ]
        );
    }

    #[test]
    fn allows_a_chain_of_versions() {
        let source =
            "if #available(iOS 14, *) {} else if a {} else if b, #available(iOS 13, *) { f() }";
        assert!(violations("unavailable_condition", "{}", source).is_empty());
        let source = "if #available(iOS 14, *), a {} else { f() }";
        assert!(violations("unavailable_condition", "{}", source).is_empty());
    }
}
