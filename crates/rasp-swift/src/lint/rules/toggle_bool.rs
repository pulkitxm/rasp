use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExprListSyntax, PrefixOperatorExprSyntax, SyntaxCollection, SyntaxKind};

pub const RULE: Rule = Rule::warning("toggle_bool", check).opt_in();

const REASON: &str = "Prefer `someBool.toggle()` over `someBool = !someBool`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for list in file.nodes::<ExprListSyntax<'_>>() {
        let mut elements = list.iter();
        let (Some(target), Some(assignment), Some(value), None) = (
            elements.next(),
            elements.next(),
            elements.next(),
            elements.next(),
        ) else {
            continue;
        };
        let Some(negation) = value.as_::<PrefixOperatorExprSyntax<'_>>() else {
            continue;
        };
        if assignment.kind() != SyntaxKind::AssignmentExpr
            || negation.operator().text() != "!"
            || file.text(*target) != file.text(*negation.expression())
        {
            continue;
        }
        let position = target.start_position();
        report.at(position, REASON);
        let start = target.end_position_before_trailing_trivia();
        let end = negation.end_position_before_trailing_trivia();
        if file.comments_between(start, end).is_empty() {
            report.edit(position, start..end, ".toggle()");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(fixed("toggle_bool", "a /* why */ = !a"), "a /* why */ = !a");
    }

    #[test]
    fn ignores_other_values() {
        assert_marked("toggle_bool", "", "a = !b\na = !a && b\na.b = !b");
    }
}
