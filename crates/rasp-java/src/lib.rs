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

pub use format::{MAX_WIDTH, WIDEST, format, format_once};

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
    pub import_order: Option<Style>,
    pub remove_unused_imports: bool,
    pub reflow_long_strings: bool,
    pub format_javadoc: bool,
    pub clean_up: bool,
    pub max_width: i32,
    pub wrap_import_comments: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            style: Style::Google,
            sort_imports: true,
            import_order: None,
            remove_unused_imports: true,
            reflow_long_strings: true,
            format_javadoc: true,
            clean_up: true,
            max_width: MAX_WIDTH,
            wrap_import_comments: true,
        }
    }
}
