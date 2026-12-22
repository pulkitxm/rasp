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
        let range = parameters.position()..parameters.end_position();
        let has_comment = !file.comments_between(range.start, range.end).is_empty();
        if !has_comment && parameter.ellipsis().is_none() {
            report.edit(position, range, "");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "empty_parameters";

    #[test]
    fn repairs_nested_function_types() {
        let source = "let f: ((Void) -> Int) -> (Void) async -> Void";
        assert_eq!(positions(RULE, "", source), [(1, Some(9)), (1, Some(27))]);
        assert_eq!(
            fixed(RULE, "", source),
            "let f: (() -> Int) -> () async -> Void"
        );
    }

    #[test]
    fn keeps_comments_and_variadic_parameters() {
        for source in ["let f: (Void /* a */) -> Int", "let f: (Void...) -> Int"] {
            assert_eq!(positions(RULE, "", source), [(1, Some(8))]);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn allows_types_that_only_contain_void() {
        assert!(positions(RULE, "", "let f: (Void?) -> Int\nlet g: (Void, Int) -> Int").is_empty());
    }
}
