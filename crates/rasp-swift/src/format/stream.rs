use super::context::Context;
use super::token::Token;
use crate::syntax::Syntax;

pub fn token_stream<'a>(
    _context: &Context<'a>,
    _source: &'a str,
    _node: Syntax<'a>,
) -> Vec<Token<'a>> {
    todo!()
}
