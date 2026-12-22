use crate::style::{FormatStyle, LanguageKind};
pub fn llvm_style(language: LanguageKind) -> FormatStyle {
    FormatStyle {
        language,
        column_limit: 80,
        ..FormatStyle::default()
    }
}
pub fn predefined_style(_name: &str, language: LanguageKind) -> Option<FormatStyle> {
    Some(llvm_style(language))
}
pub fn expand_presets_brace_wrapping(_style: &mut FormatStyle) {}
pub fn expand_presets_space_before_parens(_style: &mut FormatStyle) {}
pub fn expand_presets_spaces_in_parens(_style: &mut FormatStyle) {}
