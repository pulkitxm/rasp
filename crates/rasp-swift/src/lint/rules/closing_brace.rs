use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::trivia::edit_unless_commented;
use crate::syntax::TokenKind;

pub const RULE: Rule = Rule::warning("closing_brace", check);

const REASON: &str =
    "Closing brace with closing parenthesis should not have any whitespaces in the middle";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for pair in file.tokens.windows(2) {
        let [brace, parenthesis] = pair else {
            continue;
        };
        if brace.token_kind() != TokenKind::RightBrace
            || parenthesis.token_kind() != TokenKind::RightParen
            || brace.trailing_trivia().is_empty()
            || !parenthesis.leading_trivia().is_empty()
        {
            continue;
        }
        let position = brace.start_position();
        let start = brace.end_position_before_trailing_trivia();
        let end = parenthesis.start_position();
        report.at(position, REASON);
        edit_unless_commented(file, report, position, start..end, "");
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn a_comment_between_the_brackets_stays() {
        let source = "a({ b } /* c */)\nd({ e }  )\nf({ g } // h\n)\n";
        assert_eq!(
            positions("closing_brace", "", source),
            [(1, Some(7)), (2, Some(7))]
        );
        assert_eq!(
            fixed("closing_brace", "", source),
            "a({ b } /* c */)\nd({ e })\nf({ g } // h\n)\n"
        );
    }
}
