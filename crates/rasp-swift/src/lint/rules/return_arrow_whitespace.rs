use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{Syntax, SyntaxKind, TokenKind, TokenSyntax, Trivia, TriviaPiece};

pub const RULE: Rule = Rule::warning("return_arrow_whitespace", check);

const REASON: &str =
    "Return arrow and return type should be separated by a single space or on a separate line";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for triple in file.tokens.windows(3) {
        let [previous, arrow, next] = triple else {
            continue;
        };
        if arrow.token_kind() != TokenKind::Arrow || !is_checked(*arrow) {
            continue;
        }
        let starts_line = has_newline(arrow.leading_trivia());
        let ends_line = has_newline(next.leading_trivia());
        let is_good_before = starts_line || is_one_space(previous.trailing_trivia());
        let is_good_after = ends_line || is_one_space(arrow.trailing_trivia());
        if is_good_before && is_good_after {
            continue;
        }
        let (start, before) = if starts_line {
            (arrow.start_position(), "")
        } else {
            (previous.end_position_before_trailing_trivia(), " ")
        };
        let after = if ends_line { "" } else { " " };
        let end = arrow.end_position();
        report.at(start, REASON);
        if file.comments_between(start, end).is_empty() {
            report.edit(start, start..end, format!("{before}->{after}"));
        }
    }
}

fn is_checked(arrow: TokenSyntax<'_>) -> bool {
    let is_type = |node: &Syntax<'_>| {
        matches!(
            node.kind(),
            SyntaxKind::FunctionType | SyntaxKind::FunctionSignature | SyntaxKind::ClosureSignature
        )
    };
    arrow.ancestors().nth(1).as_ref().is_some_and(is_type)
}

fn has_newline(trivia: Trivia<'_>) -> bool {
    trivia.iter().any(|piece| piece.is_newline())
}

const fn is_one_space(trivia: Trivia<'_>) -> bool {
    matches!(trivia, [TriviaPiece::Spaces(1)])
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn a_line_break_replaces_the_space_on_its_side() {
        let source = "func a()  ->  \n  B {}\nfunc c()\n  ->D {}\n";
        assert_eq!(
            positions("return_arrow_whitespace", "", source),
            [(1, Some(9)), (4, Some(3))]
        );
        assert_eq!(
            fixed("return_arrow_whitespace", "", source),
            "func a() ->\n  B {}\nfunc c()\n  -> D {}\n"
        );
    }

    #[test]
    fn comments_stay_and_subscripts_are_not_checked() {
        let source = "func a() /* b */-> C {}\nsubscript(a: B)->C { d }\n";
        assert_eq!(
            positions("return_arrow_whitespace", "", source),
            [(1, Some(9))]
        );
        assert_eq!(fixed("return_arrow_whitespace", "", source), source);
    }
}
