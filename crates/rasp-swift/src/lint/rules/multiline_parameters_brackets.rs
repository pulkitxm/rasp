use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionParameterClauseSyntax, Syntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("multiline_parameters_brackets", check).opt_in();

const REASON: &str = "Multiline parameters should have their surrounding brackets in a new line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for clause in file.nodes::<FunctionParameterClauseSyntax<'_>>() {
        let Some(first) = clause.parameters().first() else {
            continue;
        };
        if !clause.parent().is_some_and(is_checked) {
            continue;
        }
        let (left, right) = (clause.left_paren(), clause.right_paren());
        let is_multiline = clause
            .parameters()
            .iter()
            .any(|parameter| follows_newline(*parameter));
        let closes_on_new_line = follows_newline(*right);
        if (is_multiline || closes_on_new_line) && !follows_newline(*first) {
            report.at(left.end_position_before_trailing_trivia(), REASON);
        }
        if is_multiline && !closes_on_new_line {
            report.at(right.start_position(), REASON);
        }
    }
}

fn is_checked(owner: Syntax<'_>) -> bool {
    matches!(
        owner.kind(),
        SyntaxKind::FunctionSignature | SyntaxKind::SubscriptDecl
    )
}

fn follows_newline(node: Syntax<'_>) -> bool {
    node.leading_trivia().iter().any(|piece| piece.is_newline())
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
    fn calls_and_closures_are_not_checked() {
        assert_marked(RULE, "", "a(b,\n  c)\nlet d = { (e: Int,\n  f: Int) in 1 }");
    }
}
