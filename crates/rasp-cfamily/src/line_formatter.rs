use crate::indenter::ContinuationIndenter;
use crate::line::Line;
use crate::style::FormatStyle;
use crate::whitespace::WhitespaceManager;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormattingAttemptStatus {
    pub format_complete: bool,
    pub line: u32,
}
pub struct UnwrappedLineFormatter<'a, 's> {
    pub indenter: &'s ContinuationIndenter<'a, 's>,
    pub whitespaces: &'s WhitespaceManager<'a, 's>,
    pub style: &'s FormatStyle,
    pub code: &'a str,
}
impl<'a, 's> UnwrappedLineFormatter<'a, 's> {
    pub fn new(
        indenter: &'s ContinuationIndenter<'a, 's>,
        whitespaces: &'s WhitespaceManager<'a, 's>,
        style: &'s FormatStyle,
        code: &'a str,
    ) -> Self {
        Self {
            indenter,
            whitespaces,
            style,
            code,
        }
    }
    pub fn format(
        &mut self,
        _lines: &[Line<'a>],
        _dry_run: bool,
        _additional_indent: i32,
        _fix_bad_indentation: bool,
        _first_start_column: u32,
        _next_start_column: u32,
        _last_start_column: u32,
    ) -> u32 {
        0
    }
    pub fn status(&self) -> FormattingAttemptStatus {
        FormattingAttemptStatus {
            format_complete: true,
            line: 0,
        }
    }
}
