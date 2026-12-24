use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::TokenKind;

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, marks) in sheet.tokens() {
        let rule = match token.kind {
            TokenKind::Comma
            | TokenKind::Semicolon
            | TokenKind::Dot
            | TokenKind::DoubleColon
            | TokenKind::Ellipsis => "NoWhitespaceBefore",
            TokenKind::Operator if marks.has(Marks::POSTFIX) || marks.has(Marks::LABEL_COLON) => {
                "NoWhitespaceBefore"
            }
            TokenKind::Operator if marks.has(Marks::CASE_END) => {
                "NoWhitespaceBeforeCaseDefaultColon"
            }
            _ => continue,
        };
        if token.kind == TokenKind::Semicolon
            && (marks.has(Marks::EMPTY_STATEMENT) || is_empty_for_part(sheet, index))
        {
            continue;
        }
        if token.kind == TokenKind::Ellipsis
            && (marks.has(Marks::ANNOTATED_ELLIPSIS)
                || index > 0 && sheet.has(index - 1, Marks::ANNOTATION_END))
        {
            continue;
        }
        let first = sheet.file.is_first_on_line(token.start);
        if sheet.space_before(token.start) && !first || marks.has(Marks::FAR_COLON) {
            let text = sheet.file.token_text(token);
            let message = format!("Remove the space before `{text}`");
            sheet.report(found, rule, token.start, &message);
        }
    }
}

fn is_empty_for_part(sheet: &Sheet<'_, '_>, index: usize) -> bool {
    match sheet.previous_kind(index) {
        TokenKind::LeftParen => true,
        TokenKind::Semicolon => sheet.has(index - 1, Marks::FOR_INIT_END),
        _ => false,
    }
}
