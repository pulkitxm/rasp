use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (index, token, marks) in sheet.tokens() {
        let alone = index > 0 && sheet.breaks_between(index - 1, index);
        let text = sheet.file.token_text(token);
        let starts = || sheet.file.is_first_on_line(token.start);
        let ends = || sheet.is_last_on_line(token.end);
        let (rule, bad) = match token.kind {
            TokenKind::Operator
                if marks.has(Marks::BINARY)
                    || marks.has(Marks::TERNARY)
                    || matches!(text, "&" | "|") =>
            {
                (
                    "OperatorWrapNL",
                    !alone && breaks_before_operand(sheet, index),
                )
            }
            TokenKind::Keyword(Keyword::InstanceOf) => (
                "OperatorWrapNL",
                !alone
                    && (sheet.breaks_between(index, index + 1)
                        || breaks_in_pattern_type(sheet, index)),
            ),
            TokenKind::DoubleColon => {
                if !alone && breaks_before_name(sheet, index) {
                    let message = "Move `::` to the next line";
                    sheet.report(found, "OperatorWrapNL", token.start, message);
                }
                ("SeparatorWrapMethodRef", ends())
            }
            TokenKind::Dot => ("SeparatorWrapDot", ends()),
            TokenKind::Arrow => ("OperatorWrapEOL", alone),
            TokenKind::Comma => ("SeparatorWrapComma", starts()),
            TokenKind::Ellipsis => ("SeparatorWrapEllipsis", starts()),
            TokenKind::LeftBracket if !marks.has(Marks::INDEX) => {
                ("SeparatorWrapArrayDeclarator", starts())
            }
            _ => continue,
        };
        if bad {
            let place = if rule == "OperatorWrapNL" || ends() {
                "next"
            } else {
                "previous"
            };
            let message = format!("Move `{text}` to the {place} line");
            sheet.report(found, rule, token.start, &message);
        }
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn breaks_before_operand(sheet: &Sheet<'_, '_>, operator: usize) -> bool {
    let mut index = operator;
    loop {
        if sheet.breaks_between(index, index + 1) {
            return true;
        }
        index += 1;
        let Some(token) = sheet.token(index) else {
            return false;
        };
        let opens_operand = match token.kind {
            TokenKind::Operator => true,
            TokenKind::Keyword(Keyword::New | Keyword::Switch) => true,
            TokenKind::LeftParen => sheet.has(index, Marks::CAST),
            _ => false,
        };
        if !opens_operand {
            return false;
        }
    }
}

fn breaks_in_pattern_type(sheet: &Sheet<'_, '_>, operator: usize) -> bool {
    let mut is_split = false;
    let mut breaks = false;
    let mut depth = 0_usize;
    let mut before = TokenKind::Dot;
    for index in operator + 1.. {
        let Some(token) = sheet.token(index) else {
            return false;
        };
        is_split |= index > operator + 1 && sheet.breaks_between(index - 1, index);
        match token.kind {
            TokenKind::Operator => match sheet.file.token_text(token) {
                "<" => depth += 1,
                text if depth > 0 => depth = depth.saturating_sub(text.matches('>').count()),
                _ => return false,
            },
            TokenKind::Dot if depth == 0 => breaks = is_split,
            TokenKind::Identifier if depth == 0 && before != TokenKind::Dot => return breaks,
            TokenKind::LeftParen => return breaks,
            TokenKind::Identifier | TokenKind::LeftBracket | TokenKind::RightBracket => {}
            _ if depth > 0 => {}
            _ => return false,
        }
        before = token.kind;
    }
    false
}

fn breaks_before_name(sheet: &Sheet<'_, '_>, colons: usize) -> bool {
    let mut index = colons;
    while let Some(token) = sheet.token(index + 1) {
        if sheet.breaks_between(index, index + 1) {
            return true;
        }
        index += 1;
        let explicit = sheet.kind(colons + 1) == TokenKind::Operator;
        if !explicit || sheet.has(index, Marks::EXPLICIT_ARGUMENTS) {
            return explicit && sheet.breaks_between(index, index + 1);
        }
        if token.kind == TokenKind::Semicolon {
            return false;
        }
    }
    false
}
