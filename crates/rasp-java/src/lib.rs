pub mod ast;
mod check;
mod cleanup;
mod comments;
mod docrefs;
mod edit;
mod format;
mod imports;
mod input;
pub mod javadoc;
mod layout;
pub mod lexer;
pub mod lint;
mod literal;
mod modifiers;
mod number;
mod output;
pub mod parser;
mod ranges;
mod text;
pub mod token;
mod unused;
mod visit;
mod wrap;

pub use format::{format, format_once};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Google,
    Aosp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub style: Style,
    pub sort_imports: bool,
    pub import_style: Option<Style>,
    pub remove_unused_imports: bool,
    pub reflow_long_strings: bool,
    pub format_javadoc: bool,
    pub wrap_import_comments: bool,
    pub cleanup: bool,
    pub max_width: i32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            style: Style::Google,
            sort_imports: true,
            import_style: None,
            remove_unused_imports: true,
            reflow_long_strings: true,
            format_javadoc: true,
            wrap_import_comments: true,
            cleanup: true,
            max_width: format::MAX_WIDTH,
        }
    }
}
