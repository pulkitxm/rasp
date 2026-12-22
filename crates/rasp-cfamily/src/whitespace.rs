use crate::replacements::{Replacement, ReplacementError, Replacements};
use crate::style::FormatStyle;
use crate::token::Tok;
pub struct WhitespaceManager<'a, 's> {
    pub code: &'a str,
    pub style: &'s FormatStyle,
    pub use_crlf: bool,
}
impl<'a, 's> WhitespaceManager<'a, 's> {
    pub fn new(code: &'a str, style: &'s FormatStyle, use_crlf: bool) -> Self {
        Self {
            code,
            style,
            use_crlf,
        }
    }
    pub fn use_crlf(&self) -> bool {
        self.use_crlf
    }
    pub fn input_uses_crlf(_text: &str, default_to_crlf: bool) -> bool {
        default_to_crlf
    }
    pub fn replace_whitespace(
        &self,
        _tok: Tok<'a>,
        _newlines: u32,
        _spaces: u32,
        _start_of_token_column: u32,
        _aligned_to: Option<Tok<'a>>,
        _in_pp_directive: bool,
        _indented_from_column: u32,
    ) {
    }
    pub fn add_untouchable_token(&self, _tok: Tok<'a>, _in_pp_directive: bool) {}
    pub fn add_replacement(&self, _r: Replacement) -> Result<(), ReplacementError> {
        Ok(())
    }
    pub fn replace_whitespace_in_token(
        &self,
        _tok: Tok<'a>,
        _offset: u32,
        _replace_chars: u32,
        _previous_postfix: &str,
        _current_prefix: &str,
        _in_pp_directive: bool,
        _newlines: u32,
        _spaces: i32,
    ) {
    }
    pub fn generate_replacements(&self) -> Replacements {
        Replacements::default()
    }
}
