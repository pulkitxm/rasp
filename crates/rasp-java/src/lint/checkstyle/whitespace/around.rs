use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, Token, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, marks) in sheet.tokens() {
        if !is_checked(sheet, index, token, marks) {
            continue;
        }
        let missing = if sheet.touches_before(token.start) && !marks.has(Marks::FREE_BEFORE) {
            "before"
        } else if sheet.touches_after(token.end)
            && !marks.has(Marks::FREE_AFTER)
            && !may_touch_next(sheet, index, token)
        {
            "after"
        } else {
            continue;
        };
        let text = sheet.file.token_text(token);
        let message = format!("Put a space {missing} `{text}`");
        sheet.report(found, "WhitespaceAround", token.start, &message);
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn is_checked(sheet: &Sheet<'_, '_>, index: usize, token: Token, marks: Marks) -> bool {
    match token.kind {
        TokenKind::Assign | TokenKind::Arrow => true,
        TokenKind::Operator => match sheet.file.token_text(token) {
            "+" | "-" | "*" | "<" | ">" | ">>" | ">>>" => marks.has(Marks::BINARY),
            "?" => marks.has(Marks::TERNARY),
            ":" => marks.has(Marks::SPACED_COLON),
            "!" | "~" | "++" | "--" => false,
            _ => true,
        },
        TokenKind::Keyword(
            Keyword::Catch
            | Keyword::Do
            | Keyword::Else
            | Keyword::Finally
            | Keyword::For
            | Keyword::If
            | Keyword::Return
            | Keyword::Synchronized
            | Keyword::Try
            | Keyword::While
            | Keyword::Assert,
        ) => true,
        TokenKind::Keyword(Keyword::Switch) => !marks.has(Marks::NESTED_SWITCH),
        TokenKind::Identifier => marks.has(Marks::WHEN),
        TokenKind::LeftBrace => {
            !marks.has(Marks::ARRAY_BRACE)
                && !marks.has(Marks::CASE_BLOCK)
                && is_checked_body(sheet, index, marks)
        }
        TokenKind::RightBrace => {
            !marks.has(Marks::ARRAY_BRACE)
                && sheet
                    .partners
                    .find(index)
                    .is_some_and(|open| is_checked_body(sheet, *open, marks))
        }
        _ => false,
    }
}

fn may_touch_next(sheet: &Sheet<'_, '_>, index: usize, token: Token) -> bool {
    match token.kind {
        TokenKind::Keyword(Keyword::Return) => sheet.kind(index + 1) == TokenKind::Semicolon,
        TokenKind::RightBrace => sheet.touches_any(token.end, b");,."),
        _ => false,
    }
}

fn is_checked_body(sheet: &Sheet<'_, '_>, open: usize, marks: Marks) -> bool {
    !sheet.is_empty_body(open) || marks.has(Marks::EXACT_BLOCK) && sheet.has_comment_after(open)
}
