/*! Ported from `src/tools/rustfmt/src/parse/macros/mod.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

pub(crate) mod cfg_select;
pub(crate) mod lazy_static;

use crate::macros::MacroArg;
use crate::syntax::ast::token::{self, Delimiter, Token, TokenKind};
use crate::syntax::ast::tokenstream::TokenStream;
use crate::syntax::ast::{self};
use crate::syntax::parse::parser::{AllowConstBlockItems, Parser};
use crate::syntax::session::PResult;
use crate::syntax::span::{Ident, kw};

fn may_begin_expr(token: &Token) -> bool {
    (token.can_begin_expr() || token.is_keyword(kw::Underscore)) && !token.is_keyword(kw::Let)
}

fn may_begin_item(token: &Token) -> bool {
    !matches!(
        token.kind,
        token::Eof | token::CloseParen | token::CloseBrace | token::CloseBracket
    )
}

fn try_parse<T>(
    parser: &mut Parser,
    may_begin: impl Fn(&Token) -> bool,
    parse: impl Fn(&mut Parser) -> PResult<T>,
) -> Option<T> {
    if !may_begin(&parser.token) && !matches!(parser.token.kind, TokenKind::DocComment(..)) {
        return None;
    }
    let mut attempt = parser.clone();
    let parsed = parse(&mut attempt).ok()?;
    *parser = attempt;
    Some(parsed)
}

fn parse_macro_arg(parser: &mut Parser) -> Option<MacroArg> {
    if let Some(expr) = try_parse(parser, may_begin_expr, Parser::parse_expr) {
        return Some(MacroArg::Expr(expr));
    }
    if let Some(ty) = try_parse(parser, Token::can_begin_type, Parser::parse_ty) {
        return Some(MacroArg::Ty(ty));
    }
    if let Some(pat) = try_parse(
        parser,
        |token| token.can_begin_pattern(false),
        Parser::parse_pat_no_top_alt,
    ) {
        return Some(MacroArg::Pat(Box::new(pat)));
    }
    try_parse(parser, may_begin_item, |parser| {
        parser.parse_item(AllowConstBlockItems::Yes)
    })?
    .map(MacroArg::Item)
}

pub(crate) struct ParsedMacroArgs {
    pub(crate) vec_with_semi: bool,
    pub(crate) trailing_comma: bool,
    pub(crate) args: Vec<MacroArg>,
}

fn check_keyword(parser: &mut Parser) -> Option<MacroArg> {
    if !parser.token.is_reserved_ident()
        || !parser.look_ahead(1, |t| *t == token::Eof || *t == token::Comma)
    {
        return None;
    }
    let (keyword, _) = parser.token.ident()?;
    parser.bump();
    Some(MacroArg::Keyword(
        Ident::with_dummy_span(keyword.name),
        parser.prev_token.span,
    ))
}

pub(crate) fn parse_macro_args(
    tokens: TokenStream,
    style: Delimiter,
    forced_bracket: bool,
) -> Option<ParsedMacroArgs> {
    let mut parsed = ParsedMacroArgs {
        vec_with_semi: false,
        trailing_comma: false,
        args: Vec::new(),
    };
    if style == Delimiter::Brace {
        return Some(parsed);
    }

    let mut parser = Parser::new(tokens);
    loop {
        let arg = check_keyword(&mut parser).or_else(|| parse_macro_arg(&mut parser))?;
        let is_item = arg.is_item();
        parsed.args.push(arg);

        match parser.token.kind {
            token::Eof => break,
            token::Comma => {}
            token::Semi if forced_bracket => {
                parser.bump();
                if parser.token == token::Eof {
                    return None;
                }
                parsed.args.push(parse_macro_arg(&mut parser)?);
                parser.bump();
                if parser.token == token::Eof && parsed.args.len() == 2 {
                    parsed.vec_with_semi = true;
                    break;
                }
                return None;
            }
            _ if is_item && parser.token != token::Semi => continue,
            _ => return None,
        }

        parser.bump();

        if parser.token == token::Eof {
            parsed.trailing_comma = true;
            break;
        }
    }
    Some(parsed)
}

pub(crate) fn parse_expr(tokens: TokenStream) -> Option<Box<ast::Expr>> {
    Parser::new(tokens).parse_expr().ok()
}
