//! oxc-markdown-parser is a CommonMark + GFM (and eventually MDX v3) parser
//! that produces a span-faithful, style-preserving typed AST, designed for building formatters.
//!
//! Parse behavior targets micromark (= CommonMark + GFM as GitHub renders it).
//! Style facts are first-class AST fields;
//! consumers slice the original source through spans instead of reading cooked values.

pub mod ast;
mod block;
mod diagnostic;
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
pub use parse::Parser;
pub use pos::{Segment, Span};
pub use syntax::{decode, escapes_next, unicode};
