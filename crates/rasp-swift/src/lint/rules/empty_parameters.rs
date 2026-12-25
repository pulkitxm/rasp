use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionTypeSyntax, IdentifierTypeSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("empty_parameters", check);

const REASON: &str = "Prefer `() -> ` over `Void -> `";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionTypeSyntax<'_>>() {
        let parameters = function.parameters();
        let Some(parameter) = parameters.only() else {
            continue;
        };
        let is_void = parameter
            .type_()
            .as_::<IdentifierTypeSyntax<'_>>()
            .is_some_and(|name| name.name().text() == "Void");
        if !is_void {
            continue;
        }
        let position = function.start_position();
        report.at(position, REASON);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "empty_parameters";

    #[test]
    fn keeps_a_type_whose_closures_and_calls_have_a_value() {
        let source = "let f: ((Void) -> Int) -> (Void) async -> Void = { _ in 1 }";
        assert_eq!(positions(RULE, "", source), [(1, Some(9)), (1, Some(27))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn allows_types_that_only_contain_void() {
        assert!(positions(RULE, "", "let f: (Void?) -> Int\nlet g: (Void, Int) -> Int").is_empty());
    }
}
