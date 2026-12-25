use super::Rule;
use crate::lint::file::File;
use crate::lint::names::has_modifier;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionDeclSyntax, Keyword, SyntaxCollection};

pub const RULE: Rule = Rule::warning("function_parameter_count", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(5, Some(8));
    let ignores_defaults = options.bool("ignores_default_parameters", true);
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if has_modifier(function.modifiers(), Keyword::Override) {
            continue;
        }
        let parameters = function.signature().parameter_clause().parameters();
        let count = parameters
            .iter()
            .filter(|parameter| !ignores_defaults || parameter.default_value().is_none())
            .count();
        if let Some((severity, _)) = levels.severity_above(count) {
            let limit = levels.warning;
            report.at_with(
                function.func_keyword().start_position(),
                severity,
                format!(
                    "Function should have {limit} parameters or less: it currently has {count}"
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn overrides_and_other_declarations_are_not_counted() {
        let source = "class A {\n  override func b(c: Int) {}\n  init(c: Int) {}\n\
                      \u{20} subscript(c: Int) -> Int { c }\n  static func b(c: Int) {}\n}";
        assert_eq!(
            findings("function_parameter_count", "warning: 0", source),
            ["5:10"]
        );
    }
}
