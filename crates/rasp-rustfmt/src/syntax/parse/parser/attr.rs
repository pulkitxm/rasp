/*! Ported from `compiler/rustc_parse/src/parser/attr.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::syntax::ast::token::{self, CommentKind};
use crate::syntax::ast::{
    AttrItem, AttrKind, AttrStyle, AttrVec, Attribute, MetaItem, MetaItemInner, MetaItemKind,
    MetaItemLit, Safety,
};
use crate::syntax::parse::parser::{Parser, PathStyle};
use crate::syntax::session::{Diag, PResult};
use crate::syntax::span::{Span, Symbol, kw};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InnerAttrPolicy {
    Permitted,
    Forbidden,
}

fn doc_comment(kind: CommentKind, style: AttrStyle, data: Symbol, span: Span) -> Attribute {
    Attribute {
        kind: AttrKind::DocComment(kind, data),
        style,
        span,
    }
}

impl Parser {
    pub(crate) fn parse_outer_attributes(&mut self) -> PResult<AttrVec> {
        let mut attrs = AttrVec::new();
        loop {
            if self.check(token::Pound) {
                attrs.push(self.parse_attribute(InnerAttrPolicy::Forbidden)?);
            } else if let token::DocComment(kind, style, data) = self.token.kind {
                if style != AttrStyle::Outer {
                    return Err(Diag::new(self.token.span, "expected outer doc comment"));
                }
                self.bump();
                attrs.push(doc_comment(kind, style, data, self.prev_token.span));
            } else {
                return Ok(attrs);
            }
        }
    }

    pub(crate) fn parse_attribute(&mut self, policy: InnerAttrPolicy) -> PResult<Attribute> {
        let lo = self.token.span;
        self.expect(token::Pound)?;
        let style = if self.eat(token::Bang) {
            AttrStyle::Inner
        } else {
            AttrStyle::Outer
        };
        self.expect(token::OpenBracket)?;
        let item = self.parse_attr_item()?;
        self.expect(token::CloseBracket)?;
        let span = lo.to(self.prev_token.span);
        if style == AttrStyle::Inner && policy == InnerAttrPolicy::Forbidden {
            return Err(Diag::new(
                span,
                "an inner attribute is not permitted in this context",
            ));
        }
        Ok(Attribute {
            kind: AttrKind::Normal(Box::new(item)),
            style,
            span,
        })
    }

    pub(crate) fn parse_attr_item(&mut self) -> PResult<AttrItem> {
        let lo = self.token.span;
        let is_unsafe = self.eat_keyword(kw::Unsafe);
        let unsafety = if is_unsafe {
            let unsafe_span = self.prev_token.span;
            self.expect(token::OpenParen)?;
            Safety::Unsafe(unsafe_span)
        } else {
            Safety::Default
        };
        let path = self.parse_path(PathStyle::Mod)?;
        let args = self.parse_attr_args()?;
        if is_unsafe {
            self.expect(token::CloseParen)?;
        }
        Ok(AttrItem {
            unsafety,
            path,
            args,
            span: lo.to(self.prev_token.span),
        })
    }

    pub(crate) fn parse_inner_attributes(&mut self) -> PResult<AttrVec> {
        let mut attrs = AttrVec::new();
        loop {
            if self.check(token::Pound) && self.look_ahead(1, |token| token.kind == token::Bang) {
                attrs.push(self.parse_attribute(InnerAttrPolicy::Permitted)?);
            } else if let token::DocComment(kind, AttrStyle::Inner, data) = self.token.kind {
                self.bump();
                attrs.push(doc_comment(
                    kind,
                    AttrStyle::Inner,
                    data,
                    self.prev_token.span,
                ));
            } else {
                return Ok(attrs);
            }
        }
    }

    fn parse_meta_item(&mut self) -> PResult<MetaItem> {
        let lo = self.token.span;
        let path = self.parse_path(PathStyle::Mod)?;
        let kind = self.parse_meta_item_kind()?;
        Ok(MetaItem {
            unsafety: Safety::Default,
            path,
            kind,
            span: lo.to(self.prev_token.span),
        })
    }

    fn parse_meta_item_kind(&mut self) -> PResult<MetaItemKind> {
        if self.eat(token::Eq) {
            match self.parse_opt_unsuffixed_meta_item_lit()? {
                Some(lit) => Ok(MetaItemKind::NameValue(lit)),
                None => self.expected("literal"),
            }
        } else if self.check(token::OpenParen) {
            let (list, _) = self.parse_paren_comma_seq(Self::parse_meta_item_inner)?;
            Ok(MetaItemKind::List(list))
        } else {
            Ok(MetaItemKind::Word)
        }
    }

    pub(crate) fn parse_meta_item_inner(&mut self) -> PResult<MetaItemInner> {
        match self.parse_opt_unsuffixed_meta_item_lit()? {
            Some(lit) => Ok(MetaItemInner::Lit(lit)),
            None => self.parse_meta_item().map(MetaItemInner::MetaItem),
        }
    }

    fn parse_opt_unsuffixed_meta_item_lit(&mut self) -> PResult<Option<MetaItemLit>> {
        let span = self.token.span;
        let Some(lit) = token::Lit::from_token(&self.token) else {
            return Ok(None);
        };
        match MetaItemLit::new(lit, span) {
            Some(meta_lit) if lit.suffix.is_none() => {
                self.bump();
                Ok(Some(meta_lit))
            }
            _ => Err(Diag::new(
                span,
                "invalid or suffixed literal in an attribute",
            )),
        }
    }
}
