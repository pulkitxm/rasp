use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::trivia::edit_unless_commented;
use crate::syntax::{FunctionCallExprSyntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("no_space_in_method_call", check);

const REASON: &str = "Don't add a space between the method name and the parentheses";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let callee = call.called_expression();
        let start = callee.end_position_before_trailing_trivia();
        let end = callee.end_position();
        if call.left_paren().is_none() || callee.kind() == SyntaxKind::TupleExpr || start == end {
            continue;
        }
        report.at(start, REASON);
        edit_unless_commented(file, report, start, start..end, "");
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn a_comment_before_the_parentheses_stays() {
        let source = "a /* b */ (c)\nd (e) (f)\n";
        assert_eq!(
            positions("no_space_in_method_call", "", source),
            [(1, Some(2)), (2, Some(2)), (2, Some(6))]
        );
        assert_eq!(
            fixed("no_space_in_method_call", "", source),
            "a /* b */ (c)\nd(e)(f)\n"
        );
    }
}
