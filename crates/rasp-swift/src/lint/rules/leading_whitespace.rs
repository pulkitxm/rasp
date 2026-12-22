use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("leading_whitespace", check);

const REASON: &str = "Files should not contain leading whitespace";
const BYTE_ORDER_MARK: char = '\u{feff}';
const ZERO_WIDTH_SPACE: char = '\u{200b}';

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let text = file
        .source
        .strip_prefix(BYTE_ORDER_MARK)
        .unwrap_or(file.source);
    let content = text.trim_start_matches(|c: char| c.is_whitespace() || c == ZERO_WIDTH_SPACE);
    if content.len() == text.len() || text == "\n" {
        return;
    }
    let start = file.source.len() - text.len();
    let end = file.source.len() - content.len();
    report.line(1, REASON);
    report.edit(0, start..end, "");
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn all_blanks_before_the_first_character_go() {
        let source = "\n\t \n  // a\n";
        assert_eq!(positions("leading_whitespace", "", source), [(1, None)]);
        assert_eq!(fixed("leading_whitespace", "", source), "// a\n");
    }

    #[test]
    fn a_file_with_only_a_newline_is_clean() {
        assert_eq!(positions("leading_whitespace", "", "\n"), []);
    }
}
