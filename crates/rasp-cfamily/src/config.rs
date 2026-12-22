use crate::style::FormatStyle;
use std::path::Path;
pub fn style_for_file(_path: &Path, _code: &str) -> Result<FormatStyle, String> {
    Ok(FormatStyle::default())
}
pub fn is_ignored(_path: &Path) -> bool {
    false
}
