/*! Ported from `compiler/rustc_ast/src/attr/mod.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use thin_vec::{ThinVec, thin_vec};

use crate::syntax::ast::literal::is_valid_literal;
use crate::syntax::ast::token::{self, Delimiter, Token};
use crate::syntax::ast::tokenstream::{TokenStream, TokenStreamIter, TokenTree};
use crate::syntax::ast::{
    AttrArgs, AttrItem, AttrKind, Attribute, ExprKind, MetaItem, MetaItemInner, MetaItemKind,
    MetaItemLit, Path, PathSegment, Safety,
};
use crate::syntax::span::{Ident, Span, Symbol, sym};

impl Attribute {
    fn normal_item(&self) -> Option<&AttrItem> {
        match &self.kind {
            AttrKind::Normal(item) => Some(item),
            AttrKind::DocComment(..) => None,
        }
    }

    pub(crate) fn is_doc_comment(&self) -> bool {
        matches!(self.kind, AttrKind::DocComment(..))
    }

    pub(crate) fn is_documentation(&self) -> bool {
        self.is_doc_comment()
            || self.normal_item().is_some_and(|item| {
                item.name() == Some(sym::doc) && matches!(item.args, AttrArgs::Eq { .. })
            })
    }

    pub(crate) fn name(&self) -> Option<Symbol> {
        self.normal_item()?.name()
    }

    pub(crate) fn has_name(&self, name: Symbol) -> bool {
        self.name() == Some(name)
    }

    pub(crate) fn meta_item_list(&self) -> Option<ThinVec<MetaItemInner>> {
        self.normal_item()?.meta_item_list()
    }

    pub(crate) fn meta(&self) -> Option<MetaItem> {
        let item = self.normal_item()?;
        Some(MetaItem {
            unsafety: Safety::Default,
            path: item.path.clone(),
            kind: MetaItemKind::from_attr_args(&item.args)?,
            span: self.span,
        })
    }
}

impl AttrItem {
    pub(crate) fn name(&self) -> Option<Symbol> {
        match self.path.segments.as_slice() {
            [segment] => Some(segment.ident.name),
            _ => None,
        }
    }

    fn meta_item_list(&self) -> Option<ThinVec<MetaItemInner>> {
        match &self.args {
            AttrArgs::Delimited(args) if args.delim == Delimiter::Parenthesis => {
                MetaItemKind::list_from_tokens(&args.tokens)
            }
            AttrArgs::Delimited(_) | AttrArgs::Eq { .. } | AttrArgs::Empty => None,
        }
    }
}

impl MetaItemLit {
    pub(crate) fn new(lit: token::Lit, span: Span) -> Option<Self> {
        is_valid_literal(lit).then_some(Self { lit, span })
    }
}

impl MetaItem {
    pub(crate) fn ident(&self) -> Option<Ident> {
        match self.path.segments.as_slice() {
            [segment] => Some(segment.ident),
            _ => None,
        }
    }

    pub(crate) fn has_name(&self, name: Symbol) -> bool {
        self.ident().is_some_and(|ident| ident.name == name)
    }

    pub(crate) fn value_str(&self) -> Option<Symbol> {
        match &self.kind {
            MetaItemKind::NameValue(value) => value.lit.unescaped_str(),
            _ => None,
        }
    }

    fn from_tokens(iter: &mut TokenStreamIter<'_>) -> Option<Self> {
        let path = match iter.next()? {
            TokenTree::Token(first, _) => path_from_tokens(first, iter)?,
            TokenTree::Delimited(..) => return None,
        };
        let list_closing_paren_pos = iter.peek().map(|tree| tree.span().hi());
        let kind = MetaItemKind::from_tokens(iter)?;
        let hi = match &kind {
            MetaItemKind::NameValue(value) => value.span.hi(),
            MetaItemKind::List(..) => list_closing_paren_pos.unwrap_or_else(|| path.span.hi()),
            MetaItemKind::Word => path.span.hi(),
        };
        let span = path.span.with_hi(hi);
        Some(Self {
            unsafety: Safety::Default,
            path,
            kind,
            span,
        })
    }
}

fn next_is_path_separator(iter: &TokenStreamIter<'_>) -> bool {
    matches!(iter.peek(), Some(TokenTree::Token(token, _)) if token.kind == token::PathSep)
}

fn path_from_tokens(first: &Token, iter: &mut TokenStreamIter<'_>) -> Option<Path> {
    let mut segments = match first.kind {
        token::Ident(name, _) => {
            let ident = Ident::new(name, first.span);
            if !next_is_path_separator(iter) {
                return Some(Path::from_ident(ident));
            }
            _ = iter.next();
            thin_vec![PathSegment::from_ident(ident)]
        }
        token::PathSep => thin_vec![PathSegment::path_root(first.span)],
        _ => return None,
    };
    loop {
        let Some(TokenTree::Token(
            Token {
                kind: token::Ident(name, _),
                span,
            },
            _,
        )) = iter.next()
        else {
            return None;
        };
        segments.push(PathSegment::from_ident(Ident::new(*name, *span)));
        if !next_is_path_separator(iter) {
            return Some(Path {
                span: first.span.with_hi(span.hi()),
                segments,
            });
        }
        _ = iter.next();
    }
}

impl MetaItemKind {
    pub(crate) fn list_from_tokens(tokens: &TokenStream) -> Option<ThinVec<MetaItemInner>> {
        let mut iter = tokens.iter();
        let mut result = ThinVec::new();
        while iter.peek().is_some() {
            result.push(MetaItemInner::from_tokens(&mut iter)?);
            match iter.next() {
                None => {}
                Some(TokenTree::Token(token, _)) if token.kind == token::Comma => {}
                Some(_) => return None,
            }
        }
        Some(result)
    }

    fn from_tokens(iter: &mut TokenStreamIter<'_>) -> Option<Self> {
        match iter.peek() {
            Some(TokenTree::Delimited(_, _, Delimiter::Parenthesis, inner_tokens)) => {
                _ = iter.next();
                Self::list_from_tokens(inner_tokens).map(Self::List)
            }
            Some(TokenTree::Delimited(..)) => None,
            Some(TokenTree::Token(token, _)) if token.kind == token::Eq => {
                _ = iter.next();
                match iter.next()? {
                    TokenTree::Token(token, _) => {
                        MetaItemLit::new(token::Lit::from_token(token)?, token.span)
                            .map(Self::NameValue)
                    }
                    TokenTree::Delimited(..) => None,
                }
            }
            _ => Some(Self::Word),
        }
    }

    fn from_attr_args(args: &AttrArgs) -> Option<Self> {
        match args {
            AttrArgs::Empty => Some(Self::Word),
            AttrArgs::Delimited(args) if args.delim == Delimiter::Parenthesis => {
                Self::list_from_tokens(&args.tokens).map(Self::List)
            }
            AttrArgs::Delimited(..) => None,
            AttrArgs::Eq { expr, .. } => match expr.kind {
                ExprKind::Lit(lit) => MetaItemLit::new(lit, expr.span).map(Self::NameValue),
                _ => None,
            },
        }
    }
}

impl MetaItemInner {
    pub(crate) fn span(&self) -> Span {
        match self {
            Self::MetaItem(item) => item.span,
            Self::Lit(lit) => lit.span,
        }
    }

    pub(crate) fn meta_item(&self) -> Option<&MetaItem> {
        match self {
            Self::MetaItem(item) => Some(item),
            Self::Lit(_) => None,
        }
    }

    pub(crate) fn ident(&self) -> Option<Ident> {
        self.meta_item()?.ident()
    }

    fn from_tokens(iter: &mut TokenStreamIter<'_>) -> Option<Self> {
        if let Some(TokenTree::Token(token, _)) = iter.peek()
            && let Some(lit) =
                token::Lit::from_token(token).and_then(|lit| MetaItemLit::new(lit, token.span))
        {
            _ = iter.next();
            return Some(Self::Lit(lit));
        }
        MetaItem::from_tokens(iter).map(Self::MetaItem)
    }
}

pub(crate) fn contains_name(attrs: &[Attribute], name: Symbol) -> bool {
    attrs.iter().any(|attr| attr.has_name(name))
}
