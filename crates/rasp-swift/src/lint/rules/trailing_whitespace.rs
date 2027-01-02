use super::Rule;
use crate::lint::file::{File, Line};
use crate::lint::options::Options;
use crate::lint::report::{Layout, Report};
use crate::syntax::{StringLiteralExprSyntax, TokenKind};

pub const RULE: Rule = Rule::warning("trailing_whitespace", check);

const REASON: &str = "Lines should not have trailing whitespace";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignores_empty_lines = options.bool("ignores_empty_lines", false);
    let ignores_comments = options.bool("ignores_comments", true);
    let ignores_literals = options.bool("ignores_literals", false);
    let mut texts = file
        .tokens
        .iter()
        .filter(|token| {
            matches!(
                token.token_kind(),
                TokenKind::StringSegment | TokenKind::RegexLiteralPattern
            )
        })
        .map(|token| token.start_position()..token.end_position_before_trailing_trivia())
        .peekable();
    for line in &file.lines {
        let text = line.text.trim_end_matches([' ', '\t']);
        let end = line.start + text.len();
        if end == line.end()
            || (ignores_empty_lines && text.is_empty())
            || (ignores_comments && ends_in_comment(file, line, end))
            || (ignores_literals && ends_in_string(file, line))
        {
            continue;
        }
        report.at(end, REASON);
        if text.is_empty() && file.written.settings().indent_blank_lines {
            report.accept_from_formatter(end, Layout::Always);
        }
        while texts.next_if(|text| text.end <= end).is_some() {}
        if texts.peek().is_none_or(|text| text.start >= line.end()) {
            report.edit(end, end..line.end(), "");
        }
    }
}

fn ends_in_comment(file: &File<'_>, line: &Line<'_>, end: usize) -> bool {
    let indentation = line.text.len() - line.text.trim_start_matches([' ', '\t']).len();
    file.comments_between(0, line.end())
        .last()
        .is_some_and(|comment| {
            comment.end() >= end
                && comment.end() > line.start
                && (comment.text.starts_with("//") || comment.start <= line.start + indentation)
        })
}

fn ends_in_string(file: &File<'_>, line: &Line<'_>) -> bool {
    file.nodes::<StringLiteralExprSyntax<'_>>().any(|literal| {
        literal.start_position() < line.start
            && literal.end_position_before_trailing_trivia() > line.start
    })
}

#[cfg(test)]
mod tests {
    use crate::growth;
    use crate::lint::testing::{fixed, fixed_with, positions};

    #[test]
    fn a_long_block_comment_is_fixed_in_time() {
        let comment = |line: &str, count| format!("/*\n{}*/\n", line.repeat(count));
        let texts = |count| (comment("text  \n", count), comment("text\n", count));
        growth::in_a_straight_line("lines", 20_000, texts, |(source, wanted)| {
            let after = fixed_with("trailing_whitespace", "{ignores_comments: false}", source);
            assert_eq!(after, *wanted);
        });
    }

    #[test]
    fn the_text_of_a_string_keeps_its_blanks() {
        let source = "let a = \"\"\"\n  b  \n  \n    \n  \\(c)  \n  \"\"\"  \n";
        assert_eq!(positions("trailing_whitespace", source).len(), 5);
        assert_eq!(
            fixed("trailing_whitespace", source),
            "let a = \"\"\"\n  b  \n\n    \n  \\(c)  \n  \"\"\"\n"
        );
    }

    #[test]
    fn a_regular_expression_keeps_its_blanks() {
        let source = "let a = #/\n  key:\\ \n/#\n";
        assert_eq!(fixed("trailing_whitespace", source), source);
    }
}
