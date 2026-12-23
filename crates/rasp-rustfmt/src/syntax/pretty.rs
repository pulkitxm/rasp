/*! Ported from `compiler/rustc_ast_pretty/src/pprust/state.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use std::borrow::Cow;

use crate::syntax::ast::token::{self as tk, IdentKind, Token, TokenKind};
use crate::syntax::ast::{AttrStyle, Path, PathSegment};
use crate::syntax::span::{Symbol, kw};

fn doc_comment_to_string(kind: tk::CommentKind, style: AttrStyle, data: Symbol) -> String {
    match (kind, style) {
        (tk::CommentKind::Line, AttrStyle::Outer) => format!("///{data}"),
        (tk::CommentKind::Line, AttrStyle::Inner) => format!("//!{data}"),
        (tk::CommentKind::Block, AttrStyle::Outer) => format!("/**{data}*/"),
        (tk::CommentKind::Block, AttrStyle::Inner) => format!("/*!{data}*/"),
    }
}

pub(crate) fn token_to_string(token: &Token) -> Cow<'static, str> {
    token_kind_to_string(&token.kind)
}

pub(crate) fn token_kind_to_string(token: &TokenKind) -> Cow<'static, str> {
    match *token {
        tk::Eq => "=".into(),
        tk::Lt => "<".into(),
        tk::Le => "<=".into(),
        tk::EqEq => "==".into(),
        tk::Ne => "!=".into(),
        tk::Ge => ">=".into(),
        tk::Gt => ">".into(),
        tk::Bang => "!".into(),
        tk::Tilde => "~".into(),
        tk::OrOr => "||".into(),
        tk::AndAnd => "&&".into(),
        tk::Plus => "+".into(),
        tk::Minus => "-".into(),
        tk::Star => "*".into(),
        tk::Slash => "/".into(),
        tk::Percent => "%".into(),
        tk::Caret => "^".into(),
        tk::And => "&".into(),
        tk::Or => "|".into(),
        tk::Shl => "<<".into(),
        tk::Shr => ">>".into(),
        tk::PlusEq => "+=".into(),
        tk::MinusEq => "-=".into(),
        tk::StarEq => "*=".into(),
        tk::SlashEq => "/=".into(),
        tk::PercentEq => "%=".into(),
        tk::CaretEq => "^=".into(),
        tk::AndEq => "&=".into(),
        tk::OrEq => "|=".into(),
        tk::ShlEq => "<<=".into(),
        tk::ShrEq => ">>=".into(),
        tk::At => "@".into(),
        tk::Dot => ".".into(),
        tk::DotDot => "..".into(),
        tk::DotDotDot => "...".into(),
        tk::DotDotEq => "..=".into(),
        tk::Comma => ",".into(),
        tk::Semi => ";".into(),
        tk::Colon => ":".into(),
        tk::PathSep => "::".into(),
        tk::RArrow => "->".into(),
        tk::LArrow => "<-".into(),
        tk::FatArrow => "=>".into(),
        tk::OpenParen => "(".into(),
        tk::CloseParen => ")".into(),
        tk::OpenBracket => "[".into(),
        tk::CloseBracket => "]".into(),
        tk::OpenBrace => "{".into(),
        tk::CloseBrace => "}".into(),
        tk::Pound => "#".into(),
        tk::Dollar => "$".into(),
        tk::Question => "?".into(),
        tk::Literal(lit) => lit.to_string().into(),
        tk::Ident(name, IdentKind::Normal) | tk::Lifetime(name, IdentKind::Normal) => {
            name.to_string().into()
        }
        tk::Ident(name, IdentKind::Raw) => format!("r#{name}").into(),
        tk::Lifetime(name, IdentKind::Raw) => {
            format!("'r#{}", name.as_str().trim_start_matches('\'')).into()
        }
        tk::DocComment(kind, style, data) => doc_comment_to_string(kind, style, data).into(),
        tk::Eof => "<eof>".into(),
    }
}

pub(crate) fn path_segment_to_string(segment: &PathSegment) -> String {
    segment.ident.to_string()
}

pub(crate) fn path_to_string(path: &Path) -> String {
    let mut text = String::new();
    for (index, segment) in path.segments.iter().enumerate() {
        if index > 0 {
            text.push_str("::");
        }
        if segment.ident.name != kw::PathRoot {
            text.push_str(&path_segment_to_string(segment));
        }
    }
    text
}
