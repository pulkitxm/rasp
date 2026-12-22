use crate::parser::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one independent formatting option"
)]
pub struct Style {
    pub indent: usize,
    pub binary_next_line: bool,
    pub case_indent: bool,
    pub space_redirects: bool,
    pub keep_padding: bool,
    pub func_next_line: bool,
    pub block_next_line: bool,
    pub minify: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    pub lang: Option<Lang>,
    pub simplify: bool,
    pub style: Style,
}
