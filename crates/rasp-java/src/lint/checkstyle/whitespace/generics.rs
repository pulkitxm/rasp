use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, Token, TokenKind};

const RULE: &str = "GenericWhitespace";

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let mut depth = 0_usize;
    for (index, token, marks) in sheet.tokens() {
        if token.kind != TokenKind::Operator || marks.has(Marks::BINARY) {
            continue;
        }
        let text = sheet.file.token_text(token);
        if text == "<" {
            depth += 1;
            open(sheet, index, token, found);
        } else if text.bytes().all(|byte| byte == b'>') {
            depth = depth.saturating_sub(text.len());
            close(sheet, index, token, depth > 0, found);
        }
    }
}

fn follows_space(sheet: &Sheet<'_, '_>, at: u32) -> bool {
    let file = sheet.file;
    let is_wrapped =
        file.is_first_on_line(at) && at as usize != file.line_start(file.line_index(at)) + 1;
    sheet.space_before(at) && !is_wrapped
}

fn starts_type_parameters(sheet: &Sheet<'_, '_>, index: usize) -> bool {
    sheet.has(index, Marks::TYPE_PARAMETERS)
        || sheet.previous_kind(index) == TokenKind::Keyword(Keyword::New)
}

fn open(sheet: &Sheet<'_, '_>, index: usize, token: Token, found: &mut Vec<Finding>) {
    let before = if starts_type_parameters(sheet, index) {
        sheet.touches_before(token.start)
    } else {
        follows_space(sheet, token.start)
    };
    if before || sheet.space_after(token.end) {
        let message = "Fix the space around `<`";
        sheet.report(found, RULE, token.start, message);
    }
}

fn close(
    sheet: &Sheet<'_, '_>,
    index: usize,
    token: Token,
    nested: bool,
    found: &mut Vec<Finding>,
) {
    let message = "Fix the space around `>`";
    if follows_space(sheet, token.start) {
        sheet.report(found, RULE, token.start, message);
    }
    let bad = if must_touch_next(sheet, index, nested) {
        sheet.space_after(token.end)
    } else {
        sheet.touches_after(token.end) && !may_touch_next(sheet, index, token)
    };
    if bad {
        sheet.report(found, RULE, token.end - 1, message);
    }
}

fn must_touch_next(sheet: &Sheet<'_, '_>, index: usize, nested: bool) -> bool {
    let tight = sheet.has(index, Marks::TIGHT_ARGUMENTS);
    let Some(next) = sheet.token(index + 1) else {
        return false;
    };
    match next.kind {
        TokenKind::LeftParen => true,
        TokenKind::Comma | TokenKind::At => nested,
        TokenKind::LeftBracket => nested || tight,
        TokenKind::DoubleColon => tight,
        TokenKind::Identifier | TokenKind::Keyword(Keyword::New) => {
            sheet.has(index, Marks::EXPLICIT_ARGUMENTS)
        }
        TokenKind::Operator if nested => {
            let text = sheet.file.token_text(next);
            text.starts_with('>') || text == "&" && is_far(sheet, index, next)
        }
        _ => false,
    }
}

fn is_far(sheet: &Sheet<'_, '_>, index: usize, next: Token) -> bool {
    let file = sheet.file;
    sheet.token(index).is_some_and(|token| {
        next.start - token.end > 1 && file.line(token.start) == file.line(next.start)
    })
}

fn may_touch_next(sheet: &Sheet<'_, '_>, index: usize, token: Token) -> bool {
    let named = matches!(
        sheet.kind(index + 1),
        TokenKind::Identifier | TokenKind::Keyword(Keyword::New)
    );
    named && sheet.has(index, Marks::EXPLICIT_ARGUMENTS)
        || sheet.touches_any(token.end, b"()[.,;:>")
}
