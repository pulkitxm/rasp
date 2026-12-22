use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, marks) in sheet.tokens() {
        let next = sheet.kind(index + 1);
        let checked = match token.kind {
            TokenKind::Ellipsis | TokenKind::Keyword(Keyword::Case) => true,
            TokenKind::Comma => next != TokenKind::Semicolon,
            TokenKind::Semicolon => {
                !marks.has(Marks::EMPTY_STATEMENT)
                    && !matches!(next, TokenKind::Semicolon | TokenKind::RightParen)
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
