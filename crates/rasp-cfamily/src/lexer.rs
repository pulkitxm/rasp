use crate::style::FormatStyle;
use crate::token::{Arenas, FormatToken, Tok};
pub struct FormatTokenLexer<'a>(&'a Arenas<'a>);
impl<'a> FormatTokenLexer<'a> {
    pub fn new(arenas: &'a Arenas<'a>, _code: &'a str, _column: u32, _style: &FormatStyle) -> Self {
        Self(arenas)
    }
    pub fn lex(self) -> Vec<Tok<'a>> {
        vec![self.0.new_token()]
    }
}
pub fn is_clang_format_on(_comment: &str) -> bool {
    false
}
pub fn is_clang_format_off(_comment: &str) -> bool {
    false
}
pub fn switches_formatting(_tok: &FormatToken<'_>) -> bool {
    false
}
