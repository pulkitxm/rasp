use crate::syntax::ast::{Expr, Ty, Visibility, token, tokenstream::TokenStream};
use crate::syntax::parse::parser::{FollowedByType, Parser};
use crate::syntax::session::PResult;
use crate::syntax::span::{Ident, kw};

type LazyStatic = (Visibility, Ident, Box<Ty>, Box<Expr>);

pub(crate) fn parse_lazy_static(tokens: TokenStream) -> PResult<Vec<LazyStatic>> {
    let mut result = Vec::new();
    let mut parser = Parser::new(tokens);
    while parser.token != token::Eof {
        let vis = parser.parse_visibility(FollowedByType::No)?;
        parser.eat_keyword(kw::Static);
        parser.eat_keyword(kw::Ref);
        let id = parser.parse_ident()?;
        parser.eat(token::Colon);
        let ty = parser.parse_ty()?;
        parser.eat(token::Eq);
        let expr = parser.parse_expr()?;
        parser.eat(token::Semi);
        result.push((vis, id, ty, expr));
    }
    Ok(result)
}
