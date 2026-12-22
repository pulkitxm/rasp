use crate::analyzer::Env;
use crate::replacements::Replacements;
use crate::style::FormatStyle;
pub fn fix_integer_literal_separators(_env: &Env<'_>, _style: &FormatStyle) -> Replacements {
    Replacements::default()
}
pub fn fix_numeric_literal_case(_env: &Env<'_>, _style: &FormatStyle) -> Replacements {
    Replacements::default()
}
