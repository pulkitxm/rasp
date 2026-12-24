use super::sheet::Sheet;
use crate::lint::Finding;
use crate::token::TokenKind;

pub(super) fn check(sheet: &Sheet<'_, '_>, found: &mut Vec<Finding>) {
    let mut report = |at: u32| {
        let message = "Use one space here";
        sheet.report(found, "SingleSpaceSeparator", at, message);
    };
    for (_, token, _) in sheet.tokens() {
        if sheet.has_wide_gap_before(token.start) {
            report(token.start);
        }
        if token.kind == TokenKind::TextBlock
            && let Some(close) = token.end.checked_sub(3)
            && sheet.has_wide_gap_before(close)
        {
            report(close);
        }
    }
}
