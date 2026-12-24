//! oxc-markdown-parser is a CommonMark + GFM (and eventually MDX v3) parser
//! that produces a span-faithful, style-preserving typed AST, designed for building formatters.
//!
//! Parse behavior targets micromark (= CommonMark + GFM as GitHub renders it).
//! Style facts are first-class AST fields;
//! consumers slice the original source through spans instead of reading cooked values.

pub mod ast;
mod block;
mod diagnostic;
#[cfg(test)]
mod differential;
mod inline;
mod options;
mod parse;
mod pos;
mod syntax;

pub use block::lexical;

/// The delimiter-run rules a printer needs: flanking and pairing, the parser's own.
pub mod attention {
    pub use crate::parser::inline::emphasis::{Pair, Run, classify, pairs};
}
pub use options::Constructs;
pub use parse::{Parser, ParserReturn};
pub use pos::{Segment, Span};
pub use syntax::{decode, escapes_next, unicode};

#[cfg(all(test, target_pointer_width = "64"))]
mod size_asserts {
    use crate::parser::ast;

    #[test]
    fn sizes() {
        // Both content enums:
        // tag + arena Box (or an inline Copy payload of at most the same footprint).
        assert_eq!(size_of::<ast::Block>(), 16);
        assert_eq!(size_of::<ast::Inline>(), 16);
        // The hottest inline node stays inline in the enum.
        assert_eq!(size_of::<ast::Text>(), 12);
    }
}
