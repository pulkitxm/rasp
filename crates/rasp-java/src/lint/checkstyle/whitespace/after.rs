use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    line_comments(sheet, found);
    for (_, token, marks) in sheet.tokens() {
        let checked = match token.kind {
            TokenKind::Ellipsis | TokenKind::Keyword(Keyword::Case) => true,
            TokenKind::Comma => !sheet.touches_any(token.end, b";"),
            TokenKind::Semicolon => {
                !marks.has(Marks::EMPTY_STATEMENT) && !sheet.touches_any(token.end, b";)")
            }
            TokenKind::RightParen => marks.has(Marks::CAST),
            TokenKind::Identifier => marks.has(Marks::YIELD),
            _ => false,
        } || marks.has(Marks::FIRST_OF_ANNOTATIONS);
        if checked && sheet.touches_after(token.end) {
            let text = sheet.file.token_text(token);
            let message = format!("Put a space after `{text}`");
            sheet.report(found, "WhitespaceAfter", token.start, &message);
        }
    }
}

fn line_comments(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for comment in &sheet.file.lexed.comments {
        let mut at = comment.start;
        for line in sheet
            .file
            .text(comment.start, comment.end)
            .split_inclusive(['\n', '\r'])
        {
            let text = line.trim_start();
            let indent = line.len() - text.len();
            if let Some(text) = text.strip_prefix("//") {
                let first = text.trim_start_matches('/').chars().next();
                if first.is_some_and(|first| !is_java_space(first)) {
                    let start = at.saturating_add(u32::try_from(indent).unwrap_or(u32::MAX));
                    let message = "Put a space after `//`";
                    sheet.report(found, "WhitespaceAfter", start, message);
                }
            } else if line.starts_with("/*") {
                break;
            }
            at = at.saturating_add(u32::try_from(line.len()).unwrap_or(u32::MAX));
        }
    }
}

const fn is_java_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}
