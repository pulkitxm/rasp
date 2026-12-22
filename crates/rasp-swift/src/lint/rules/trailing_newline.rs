use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("trailing_newline", check);

const REASON: &str = "Files should have a single trailing newline";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let end = file.source.trim_end_matches(is_newline).len();
    let mut newlines = file.source[end..].char_indices().skip(1);
    let extra = newlines.next().map(|(index, _)| end + index);
    if extra.is_none() && end < file.source.len() {
        return;
    }
    let Some(last) = file
        .lines
        .iter()
        .rfind(|line| !line.text.is_empty() || line.end() < file.source.len())
    else {
        return;
    };
    report.line(last.number, REASON);
    match extra {
        Some(extra) => report.edit(last.start, extra..file.source.len(), ""),
        None => report.edit(last.start, end..end, "\n"),
    }
}

const fn is_newline(character: char) -> bool {
    matches!(character, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn a_file_ends_with_one_newline() {
        for (source, line, expected) in [
            ("a", 1, "a\n"),
            ("a\n\n\n", 3, "a\n"),
            ("a\n ", 2, "a\n \n"),
        ] {
            assert_eq!(positions("trailing_newline", "", source), [(line, None)]);
            assert_eq!(fixed("trailing_newline", "", source), expected);
        }
    }

    #[test]
    fn blanks_before_the_last_newline_belong_to_a_line() {
        assert_eq!(positions("trailing_newline", "", "a\n\n  \n"), []);
    }
}
