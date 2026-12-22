use super::sheet::{Marks, Sheet};
use crate::lint::Finding;
use crate::token::{Keyword, TokenKind};

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    for (_, token, marks) in sheet.tokens() {
        let text = sheet.file.token_text(token);
        let (rule, ends) = match token.kind {
            TokenKind::Operator if marks.has(Marks::BINARY) || marks.has(Marks::TERNARY) => {
                ("OperatorWrapNL", true)
            }
            TokenKind::Operator if text == "&" || text == "|" => ("OperatorWrapNL", true),
            TokenKind::Keyword(Keyword::InstanceOf) => ("OperatorWrapNL", true),
            TokenKind::DoubleColon => {
                if sheet.ends_line(token.end) {
                    let message = "Move `::` to the next line";
                    sheet.report(found, "SeparatorWrapMethodRef", token.start, message);
                }
                ("OperatorWrapNL", true)
            }
            TokenKind::Dot => ("SeparatorWrapDot", true),
            TokenKind::Arrow => ("OperatorWrapEOL", false),
            TokenKind::Comma => ("SeparatorWrapComma", false),
            TokenKind::Ellipsis => ("SeparatorWrapEllipsis", false),
            TokenKind::LeftBracket => ("SeparatorWrapArrayDeclarator", false),
            _ => continue,
        };
        let bad = if ends {
            sheet.ends_line(token.end)
        } else {
            sheet.file.is_first_on_line(token.start)
        };
        if bad {
            let place = if ends { "next" } else { "previous" };
            let message = format!("Move `{text}` to the {place} line");
            sheet.report(found, rule, token.start, &message);
        }
    }
}
