/*! Ported from `src/tools/rustfmt/src/parse/macros/cfg_select.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::spanned::Spanned;
use crate::syntax::ast::token::{self, Token};
use crate::syntax::ast::tokenstream::TokenStream;
use crate::syntax::ast::{Expr, MetaItemInner};
use crate::syntax::parse::parser::Parser;
use crate::syntax::session::PResult;
use crate::syntax::span::{Span, kw};

pub(crate) enum CfgSelectFormatPredicate {
    Cfg(MetaItemInner),
    Wildcard(Span),
}

impl Spanned for CfgSelectFormatPredicate {
    fn span(&self) -> Span {
        match self {
            Self::Cfg(meta_item_inner) => meta_item_inner.span(),
            Self::Wildcard(span) => *span,
        }
    }
}

pub(crate) struct CfgSelectArm {
    pub(crate) predicate: CfgSelectFormatPredicate,
    pub(crate) arrow: Token,
    pub(crate) expr: Box<Expr>,
    pub(crate) trailing_comma: Option<Span>,
}

impl Spanned for CfgSelectArm {
    fn span(&self) -> Span {
        let end = self.trailing_comma.unwrap_or(self.expr.span);
        self.predicate.span().with_hi(end.hi())
    }
}

pub(crate) fn parse_cfg_select_arms(tokens: TokenStream) -> PResult<Vec<CfgSelectArm>> {
    let mut arms = Vec::new();
    let mut parser = Parser::new(tokens);
    while parser.token != token::Eof {
        let predicate = if parser.eat_keyword(kw::Underscore) {
            CfgSelectFormatPredicate::Wildcard(parser.prev_token.span)
        } else {
            CfgSelectFormatPredicate::Cfg(parser.parse_meta_item_inner()?)
        };
        parser.expect(token::FatArrow)?;
        let arrow = parser.prev_token;
        let expr = parser.parse_expr()?;
        let trailing_comma = parser.eat(token::Comma).then_some(parser.prev_token.span);
        arms.push(CfgSelectArm {
            predicate,
            arrow,
            expr,
            trailing_comma,
        });
    }
    Ok(arms)
}
