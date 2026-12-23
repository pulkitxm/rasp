use super::Rule;
use crate::lint::declarations::declares_function;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprListSyntax, PrefixOperatorExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
};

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
        if file.comments_between(start, end).is_empty()
            && !runs_code(*target)
            && !declares_function(file, "!")
        {
            report.edit(position, start..end, ".toggle()");
        }
    }
}

fn runs_code(target: Syntax<'_>) -> bool {
    matches!(
        target.kind(),
        SyntaxKind::AwaitExpr
            | SyntaxKind::ClosureExpr
            | SyntaxKind::FunctionCallExpr
            | SyntaxKind::MacroExpansionExpr
    ) || target.children().any(runs_code)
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
    fn shortens_a_subscripted_or_optional_target() {
        for (source, expected) in [
            ("a[i].b = !a[i].b", "a[i].b.toggle()"),
            ("a[0]?.b = !a[0]?.b", "a[0]?.b.toggle()"),
        ] {
            assert_eq!(fixed("toggle_bool", source), expected);
        }
    }

    #[test]
    fn ignores_other_values() {
        assert_marked("toggle_bool", "", "a = !b\na = !a && b\na.b = !b");
    }

    #[test]
    fn a_target_that_runs_code_twice_is_not_shortened() {
        let source = "flags[next()] = !flags[next()]";
        assert_marked("toggle_bool", "", "↓flags[next()] = !flags[next()]");
        assert_eq!(fixed("toggle_bool", source), source);
    }

    #[test]
    fn keeps_code_of_a_file_that_redeclares_the_operator() {
        let source = "prefix func ! (a: F) -> F { a }\na = !a";
        assert_eq!(crate::lint::testing::fixed("toggle_bool", source), source);
    }
}
