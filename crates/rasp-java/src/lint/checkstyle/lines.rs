use super::Rule;
use crate::lint::{File, Finding};

pub(super) const RULES: &[Rule] = &[tab_character, trailing_whitespace, line_length];

const MAX_WIDTH: u32 = 100;

fn finding(rule: &'static str, index: usize, column: Option<u32>, message: String) -> Finding {
    Finding {
        line: u32::try_from(index + 1).unwrap_or(u32::MAX),
        column,
        rule,
        message,
    }
}

fn tab_character(file: &File<'_>, found: &mut Vec<Finding>) {
    for index in 0..file.line_count() {
        if let Some(at) = file.line_text(index).find('\t') {
            let at = u32::try_from(file.line_start(index) + at).unwrap_or(u32::MAX);
            found.push(Finding {
                column: Some(file.column(at)),
                ..file.finding("FileTabCharacter", at, "Use spaces, not tabs".to_owned())
            });
        }
    }
}

fn trailing_whitespace(file: &File<'_>, found: &mut Vec<Finding>) {
    for index in 0..file.line_count() {
        let text = file.line_text(index);
        if text.ends_with([' ', '\t', '\u{b}', '\u{c}']) {
            let message = "Remove the whitespace at the end of the line".to_owned();
            found.push(finding("noTrailingWhitespace", index, None, message));
        }
    }
}

fn line_length(file: &File<'_>, found: &mut Vec<Finding>) {
    for index in 0..file.line_count() {
        let text = file.line_text(index);
        let end = u32::try_from(file.line_start(index) + text.len()).unwrap_or(u32::MAX);
        let width = file.token_column(end) - 1;
        if width > MAX_WIDTH && !is_exempt(text) {
            let message = format!("The line is {width} columns wide, the limit is {MAX_WIDTH}");
            found.push(finding("LineLength", index, None, message));
        }
    }
}

fn is_exempt(text: &str) -> bool {
    text.starts_with("package")
        || text.starts_with("import")
        || ["http://", "https://", "ftp://"]
            .iter()
            .any(|scheme| text.contains(scheme))
        || text.match_indices("href").any(|(at, word)| {
            text[at + word.len()..]
                .trim_start()
                .strip_prefix('=')
                .and_then(|rest| rest.trim_start().strip_prefix('"'))
                .is_some_and(|rest| rest.contains('"'))
        })
}
