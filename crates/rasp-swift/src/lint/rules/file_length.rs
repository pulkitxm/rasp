use super::Rule;
use crate::lint::code_lines::lines_with_code;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::TokenKind;

pub const RULE: Rule = Rule::warning("file_length", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(400, Some(1000));
    let last = match &file.lines[..] {
        [.., previous, last] if last.text.is_empty() => previous,
        [.., last] => last,
        [] => return,
    };
    let (length, suffix) = if options.bool("ignore_comment_only_lines", false) {
        let has_code = lines_with_code(file, |token| token.token_kind() != TokenKind::EndOfFile);
        let length = has_code.into_iter().filter(|has_code| *has_code).count();
        (length, " excluding comments and whitespaces")
    } else {
        (last.number, "")
    };
    if let Some((severity, limit)) = levels.severity_above(length) {
        report.at_with(
            last.start,
            severity,
            format!(
                "File should contain {limit} lines or less{suffix}: currently contains {length}"
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::linted;

    fn found(options: &str, source: &str) -> (usize, String) {
        let violation = linted("file_length", options, source).remove(0);
        let reason = violation.reason;
        let length = reason.rsplit(' ').next().unwrap_or_default().to_owned();
        (violation.location.line, length)
    }

    #[test]
    fn the_last_line_break_does_not_start_a_line() {
        assert_eq!(found("warning: 0", "a\n\n// b\n"), (3, "3".to_owned()));
        assert_eq!(found("warning: 0", "a\r\n\r\n// b"), (3, "3".to_owned()));
    }

    #[test]
    fn lines_with_only_comments_are_ignored_on_request() {
        let options = "warning: 0\nignore_comment_only_lines: true";
        assert_eq!(
            found(options, "a // b\n// c\n\nd\n// e"),
            (5, "2".to_owned())
        );
    }
}
