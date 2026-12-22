use crate::line_formatter::FormattingAttemptStatus;
use crate::replacements::Replacements;
use crate::style::FormatStyle;
pub fn internal_reformat(
    _style: &FormatStyle,
    _code: &str,
    _first_start_column: u32,
    _next_start_column: u32,
    _last_start_column: u32,
    _file_name: &str,
    _status: Option<&mut FormattingAttemptStatus>,
) -> (Replacements, u32) {
    (Replacements::default(), 0)
}
pub fn is_likely_objc_header(_code: &str, _file_name: &str) -> bool {
    false
}
