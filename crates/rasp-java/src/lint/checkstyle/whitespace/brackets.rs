use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::TokenKind;

const RULE: &str = "ArrayBracketNoWhitespace";

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, _) in sheet.tokens() {
        match token.kind {
            TokenKind::LeftBracket => {
                let annotated = index > 0 && sheet.has(index - 1, Marks::ANNOTATION_END);
                let before = if annotated {
                    !sheet.space_before(token.start)
                } else {
                    sheet.space_before(token.start)
                };
                if before || sheet.space_after(token.end) {
                    let message = "Fix the space around `[`";
                    sheet.report(found, RULE, token.start, message);
                }
            }
            TokenKind::RightBracket => {
                let after = if sheet.has(index, Marks::LATER_FIELD_END) {
                    false
                } else if must_touch(sheet, index + 1) {
                    sheet.space_after(token.end) && !sheet.breaks_between(index, index + 1)
                } else {
                    sheet.touches_after(token.end) && !sheet.breaks_between(index, index + 1)
                };
                if sheet.space_before(token.start) || after {
                    let message = "Fix the space around `]`";
                    sheet.report(found, RULE, token.start, message);
                }
            }
            _ => {}
        }
    }
}

fn must_touch(sheet: &Sheet<'_, '_>, next: usize) -> bool {
    let Some(token) = sheet.token(next) else {
        return true;
    };
    match token.kind {
        TokenKind::LeftBracket
        | TokenKind::RightBracket
        | TokenKind::RightParen
        | TokenKind::RightBrace
        | TokenKind::Dot
        | TokenKind::Comma
        | TokenKind::Semicolon
        | TokenKind::DoubleColon
        | TokenKind::Ellipsis => true,
        TokenKind::Operator if sheet.has(next, Marks::BINARY) => false,
        TokenKind::Operator => matches!(
            sheet.file.token_text(token),
            "++" | "--" | ">" | ">>" | ">>>"
        ),
        _ => false,
    }
}
