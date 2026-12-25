/*! Ported from `compiler/rustc_parse/src/parser/mod.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

pub(crate) mod attr;
mod expr;
mod function;
mod generics;
mod item;
mod pat;
mod path;
mod stmt;
mod ty;

use crate::count::Count;
use std::mem;

use thin_vec::ThinVec;

pub(crate) use self::path::PathStyle;
use crate::bug;
use crate::marks::Marks;
use crate::syntax::ast::token::{self, IdentKind, Token, TokenKind};
use crate::syntax::ast::tokenstream::{Spacing, TokenCursor, TokenStream, TokenTree};
use crate::syntax::ast::{
    AnonConst, AttrArgs, ByRef, Const, CoroutineKind, CoroutineMarker, DelimArgs, Expr, ExprKind,
    Extern, ImplRestriction, MutRestriction, Mutability, RestrictionKind, Safety, StrLit,
    Visibility, VisibilityKind,
};
use crate::syntax::pretty::token_to_string;
use crate::syntax::session::{Diag, Edition, PResult, current_edition};
use crate::syntax::span::{BytePos, Ident, Span, Symbol, kw};

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Restrictions: u8 {
        const STMT_EXPR         = 1 << 0;
        const NO_STRUCT_LITERAL = 1 << 1;
        const CONST_EXPR        = 1 << 2;
        const ALLOW_LET         = 1 << 3;
        const IN_IF_GUARD       = 1 << 4;
        const IS_PAT            = 1 << 5;
        const IN_LET            = 1 << 6;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AllowConstBlockItems {
    Yes,
    No,
    DoesNotMatter,
}

#[derive(Clone)]
pub(crate) struct Parser {
    pub(crate) token: Token,
    token_spacing: Spacing,
    pub(crate) prev_token: Token,
    restrictions: Restrictions,
    token_cursor: TokenCursor,
    links: usize,
    pub(super) marks: Marks,
    pub(super) reads_macros: bool,
}

#[derive(Clone, Copy, Debug)]
struct SeqSep {
    sep: Option<TokenKind>,
    trailing_sep_allowed: bool,
}

impl SeqSep {
    fn trailing_allowed(sep: TokenKind) -> Self {
        Self {
            sep: Some(sep),
            trailing_sep_allowed: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FollowedByType {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trailing {
    No,
    Yes,
}

pub(crate) fn token_descr(token: &Token) -> String {
    let text = token_to_string(token);
    let kind = match token.kind {
        _ if token.is_reserved_ident() => "keyword ",
        token::DocComment(..) => "doc comment ",
        _ => "",
    };
    format!("{kind}`{text}`")
}

const MAX_LINKS: usize = 1 << 14;

impl Parser {
    fn with_own_links<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let outer = mem::take(&mut self.links);
        let result = run(self);
        self.links = self.links.max(outer);
        result
    }

    fn link(&mut self) -> PResult<()> {
        self.links = self.links.plus(1);
        if self.links > MAX_LINKS {
            bug::refuse_nesting();
            return Err(Diag::new(self.token.span, "nested too deeply"));
        }
        Ok(())
    }

    fn descend(&self) -> PResult<()> {
        if bug::enter() {
            Ok(())
        } else {
            Err(Diag::new(self.token.span, "nested too deeply"))
        }
    }

    pub(crate) fn new(stream: TokenStream) -> Self {
        let mut parser = Self {
            token: Token::dummy(),
            token_spacing: Spacing::Alone,
            prev_token: Token::dummy(),
            restrictions: Restrictions::empty(),
            token_cursor: TokenCursor::new(stream),
            links: 0,
            marks: Marks::default(),
            reads_macros: false,
        };
        parser.bump();
        parser
    }

    fn unexpected<T>(&self) -> PResult<T> {
        let found = token_descr(&self.token);
        Err(Diag::new(
            self.token.span,
            format!("unexpected token: {found}"),
        ))
    }

    fn expected<T>(&self, expected: &str) -> PResult<T> {
        let found = token_descr(&self.token);
        Err(Diag::new(
            self.token.span,
            format!("expected {expected}, found {found}"),
        ))
    }

    pub(crate) fn expect(&mut self, kind: TokenKind) -> PResult<()> {
        if self.eat(kind) {
            Ok(())
        } else {
            let expected = token_to_string(&Token::new(kind, self.token.span));
            self.expected(&format!("`{expected}`"))
        }
    }

    fn expect_one_of(&mut self, edible: &[TokenKind], inedible: &[TokenKind]) -> PResult<()> {
        if edible.contains(&self.token.kind) {
            self.bump();
            Ok(())
        } else if inedible.contains(&self.token.kind) {
            Ok(())
        } else {
            let names: Vec<_> = edible
                .iter()
                .chain(inedible)
                .map(|kind| format!("`{}`", token_to_string(&Token::new(*kind, self.token.span))))
                .collect();
            self.expected(&names.join(" or "))
        }
    }

    pub(crate) fn parse_ident(&mut self) -> PResult<Ident> {
        match self.token.ident() {
            Some((ident, kind)) if kind == IdentKind::Raw || !ident.is_reserved() => {
                self.bump();
                Ok(ident)
            }
            _ => self.expected("identifier"),
        }
    }

    pub(crate) fn check(&self, kind: TokenKind) -> bool {
        self.token.kind == kind
    }

    pub(crate) fn eat(&mut self, kind: TokenKind) -> bool {
        let is_present = self.check(kind);
        if is_present {
            self.bump();
        }
        is_present
    }

    fn check_keyword(&self, keyword: Symbol) -> bool {
        self.token.is_keyword(keyword)
    }

    pub(crate) fn eat_keyword(&mut self, keyword: Symbol) -> bool {
        let is_present = self.check_keyword(keyword);
        if is_present {
            self.bump();
        }
        is_present
    }

    fn expect_keyword(&mut self, keyword: Symbol) -> PResult<()> {
        if self.eat_keyword(keyword) {
            Ok(())
        } else {
            self.expected(&format!("`{keyword}`"))
        }
    }

    fn is_kw_followed_by_ident(&self, keyword: Symbol) -> bool {
        self.token.is_keyword(keyword) && self.look_ahead(1, Token::is_non_reserved_ident)
    }

    fn check_const_arg(&self) -> bool {
        self.token.can_begin_const_arg()
            || (self.token.is_keyword(kw::Const)
                && self.look_ahead(1, |token| token.kind == token::OpenBrace))
    }

    fn check_const_closure(&self) -> bool {
        self.token.is_keyword(kw::Const)
            && self.look_ahead(1, |token| {
                matches!(
                    token.kind,
                    token::Ident(kw::Move | kw::Use | kw::Static, IdentKind::Normal)
                        | token::OrOr
                        | token::Or
                )
            })
    }

    fn check_inline_const(&self, dist: usize) -> bool {
        self.is_keyword_ahead(dist, &[kw::Const])
            && self.look_ahead(dist.plus(1), |token| token.kind == token::OpenBrace)
    }

    fn check_plus(&self) -> bool {
        self.token.is_like_plus()
    }

    fn break_and_eat(&mut self, kind: TokenKind) -> bool {
        if self.eat(kind) {
            return true;
        }
        match self.token.kind.break_two_token_op(1) {
            Some((first, second)) if first == kind => {
                let middle = self.token.span.lo() + BytePos(1);
                self.marks.split(middle.to_usize());
                let first_span = self.token.span.with_hi(middle);
                let second_span = self.token.span.with_lo(middle);
                self.token = Token::new(first, first_span);
                self.bump_with(Token::new(second, second_span), self.token_spacing);
                true
            }
            _ => false,
        }
    }

    fn eat_plus(&mut self) -> bool {
        self.break_and_eat(token::Plus)
    }

    fn mark_trailing_plus(&mut self) {
        if self.prev_token == token::Plus {
            let at = self.prev_token.span.lo();
            self.marks.optional(at.to_usize());
        }
    }

    fn mark_single(&mut self, open: Span, length: usize) {
        if length == 1 {
            self.marks.single(open.lo().to_usize());
        }
    }

    fn expect_and(&mut self) -> PResult<()> {
        if self.break_and_eat(token::And) {
            Ok(())
        } else {
            self.expected("`&`")
        }
    }

    fn expect_or(&mut self) -> PResult<()> {
        if self.break_and_eat(token::Or) {
            Ok(())
        } else {
            self.expected("`|`")
        }
    }

    fn eat_lt(&mut self) -> bool {
        self.break_and_eat(token::Lt)
    }

    fn expect_lt(&mut self) -> PResult<()> {
        if self.eat_lt() {
            Ok(())
        } else {
            self.expected("`<`")
        }
    }

    fn expect_gt(&mut self) -> PResult<()> {
        if self.break_and_eat(token::Gt) {
            Ok(())
        } else {
            self.expected("`>`")
        }
    }

    fn parse_seq_to_before_tokens<T>(
        &mut self,
        closes: &[TokenKind],
        sep: SeqSep,
        mut f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        let mut items = ThinVec::new();
        while !closes.contains(&self.token.kind) && !self.token.kind.is_close_delim_or_eof() {
            if let Some(sep) = sep.sep
                && !items.is_empty()
            {
                self.expect(sep)?;
            }
            if sep.trailing_sep_allowed && closes.contains(&self.token.kind) {
                return Ok((items, Trailing::Yes));
            }
            items.push(f(self)?);
        }
        Ok((items, Trailing::No))
    }

    fn parse_seq_to_before_end<T>(
        &mut self,
        close: TokenKind,
        sep: SeqSep,
        f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        self.parse_seq_to_before_tokens(&[close], sep, f)
    }

    fn parse_seq_to_end<T>(
        &mut self,
        close: TokenKind,
        sep: SeqSep,
        f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        let result = self.parse_seq_to_before_end(close, sep, f)?;
        self.expect(close)?;
        Ok(result)
    }

    fn parse_unspanned_seq<T>(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        sep: SeqSep,
        f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        self.expect(open)?;
        self.parse_seq_to_end(close, sep, f)
    }

    fn parse_delim_comma_seq<T>(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        self.parse_unspanned_seq(open, close, SeqSep::trailing_allowed(token::Comma), f)
    }

    fn parse_paren_comma_seq<T>(
        &mut self,
        f: impl FnMut(&mut Self) -> PResult<T>,
    ) -> PResult<(ThinVec<T>, Trailing)> {
        self.parse_delim_comma_seq(token::OpenParen, token::CloseParen, f)
    }

    fn bump_with(&mut self, next: Token, next_spacing: Spacing) {
        self.prev_token = mem::replace(&mut self.token, next);
        self.token_spacing = next_spacing;
    }

    pub(crate) fn bump(&mut self) {
        let (mut next, spacing) = self.token_cursor.next_and_bump();
        if next.span.is_dummy() {
            next.span = self.token.span;
        }
        self.bump_with(next, spacing);
    }

    pub(crate) fn look_ahead<R>(&self, dist: usize, looker: impl FnOnce(&Token) -> R) -> R {
        if dist == 0 {
            return looker(&self.token);
        }
        if dist == 1 {
            match self.token_cursor.look_ahead(1) {
                Some(TokenTree::Token(token, _)) => return looker(token),
                Some(TokenTree::Delimited(span, _, delim, _)) => {
                    return looker(&Token::new(delim.as_open_token_kind(), span.open));
                }
                None => {
                    if let Some((delim, span)) = self.token_cursor.parent_delim_and_span() {
                        return looker(&Token::new(delim.as_close_token_kind(), span.close));
                    }
                }
            }
        }
        let mut cursor = self.token_cursor.clone();
        let mut token = Token::dummy();
        for _ in 0..dist {
            token = cursor.next_and_bump().0;
        }
        looker(&token)
    }

    fn tree_look_ahead<R>(&self, dist: usize, looker: impl FnOnce(&TokenTree) -> R) -> Option<R> {
        self.token_cursor.look_ahead(dist).map(looker)
    }

    fn is_keyword_ahead(&self, dist: usize, keywords: &[Symbol]) -> bool {
        self.look_ahead(dist, |token| {
            keywords.iter().any(|keyword| token.is_keyword(*keyword))
        })
    }

    fn parse_coroutine_marker(&mut self) -> Option<CoroutineMarker> {
        let span = self.token.span;
        let has_gen = current_edition() >= Edition::Edition2024;
        let (kind, span) = if self.eat_keyword(kw::Async) {
            if has_gen && self.eat_keyword(kw::Gen) {
                (CoroutineKind::AsyncGen, span.to(self.prev_token.span))
            } else {
                (CoroutineKind::Async, span)
            }
        } else if has_gen && self.eat_keyword(kw::Gen) {
            (CoroutineKind::Gen, span)
        } else {
            return None;
        };
        Some(CoroutineMarker { kind, span })
    }

    fn parse_safety(&mut self) -> Safety {
        if self.eat_keyword(kw::Unsafe) {
            Safety::Unsafe(self.prev_token.span)
        } else if self.eat_keyword(kw::Safe) {
            Safety::Safe(self.prev_token.span)
        } else {
            Safety::Default
        }
    }

    fn parse_constness(&mut self) -> Const {
        if self.check_const_closure() {
            Const::No
        } else {
            self.parse_const_not_before_block()
        }
    }

    fn parse_closure_constness(&mut self) -> Const {
        if self.check_const_closure() {
            self.parse_const_not_before_block()
        } else {
            Const::No
        }
    }

    fn parse_const_not_before_block(&mut self) -> Const {
        if !self.look_ahead(1, |token| token.kind == token::OpenBrace)
            && self.eat_keyword(kw::Const)
        {
            Const::Yes(self.prev_token.span)
        } else {
            Const::No
        }
    }

    fn parse_const_block(&mut self, span: Span) -> PResult<Box<Expr>> {
        self.expect_keyword(kw::Const)?;
        let (attrs, block) = self.parse_inner_attrs_and_block()?;
        let block_span = block.span;
        let value = Self::mk_expr(block_span, ExprKind::Block(block, None));
        let kind = ExprKind::ConstBlock(AnonConst { value });
        Ok(Self::mk_expr_with_attrs(span.to(block_span), kind, attrs))
    }

    fn parse_mutability(&mut self) -> Mutability {
        if self.eat_keyword(kw::Mut) {
            Mutability::Mut
        } else {
            Mutability::Not
        }
    }

    fn parse_byref(&mut self) -> ByRef {
        if self.eat_keyword(kw::Ref) {
            let (pinnedness, mutability) = self.parse_pin_and_mut();
            ByRef::Yes(pinnedness, mutability)
        } else {
            ByRef::No
        }
    }

    fn parse_mut_or_const(&mut self) -> Option<Mutability> {
        if self.eat_keyword(kw::Mut) {
            Some(Mutability::Mut)
        } else if self.eat_keyword(kw::Const) {
            Some(Mutability::Not)
        } else {
            None
        }
    }

    fn parse_field_name(&mut self) -> PResult<Ident> {
        if let token::Literal(token::Lit {
            kind: token::Integer,
            symbol,
            suffix,
        }) = self.token.kind
        {
            if suffix.is_some() {
                return Err(Diag::new(
                    self.token.span,
                    "suffixes on a tuple index are invalid",
                ));
            }
            self.bump();
            Ok(Ident::new(symbol, self.prev_token.span))
        } else {
            self.parse_ident()
        }
    }

    fn parse_delim_args(&mut self) -> PResult<Box<DelimArgs>> {
        match self.parse_opt_delim_args()? {
            Some(args) => Ok(Box::new(args)),
            None => self.expected("one of `(`, `[`, or `{`"),
        }
    }

    fn parse_attr_args(&mut self) -> PResult<AttrArgs> {
        if let Some(args) = self.parse_opt_delim_args()? {
            Ok(AttrArgs::Delimited(args))
        } else if self.eat(token::Eq) {
            let eq_span = self.prev_token.span;
            let expr = self.parse_expr()?;
            Ok(AttrArgs::Eq { eq_span, expr })
        } else {
            Ok(AttrArgs::Empty)
        }
    }

    fn parse_opt_delim_args(&mut self) -> PResult<Option<DelimArgs>> {
        if self.token.kind.open_delim().is_none() {
            return Ok(None);
        }
        match self.parse_token_tree()? {
            TokenTree::Delimited(dspan, _, delim, tokens) => Ok(Some(DelimArgs {
                dspan,
                delim,
                tokens,
            })),
            TokenTree::Token(..) => self.unexpected(),
        }
    }

    fn marks_of_arguments(tokens: TokenStream) -> Option<Marks> {
        let mut parser = Self::new(tokens);
        parser.reads_macros = true;
        while parser.token != token::Eof {
            parser.parse_expr().ok()?;
            if !parser.eat(token::Comma) && !parser.eat(token::Semi) && parser.token != token::Eof {
                return None;
            }
        }
        Some(parser.marks)
    }

    pub(crate) fn parse_token_tree(&mut self) -> PResult<TokenTree> {
        if self.token.kind.open_delim().is_some()
            && let Some(tree) = self.token_cursor.clone_enclosing_delim()
        {
            let start = self.token.span.lo();
            self.token_cursor.bump_to_end();
            self.bump();
            self.bump();
            let end = self.prev_token.span.hi();
            if self.reads_macros
                && let TokenTree::Delimited(.., tokens) = &tree
            {
                if let Some(marks) = Self::marks_of_arguments(tokens.clone()) {
                    self.marks.extend(marks);
                } else {
                    self.marks.tokens_of_macro(start.to_usize()..end.to_usize());
                }
            }
            Ok(tree)
        } else if self.token.kind.is_close_delim_or_eof() {
            self.unexpected()
        } else {
            let spacing = self.token_spacing;
            self.bump();
            Ok(TokenTree::Token(self.prev_token, spacing))
        }
    }

    fn with_res<T>(&mut self, restrictions: Restrictions, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = mem::replace(&mut self.restrictions, restrictions);
        let result = f(self);
        self.restrictions = old;
        result
    }

    pub(crate) fn parse_visibility(&mut self, fbt: FollowedByType) -> PResult<Visibility> {
        if !self.eat_keyword(kw::Pub) {
            return Ok(Visibility {
                span: self.token.span.shrink_to_lo(),
                kind: VisibilityKind::Inherited,
            });
        }
        let lo = self.prev_token.span;
        if self.check(token::OpenParen) {
            if self.is_keyword_ahead(1, &[kw::In]) {
                self.bump();
                self.bump();
                let kind = self.parse_restricted_visibility(false)?;
                return Ok(Visibility {
                    span: lo.to(self.prev_token.span),
                    kind,
                });
            } else if self.look_ahead(2, |token| token.kind == token::CloseParen)
                && self.is_keyword_ahead(1, &[kw::Crate, kw::Super, kw::SelfLower])
            {
                self.bump();
                let kind = self.parse_restricted_visibility(true)?;
                return Ok(Visibility {
                    span: lo.to(self.prev_token.span),
                    kind,
                });
            } else if fbt == FollowedByType::No {
                return Err(Diag::new(
                    self.token.span,
                    "incorrect visibility restriction",
                ));
            }
        }
        Ok(Visibility {
            span: lo,
            kind: VisibilityKind::Public,
        })
    }

    fn parse_restricted_visibility(&mut self, shorthand: bool) -> PResult<VisibilityKind> {
        let path = Box::new(self.parse_path(PathStyle::Mod)?);
        self.expect(token::CloseParen)?;
        Ok(VisibilityKind::Restricted { path, shorthand })
    }

    fn parse_impl_restriction(&mut self) -> PResult<ImplRestriction> {
        let (kind, span) = self.parse_restriction(kw::Impl)?;
        Ok(ImplRestriction { kind, span })
    }

    fn parse_mut_restriction(&mut self) -> PResult<MutRestriction> {
        let (kind, span) = self.parse_restriction(kw::Mut)?;
        Ok(MutRestriction { kind, span })
    }

    fn parse_restriction(&mut self, keyword: Symbol) -> PResult<(RestrictionKind, Span)> {
        if !self.eat_keyword(keyword) {
            return Ok((
                RestrictionKind::Unrestricted,
                self.token.span.shrink_to_lo(),
            ));
        }
        let lo = self.prev_token.span;
        self.expect(token::OpenParen)?;
        let shorthand = !self.eat_keyword(kw::In);
        if shorthand
            && !(self.look_ahead(1, |token| token.kind == token::CloseParen)
                && self.is_keyword_ahead(0, &[kw::Crate, kw::Super, kw::SelfLower]))
        {
            return Err(Diag::new(
                self.token.span,
                format!("incorrect `{keyword}` restriction"),
            ));
        }
        let path = Box::new(self.parse_path(PathStyle::Mod)?);
        self.expect(token::CloseParen)?;
        Ok((
            RestrictionKind::Restricted { path, shorthand },
            lo.to(self.prev_token.span),
        ))
    }

    fn parse_extern(&mut self) -> PResult<Extern> {
        if !self.eat_keyword(kw::Extern) {
            return Ok(Extern::None);
        }
        let span = self.prev_token.span;
        let abi = self.parse_abi()?;
        let span = abi.map_or(span, |abi| span.to(abi.span));
        Ok(Extern::from_abi(abi, span))
    }

    fn parse_abi(&mut self) -> PResult<Option<StrLit>> {
        self.parse_opt_str_lit()
    }

    fn is_import_coupler(&self) -> bool {
        self.check(token::PathSep)
            && self.look_ahead(1, |token| {
                matches!(token.kind, token::OpenBrace | token::Star)
            })
    }
}
