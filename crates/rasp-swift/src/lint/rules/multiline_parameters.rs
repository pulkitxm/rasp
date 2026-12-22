use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionDeclSyntax, FunctionSignatureSyntax, InitializerDeclSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("multiline_parameters", check).opt_in();

const REASON: &str =
    "Functions and methods parameters should be either on the same line, or one per line";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let most_on_a_line = if options.bool("allows_single_line", true) {
        options
            .usize("max_number_of_single_line_parameters")
            .unwrap_or(usize::MAX)
    } else {
        1
    };
    let functions = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .map(|function| (function.signature(), function.name()));
    let initializers = file
        .nodes::<InitializerDeclSyntax<'_>>()
        .map(|initializer| (initializer.signature(), initializer.init_keyword()));
    for (signature, name) in functions.chain(initializers) {
        if is_violation(file, signature, most_on_a_line) {
            report.at(name.start_position(), REASON);
        }
    }
}

fn is_violation(
    file: &File<'_>,
    signature: FunctionSignatureSyntax<'_>,
    most_on_a_line: usize,
) -> bool {
    let mut lines: Vec<_> = signature
        .parameter_clause()
        .parameters()
        .iter()
        .map(|parameter| file.line_number(parameter.start_position()))
        .collect();
    let count = lines.len();
    lines.dedup();
    match lines.len() {
        1 => count > most_on_a_line,
        distinct => distinct < count,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_parameters";

    #[test]
    fn a_single_line_can_be_limited() {
        let source = "func a(b: Int) {}\nstruct C { ↓init(d: Int, e: Int) {} }";
        assert_marked(RULE, "{allows_single_line: false}", source);
        let options = "{max_number_of_single_line_parameters: 1}";
        assert_marked(RULE, options, source);
        assert_marked(RULE, options, "func a(\n  b: Int,\n  c: Int) {}");
    }
}
