use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, marks) in sheet.tokens() {
        let skipped = marks.has(Marks::CAST) || marks.has(Marks::EMPTY_HEADER_PART);
        match token.kind {
            TokenKind::LeftParen => {
                if !skipped && sheet.space_after(token.end) {
                    let message = "Remove the space after `(`";
                    sheet.report(found, "ParenPad", token.start, message);
                }
                if follows_name(sheet, index) {
                    let message = if sheet.file.is_first_on_line(token.start) {
                        "Put `(` on the line of the name before it"
                    } else if sheet.space_before(token.start) {
                        "Remove the space before `(`"
                    } else {
                        continue;
                    };
                    sheet.report(found, "MethodParamPad", token.start, message);
                }
            }
            TokenKind::RightParen
                if !skipped
                    && sheet.space_before(token.start)
                    && !sheet.file.is_first_on_line(token.start) =>
            {
                let message = "Remove the space before `)`";
                sheet.report(found, "ParenPad", token.start, message);
            }
            TokenKind::LeftBrace
                if is_tight_body(sheet, index)
                    && !(marks.has(Marks::BLOCK) && sheet.has_comment_after(index)) =>
            {
                let message = "Put a space before the empty body";
                sheet.report(found, "WhitespaceBeforeEmptyBody", token.start, message);
            }
            _ => {}
        }
    }
}

fn is_tight_body(sheet: &Sheet<'_, '_>, index: usize) -> bool {
    let start = sheet.token(index).map_or(0, |token| token.start);
    sheet.is_empty_body(index)
        && sheet.touches_before(start)
        && !sheet.follows_comment(start)
        && sheet.has(index, Marks::BODY)
        && sheet.previous_kind(index) != TokenKind::RightBracket
}

pub(super) fn tight_bodies(sheet: &Sheet<'_, '_>) -> Vec<u32> {
    let bodies = sheet
        .tokens()
        .filter(|(index, ..)| is_tight_body(sheet, *index));
    bodies.map(|(_, token, _)| token.start).collect()
}

fn follows_name(sheet: &Sheet<'_, '_>, index: usize) -> bool {
    let Some(before) = index.checked_sub(1) else {
        return false;
    };
    if sheet.has(index, Marks::ANNOTATION_ARGUMENTS)
        || sheet.has(index, Marks::ANNOTATION_ELEMENT)
        || sheet.has(before, Marks::YIELD)
        || sheet.has(before, Marks::WHEN)
        || sheet.has(before, Marks::BINARY)
    {
        return false;
    }
    match sheet.kind(before) {
        TokenKind::Identifier | TokenKind::Keyword(Keyword::This | Keyword::Super) => true,
        TokenKind::Operator => sheet
            .token(before)
            .is_some_and(|token| matches!(sheet.file.token_text(token), ">" | ">>" | ">>>")),
        _ => false,
    }
}
