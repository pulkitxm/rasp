use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{Keyword, TokenKind, TokenSyntax};

pub const RULE: Rule = Rule::warning("trailing_semicolon", check);

const REASON: &str = "Lines should not have trailing semicolons";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for triple in file.tokens.windows(3) {
        let [previous, semicolon, next] = triple else {
            continue;
        };
        let is_last_of_line = next.leading_trivia().iter().any(|piece| piece.is_newline());
        if semicolon.token_kind() != TokenKind::Semicolon || !is_last_of_line {
            continue;
        }
        let position = semicolon.start_position();
        report.at(position, REASON);
        if !would_join(*previous, *next) {
            let has_comment = semicolon
                .leading_trivia()
                .iter()
                .any(|piece| piece.is_comment());
            let start = if has_comment {
                position
            } else {
                semicolon.position()
            };
            report.edit(position, start..position + 1, "");
        }
    }
}

fn would_join(previous: TokenSyntax<'_>, next: TokenSyntax<'_>) -> bool {
    matches!(next.token_kind(), TokenKind::LeftBrace | TokenKind::Period)
        || (previous.is_keyword(Keyword::Return) && !ends_statements(next))
}

fn ends_statements(token: TokenSyntax<'_>) -> bool {
    matches!(
        token.token_kind(),
        TokenKind::RightBrace
            | TokenKind::EndOfFile
            | TokenKind::AtSign
            | TokenKind::PoundIf
            | TokenKind::PoundElse
            | TokenKind::PoundElseif
            | TokenKind::PoundEndif
    ) || matches!(token.keyword(), Some(Keyword::Case | Keyword::Default))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn a_semicolon_that_separates_statements_stays() {
        let source = "func f() {\n  a;\n  .b()\n  c;\n  { d }()\n  return;\n  e()\n}\n";
        assert_eq!(
            positions("trailing_semicolon", "", source),
            [(2, Some(4)), (4, Some(4)), (6, Some(9))]
        );
        assert_eq!(fixed("trailing_semicolon", "", source), source);
    }

    #[test]
    fn a_semicolon_on_its_own_line_leaves_no_empty_line() {
        let source = "a\n;\nb\n// c\n;\nd\n";
        assert_eq!(fixed("trailing_semicolon", "", source), "a\nb\n// c\n\nd\n");
    }

    #[test]
    fn comments_after_a_removed_semicolon_stay() {
        let source = "return; // a\n#if b\nc; /* d */\n#endif\n";
        assert_eq!(
            fixed("trailing_semicolon", "", source),
            "return // a\n#if b\nc /* d */\n#endif\n"
        );
    }
}
