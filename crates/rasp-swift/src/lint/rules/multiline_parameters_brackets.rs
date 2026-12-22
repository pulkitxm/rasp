use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionDeclSyntax, FunctionParameterClauseSyntax, FunctionParameterSyntax,
    InitializerDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("multiline_parameters_brackets", check).opt_in();

const REASON: &str = "Multiline parameters should have their surrounding brackets in a new line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for clause in file.nodes::<FunctionParameterClauseSyntax<'_>>() {
        let parameters = clause.parameters();
        let (Some(first), Some(last)) = (parameters.first(), parameters.last()) else {
            continue;
        };
        let Some(name) = clause.parent().and_then(name_start) else {
            continue;
        };
        let (left, right) = (
            clause.left_paren().end_position_before_trailing_trivia(),
            clause.right_paren().start_position(),
        );
        let newlines = |start: usize, end: usize| file.source[start..end].matches('\n').count();
        let inside = parameters
            .iter()
            .map(|parameter| newlines(start_after_attributes(parameter), end(parameter)))
            .sum::<usize>();
        if newlines(name, right) <= inside {
            continue;
        }
        let is_blank = |start: usize, end: usize| {
            file.source[start..end]
                .chars()
                .all(|character| matches!(character, ' ' | '\t'))
        };
        if is_blank(left, start_after_attributes(first)) {
            report.at(left, REASON);
        }
        if is_blank(end(last), right) {
            report.at(right, REASON);
        }
    }
}

fn start_after_attributes(parameter: FunctionParameterSyntax<'_>) -> usize {
    parameter
        .attributes()
        .last_token()
        .and_then(|token| token.next_token())
        .map_or_else(
            || parameter.start_position(),
            |token| token.start_position(),
        )
}

fn end(parameter: FunctionParameterSyntax<'_>) -> usize {
    let end = |token: TokenSyntax<'_>| token.end_position_before_trailing_trivia();
    parameter
        .trailing_comma()
        .and_then(|token| token.previous_token())
        .map_or_else(|| parameter.end_position_before_trailing_trivia(), end)
}

fn name_start(owner: Syntax<'_>) -> Option<usize> {
    if let Some(subscript) = owner.as_::<SubscriptDeclSyntax<'_>>() {
        return Some(subscript.subscript_keyword().start_position());
    }
    let declaration = owner
        .parent()
        .filter(|_| owner.kind() == SyntaxKind::FunctionSignature)?;
    if let Some(function) = declaration.as_::<FunctionDeclSyntax<'_>>() {
        return Some(function.name().start_position());
    }
    declaration
        .as_::<InitializerDeclSyntax<'_>>()
        .map(|initializer| initializer.init_keyword().start_position())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_parameters_brackets";

    #[test]
    fn lines_inside_of_a_parameter_do_not_count() {
        assert_marked(RULE, "", "func a(b: [Int] = [\n  1\n], c: Int) {}");
        assert_marked(RULE, "", "func a(\n  b: Int, c: [Int] = [\n    1\n  ]↓) {}");
    }

    #[test]
    fn initializers_and_subscripts_are_checked() {
        assert_marked(RULE, "", "struct A {\n  init(↓a: Int,\n    b: Int↓) {}\n}");
        assert_marked(
            RULE,
            "",
            "struct A {\n  subscript(↓a: Int,\n    b: Int\n  ) -> Int { 1 }\n}",
        );
    }

    #[test]
    fn lines_before_the_parameters_count() {
        assert_marked(RULE, "", "func a<T,\n  U>(↓b: Int↓) {}");
        assert_marked(RULE, "", "func a<T,\n  U>(\n  b: Int\n) {}");
        assert_marked(
            RULE,
            "",
            "struct A {\n  subscript<T,\n    U>(↓b: Int↓) -> Int { 1 }\n}",
        );
    }

    #[test]
    fn a_parameter_begins_after_its_attributes() {
        assert_marked(RULE, "", "func a(@B c: Int,\n  d: Int↓) {}");
        assert_marked(RULE, "", "func a(↓c: Int, // d\n  e: Int /* f */) {}");
    }

    #[test]
    fn calls_and_closures_are_not_checked() {
        assert_marked(RULE, "", "a(b,\n  c)\nlet d = { (e: Int,\n  f: Int) in 1 }");
    }
}
