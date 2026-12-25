/*! Ported from `compiler/rustc_parse/src/lib.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

pub(crate) mod parser;
mod token_lexer;

use crate::marks::Marks;
use crate::syntax::ast::Crate;
use crate::syntax::ast::token;
use crate::syntax::parse::parser::Parser;
use crate::syntax::session::PResult;
use crate::syntax::span::{BytePos, Span};

pub(crate) fn parse_crate(source: &str) -> PResult<Crate> {
    parse_file(source, false).map(|(krate, _)| krate)
}

pub(crate) fn marks(source: &str) -> Marks {
    parse_file(source, true).map_or_else(|_| Marks::default(), |(_, marks)| marks.of(source))
}

fn parse_file(source: &str, reads_macros: bool) -> PResult<(Crate, Marks)> {
    let mut parser = Parser::new(token_lexer::lex_file(source)?);
    parser.reads_macros = reads_macros;
    if parser.token == token::Eof {
        let end = BytePos::from_usize(source.len());
        parser.token.span = Span::new(end, end);
    }
    let krate = parser.parse_crate_mod()?;
    Ok((krate, parser.marks))
}
