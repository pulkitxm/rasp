use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, Syntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("multiline_arguments_brackets", check).opt_in();

const REASON: &str = "Multiline arguments should have their surrounding brackets in a new line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let (Some(first), Some(left), Some(right)) = (
            call.arguments().first(),
            call.left_paren(),
            call.right_paren(),
        ) else {
            continue;
        };
        let is_multiline = call
            .arguments()
            .iter()
            .any(|argument| follows_newline(*argument));
        let closes_on_new_line = follows_newline(*right);
        if (is_multiline || closes_on_new_line) && !follows_newline(*first) {
            report.at(left.end_position(), REASON);
        }
        if is_multiline && !closes_on_new_line {
            report.at(right.position(), REASON);
        }
    }
}

fn follows_newline(node: Syntax<'_>) -> bool {
    node.leading_trivia().iter().any(|piece| piece.is_newline())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_arguments_brackets";

    #[test]
    fn lines_inside_of_an_argument_do_not_count() {
        assert_marked(RULE, "", "a(b: [\n  1\n], c: { d in\n  d\n})");
        assert_marked(RULE, "", "a(↓b: 1\n)\nc(\n)");
    }
}
