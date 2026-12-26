use crate::ast::Ast;
use crate::options::{Options, TrailingCommas, Version};
use crate::token::TokenId;

#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    pub page_width: usize,
    pub indent: usize,
    pub is_3_7: bool,
    pub is_3_10_or_later: bool,
    pub is_3_13_or_later: bool,
    pub preserves_commas: bool,
}

impl Style {
    pub fn new(options: &Options, version: Version, page_width: Option<usize>) -> Self {
        Self {
            page_width: page_width.unwrap_or(options.page_width),
            indent: options.indent,
            is_3_7: version == Version::new(3, 7),
            is_3_10_or_later: version >= Version::new(3, 10),
            is_3_13_or_later: version >= Version::new(3, 13),
            preserves_commas: options.trailing_commas == TrailingCommas::Preserve,
        }
    }

    pub fn preserves_comma_before(&self, ast: &Ast, right_bracket: TokenId) -> bool {
        self.preserves_commas && ast.has_comma_before(right_bracket)
    }

    pub fn preserves_comma_after_enum_values(&self) -> bool {
        self.is_3_10_or_later && self.preserves_commas
    }

    pub fn uses_soft_overflow(&self) -> bool {
        self.is_3_13_or_later
    }

    pub fn pins_by_page_width_before_solving(&self) -> bool {
        self.is_3_13_or_later
    }
}
