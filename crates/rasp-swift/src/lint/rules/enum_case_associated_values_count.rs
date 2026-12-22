use super::Rule;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::{EnumCaseElementSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("enum_case_associated_values_count", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(5, Some(6));
    for element in file.nodes::<EnumCaseElementSyntax<'_>>() {
        let count = element
            .parameter_clause()
            .map_or(0, |clause| clause.parameters().len());
        if count == 0 || count < levels.warning {
            continue;
        }
        let severity = if levels.error.is_some_and(|error| count >= error) {
            Severity::Error
        } else {
            Severity::Warning
        };
        report.at_with(
            element.start_position(),
            severity,
            format!(
                "Enum case {} should contain less than {} associated values: currently contains {count}",
                element.name().text(),
                levels.warning
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::options::Severity;
    use crate::lint::testing::{positions, violations};

    const RULE: &str = "enum_case_associated_values_count";

    #[test]
    fn the_reason_always_names_the_warning_level() {
        let source = "enum A { case b(Int, Int, Int) }\n";
        let found = violations(RULE, "[2, 3]", source);
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(
            found[0].reason,
            "Enum case b should contain less than 2 associated values: currently contains 3"
        );
    }

    #[test]
    fn a_tuple_is_one_value() {
        let source = "enum A { case b((Int, Int, Int, Int, Int)) }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
