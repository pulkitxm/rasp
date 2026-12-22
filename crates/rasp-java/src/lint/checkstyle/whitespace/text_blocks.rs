use super::sheet::Sheet;
use crate::lint::{File, Finding};
use crate::token::TokenKind;

const RULE: &str = "TextBlockGoogleStyleFormatting";

fn width(text: &str) -> usize {
    text.chars().count()
}

fn column(file: &File<'_>, at: u32) -> usize {
    let start = file.line_start(file.line_index(at));
    file.source
        .get(start..at as usize)
        .map_or(0, |before| width(before))
}

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let file = sheet.file;
    for (index, token, _) in sheet.tokens() {
        if token.kind != TokenKind::TextBlock {
            continue;
        }
        let open = column(file, token.start);
        if index > 0 && !sheet.breaks_between(index - 1, index) {
            let message = "Start a text block on its own line";
            sheet.report(found, RULE, token.start, message);
        }
        let quotes = token.end.saturating_sub(3);
        let aligned = file.is_first_on_line(quotes);
        if !aligned || column(file, quotes) != open {
            let message = "Align the closing quotes of a text block with the opening quotes";
            sheet.report(found, RULE, quotes, message);
        }
        let content = token.start.saturating_add(3).min(quotes);
        let shallow = file
            .text(content, quotes)
            .split(['\n', '\r'])
            .skip(1)
            .filter(|line| !line.trim().is_empty())
            .any(|line| width(line) - width(line.trim_start()) < open);
        if shallow {
            let message = "Indent the text at least as far as the opening quotes";
            sheet.report(found, RULE, content, message);
        }
    }
}
