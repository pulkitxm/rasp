use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::{Keyword, SyntaxKind, TokenKind, TokenSyntax};

pub const RULE: Rule = Rule::warning("statement_position", check);

const CUDDLED: &str =
    "Else and catch should be on the same line, one space after the previous declaration";
const UNCUDDLED: &str =
    "Else and catch should be on the next line, with equal indentation to the previous declaration";
const BLANKS: [char; 2] = [' ', '\t'];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let is_uncuddled =
        options.choice("statement_mode", &["default", "uncuddled_else"]) == Some("uncuddled_else");
    for pair in file.tokens.windows(2) {
        let [previous, keyword] = pair else {
            continue;
        };
        if !continues_statement(*keyword) {
            continue;
        }
        if is_uncuddled {
            check_uncuddled(file, *previous, *keyword, report);
        } else {
            check_cuddled(file, *previous, *keyword, report);
        }
    }
}

fn continues_statement(token: TokenSyntax<'_>) -> bool {
    let Some(parent) = token.parent() else {
        return false;
    };
    match token.keyword() {
        Some(Keyword::Else) => matches!(parent.kind(), SyntaxKind::IfExpr | SyntaxKind::GuardStmt),
        Some(Keyword::Catch) => parent.kind() == SyntaxKind::CatchClause,
        _ => false,
    }
}

fn check_cuddled(
    file: &File<'_>,
    previous: TokenSyntax<'_>,
    keyword: TokenSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let start = previous.end_position_before_trailing_trivia();
    let end = keyword.start_position();
    let gap = file.part(start..end);
    let position = if previous.token_kind() == TokenKind::RightBrace {
        previous.start_position()
    } else if gap.is_empty() {
        end
    } else {
        return;
    };
    if gap != " " && gap.trim().is_empty() {
        report.at(position, CUDDLED);
        if file
            .written
            .settings()
            .line_break_before_control_flow_keywords
        {
            report.accept_from_formatter(position, Layout::Kept(start..end));
        }
        report.edit(position, start..end, " ");
    }
}

fn check_uncuddled(
    file: &File<'_>,
    brace: TokenSyntax<'_>,
    keyword: TokenSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    if brace.token_kind() != TokenKind::RightBrace {
        return;
    }
    let end = keyword.start_position();
    let gap = file.part(brace.end_position_before_trailing_trivia()..end);
    let indentation = gap.trim_start_matches('\n');
    if !indentation.trim_matches(BLANKS).is_empty() {
        return;
    }
    let before = file.part(..brace.start_position());
    let position = before.trim_end_matches(BLANKS).len();
    let (_, expected) = before.split_at(position);
    let is_on_same_line = indentation.len() == gap.len();
    if is_on_same_line || indentation != expected {
        let line_break = if is_on_same_line { "\n" } else { "" };
        report.at(position, UNCUDDLED);
        report.edit(
            position,
            end - indentation.len()..end,
            format!("{line_break}{expected}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const UNCUDDLED: &str = "statement_position: {statement_mode: uncuddled_else}";

    #[test]
    fn one_space_separates_a_brace_from_the_keyword() {
        let source =
            "if a {\n}else if b {\n}  else {\n}\ndo {\n}\n\tcatch {\n}\nguard c()else { return }\n";
        assert_eq!(
            positions("statement_position", "", source),
            [(2, Some(1)), (3, Some(1)), (6, Some(1)), (9, Some(10)),]
        );
        assert_eq!(
            fixed("statement_position", "", source),
            "if a {\n} else if b {\n} else {\n}\ndo {\n} catch {\n}\nguard c() else { return }\n"
        );
    }

    #[test]
    fn comments_strings_and_multiline_guards_are_clean() {
        let source = "if a {\n} // b\nelse {\n}\nguard c\nelse { return }\nlet d = \"}else{\"\n#if e\nf {}\n#else\n#endif\n";
        assert_eq!(positions("statement_position", "", source), []);
        assert_eq!(positions("statement_position", UNCUDDLED, source), []);
    }

    #[test]
    fn an_uncuddled_keyword_has_the_indentation_of_the_brace() {
        let source =
            "  if a {\n  }else if b {\n  }\n  else {\n  }\n  do {\n  }\n\n    catch {\n  }\n";
        assert_eq!(
            positions("statement_position", UNCUDDLED, source),
            [(2, Some(1)), (7, Some(1))]
        );
        assert_eq!(
            fixed("statement_position", UNCUDDLED, source),
            "  if a {\n  }\n  else if b {\n  }\n  else {\n  }\n  do {\n  }\n\n  catch {\n  }\n"
        );
    }
}
