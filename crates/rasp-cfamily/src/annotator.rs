use crate::kinds::LangOpts;
use crate::line::{Line, ScopeType};
use crate::style::FormatStyle;
pub struct TokenAnnotator<'s> {
    pub(crate) style: &'s FormatStyle,
    pub(crate) is_cpp: bool,
    pub(crate) lang: LangOpts,
    pub(crate) scopes: Vec<ScopeType>,
    pub(crate) macro_body_scopes: Vec<ScopeType>,
}
impl<'s> TokenAnnotator<'s> {
    pub fn new(style: &'s FormatStyle) -> Self {
        Self {
            style,
            is_cpp: style.is_cpp(),
            lang: LangOpts::new(style),
            scopes: vec![],
            macro_body_scopes: vec![],
        }
    }
    pub fn annotate<'a>(&mut self, _line: Line<'a>) {}
    pub fn calculate_formatting_information<'a>(&self, _line: Line<'a>) {}
    pub fn set_comment_line_levels<'a>(&self, _lines: &[Line<'a>]) {}
}
