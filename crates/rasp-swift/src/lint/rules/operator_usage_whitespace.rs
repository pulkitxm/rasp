use super::Rule;
use crate::characters::characters;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AssignmentExprSyntax, BinaryOperatorExprSyntax, InitializerClauseSyntax, SyntaxKind,
    TokenSyntax, Trivia, TriviaPiece, TypeInitializerClauseSyntax, UnresolvedTernaryExprSyntax,
};

pub const RULE: Rule = Rule::warning("operator_usage_whitespace", check).opt_in();

const REASON: &str =
    "Operators should be surrounded by a single whitespace when they are being used";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let lines_around = options.usize("lines_look_around").unwrap_or(2);
    let skips_aligned = options.bool("skip_aligned_constants", true);
    let unspaced = options
        .strings("allowed_no_space_operators")
        .unwrap_or_else(|| vec!["...".to_owned(), "..<".to_owned()]);
    for operator in operators(file) {
        let (Some(previous), Some(next)) = (operator.previous_token(), operator.next_token())
        else {
            continue;
        };
        let may_be_unspaced = unspaced.iter().any(|allowed| allowed == operator.text());
        if !is_badly_spaced(previous, operator, next, may_be_unspaced) {
            continue;
        }
        let start = previous.end_position_before_trailing_trivia();
        let end = next.start_position();
        if skips_aligned && is_aligned(file, start..end, lines_around) {
            continue;
        }
        report.at(start, REASON);
        if [
            previous.trailing_trivia(),
            operator.leading_trivia(),
            operator.trailing_trivia(),
            next.leading_trivia(),
        ]
        .iter()
        .all(|trivia| trivia.iter().all(|piece| piece.is_whitespace()))
        {
            let text = operator.text();
            let replacement = if may_be_unspaced {
                text.to_owned()
            } else {
                format!(" {text} ")
            };
            report.edit(start, start..end, replacement);
        }
    }
}

fn operators<'a>(file: &File<'a>) -> impl Iterator<Item = TokenSyntax<'a>> {
    file.tokens.iter().copied().filter(|token| {
        token.parent().is_some_and(|parent| {
            let index = token.index_in_parent();
            match parent.kind() {
                SyntaxKind::AssignmentExpr => index == AssignmentExprSyntax::EQUAL,
                SyntaxKind::BinaryOperatorExpr => index == BinaryOperatorExprSyntax::OPERATOR,
                SyntaxKind::InitializerClause => index == InitializerClauseSyntax::EQUAL,
                SyntaxKind::TypeInitializerClause => index == TypeInitializerClauseSyntax::EQUAL,
                SyntaxKind::UnresolvedTernaryExpr => matches!(
                    index,
                    UnresolvedTernaryExprSyntax::QUESTION_MARK | UnresolvedTernaryExprSyntax::COLON
                ),
                _ => false,
            }
        })
    })
}

fn is_badly_spaced(
    previous: TokenSyntax<'_>,
    operator: TokenSyntax<'_>,
    next: TokenSyntax<'_>,
    may_be_unspaced: bool,
) -> bool {
    let (before, after) = (operator.leading_trivia(), next.leading_trivia());
    let is_unspaced = (previous.trailing_trivia().is_empty() && before.is_empty())
        || (operator.trailing_trivia().is_empty() && after.is_empty());
    if is_unspaced {
        return !may_be_unspaced;
    }
    let is_wide = (has_wide_space(previous.trailing_trivia()) && !has_newline(before))
        || has_wide_space(operator.trailing_trivia());
    is_wide
        && ![before, operator.trailing_trivia(), after]
            .iter()
            .any(|trivia| trivia.iter().any(|piece| piece.is_comment()))
}

fn has_wide_space(trivia: Trivia<'_>) -> bool {
    trivia
        .iter()
        .any(|piece| matches!(piece, TriviaPiece::Spaces(2..)))
}

fn has_newline(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_newline())
}

fn is_aligned(file: &File<'_>, range: std::ops::Range<usize>, lines_around: usize) -> bool {
    let text = file.source.get(range.clone()).unwrap_or_default();
    let Some((before, after)) = text.split_once('=') else {
        return false;
    };
    let is_assignment = !before.is_empty()
        && before.chars().all(char::is_whitespace)
        && after.chars().count() == 1
        && after.chars().all(char::is_whitespace);
    if !is_assignment {
        return false;
    }
    let index = file.line_number(range.end) - 1;
    let Some(offset) = file
        .lines
        .get(index)
        .and_then(|line| characters(line.text).position(|character| character == "="))
    else {
        return false;
    };
    (1..=lines_around)
        .flat_map(|distance| [index.checked_sub(distance), index.checked_add(distance)])
        .flatten()
        .filter_map(|index| file.lines.get(index))
        .any(|line| characters(line.text).nth(offset) == Some("="))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "operator_usage_whitespace";

    #[test]
    fn a_fix_keeps_comments() {
        let source = "a  /* b */ == c\nd  == e\n";
        assert_eq!(positions(RULE, source), [(1, 2), (2, 2)]);
        assert_eq!(fixed(RULE, source), "a  /* b */ == c\nd == e\n");
    }

    #[test]
    fn assignments_are_compared_with_the_lines_around() {
        let source = "a   = 1\n\nbcd = 1\n";
        assert_eq!(positions(RULE, source), []);
        let options = "{lines_look_around: 1}";
        assert_eq!(positions_with(RULE, options, source), [(1, 2)]);
        let options = "{skip_aligned_constants: false}";
        assert_eq!(positions_with(RULE, options, source), [(1, 2)]);
    }

    #[test]
    fn listed_operators_need_no_spaces() {
        let options = "{allowed_no_space_operators: ['+']}";
        assert_eq!(positions_with(RULE, options, "a+b\nc...d\n"), [(2, 2)]);
    }

    #[test]
    fn blanks_at_the_end_of_a_line_count_after_an_operator() {
        assert_eq!(fixed(RULE, "a =  \n  b\nc  \n  = d"), "a = b\nc  \n  = d");
    }
}
