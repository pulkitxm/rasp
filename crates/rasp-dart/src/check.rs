use crate::{Error, Result};

const fn is_ignored(c: char) -> bool {
    matches!(
        c,
        ',' | '['
            | ']'
            | '{'
            | '}'
            | ';'
            | '\t'..='\r'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

pub(crate) fn same_code(before: &str, after: &str) -> Result<()> {
    let before = before.chars().filter(|&c| !is_ignored(c));
    let after = after.chars().filter(|&c| !is_ignored(c));
    if before.eq(after) {
        Ok(())
    } else {
        Err(Error::Unexpected(
            "formatting would change more than whitespace".into(),
        ))
    }
}
