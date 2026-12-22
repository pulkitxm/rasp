pub(crate) mod parser;
mod token_lexer;

use crate::syntax::ast::Crate;
use crate::syntax::ast::token;
use crate::syntax::parse::parser::Parser;
use crate::syntax::session::PResult;
use crate::syntax::span::{BytePos, Span};

pub(crate) fn parse_crate(source: &str) -> PResult<Crate> {
    let mut parser = Parser::new(token_lexer::lex_file(source)?);
    if parser.token == token::Eof {
        let end = BytePos::from_usize(source.len());
        parser.token.span = Span::new(end, end);
    }
    parser.parse_crate_mod()
}
