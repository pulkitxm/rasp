/*! Ported from `compiler/rustc_parse/src/parser/pat.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use thin_vec::{ThinVec, thin_vec};

use crate::syntax::ast::literal::is_valid_literal;
use crate::syntax::ast::token::{self, Lit};
use crate::syntax::ast::{
    AttrVec, BindingMode, Expr, ExprKind, Guard, MacCall, Mutability, Pat, PatField, PatFieldsRest,
    PatKind, Path, QSelf, RangeEnd, RangeSyntax,
};
use crate::syntax::parse::parser::{Parser, PathStyle, Trailing};
use crate::syntax::session::{Diag, PResult};
use crate::syntax::span::{Ident, Span, Spanned, kw, respan, sym};

impl Parser {
    pub(super) fn parse_pat_allow_top_guard(&mut self) -> PResult<Pat> {
        let pat = self.parse_pat_no_top_guard_inner()?;
        if !self.eat_keyword(kw::If) {
            return Ok(pat);
        }
        let leading_if_span = self.prev_token.span;
        let cond = self.parse_expr()?;
        let span = pat.span.to(cond.span);
        let guard = Box::new(Guard {
            span_with_leading_if: leading_if_span.to(cond.span),
            cond: *cond,
        });
        Ok(Self::mk_pat(span, PatKind::Guard(Box::new(pat), guard)))
    }

    pub(crate) fn parse_pat_no_top_alt(&mut self) -> PResult<Pat> {
        self.parse_pat_with_range_pat(true)
    }

    pub(super) fn parse_pat_no_top_guard(&mut self) -> PResult<Pat> {
        let pat = self.parse_pat_no_top_guard_inner()?;
        if self.check(token::Comma) {
            let last = match &pat.kind {
                PatKind::Or(pats) => pats.last(),
                _ => Some(&pat),
            };
            if !last.is_some_and(Pat::could_be_never_pattern) {
                return Err(Diag::new(self.token.span, "unexpected `,` in pattern"));
            }
        }
        Ok(pat)
    }

    fn parse_pat_no_top_guard_inner(&mut self) -> PResult<Pat> {
        let lo = self.token.span;
        let has_leading_vert = self.eat(token::Or);
        if has_leading_vert {
            self.marks.optional(lo.lo().to_usize());
        }
        let first_pat = self.parse_pat_no_top_alt()?;
        if !has_leading_vert && !self.check(token::Or) && !self.check(token::OrOr) {
            return Ok(first_pat);
        }
        let mut pats = thin_vec![first_pat];
        while self.eat(token::Or) {
            pats.push(self.parse_pat_no_top_alt()?);
        }
        if self.check(token::OrOr) {
            return Err(Diag::new(
                self.token.span,
                "unexpected token `||` in pattern",
            ));
        }
        Ok(Self::mk_pat(lo.to(self.prev_token.span), PatKind::Or(pats)))
    }

    pub(super) fn parse_pat_before_ty(&mut self) -> PResult<(Box<Pat>, bool)> {
        let pat = self.parse_pat_no_top_guard_inner()?;
        if matches!(pat.kind, PatKind::Or(_)) {
            return Err(Diag::new(
                pat.span,
                "top-level or-patterns are not allowed here",
            ));
        }
        let colon = self.eat(token::Colon);
        Ok((Box::new(pat), colon))
    }

    fn parse_pat_with_range_pat(&mut self, allow_range_pat: bool) -> PResult<Pat> {
        self.descend()?;
        let lo = self.token.span;
        let kind = if self.check(token::And) || self.check(token::AndAnd) {
            self.parse_pat_deref()?
        } else if self.check(token::OpenParen) {
            self.parse_pat_tuple_or_parens()?
        } else if self.check(token::OpenBracket) {
            let (pats, _) = self.parse_delim_comma_seq(
                token::OpenBracket,
                token::CloseBracket,
                Self::parse_pat_allow_top_guard,
            )?;
            PatKind::Slice(pats)
        } else if self.check(token::DotDot) && !self.is_pat_range_end_start(1) {
            self.bump();
            PatKind::Rest
        } else if let Some(end) = self.parse_range_end() {
            self.parse_pat_range_to(end)?
        } else if self.eat(token::Bang) {
            PatKind::Never
        } else if self.eat_keyword(kw::Underscore) {
            PatKind::Wild
        } else if self.eat_keyword(kw::Mut) {
            self.parse_pat_ident_mut()?
        } else if self.check_keyword(kw::Ref) {
            let by_ref = self.parse_byref();
            self.parse_pat_ident(BindingMode(by_ref, Mutability::Not))?
        } else if self.is_builtin() {
            self.parse_pat_builtin()?
        } else if self.can_be_ident_pat() {
            self.parse_pat_ident(BindingMode::NONE)?
        } else if self.is_start_of_pat_with_path() {
            self.parse_pat_starting_with_path()?
        } else if self.is_lit_bad_ident() {
            return self.expected("identifier");
        } else {
            let begin = self
                .parse_literal_maybe_minus()
                .or_else(|_| self.expected("pattern"))?;
            match self.parse_range_end() {
                Some(end) => self.parse_pat_range_begin_with(begin, end)?,
                None => PatKind::Expr(begin),
            }
        };
        let pat = Self::mk_pat(lo.to(self.prev_token.span), kind);
        if !allow_range_pat
            && let PatKind::Range(_, _, end) = &pat.kind
            && !matches!(end.node, RangeEnd::Included(RangeSyntax::DotDotDot))
        {
            return Err(Diag::new(
                pat.span,
                "the range pattern here has ambiguous interpretation",
            ));
        }
        Ok(pat)
    }

    fn parse_pat_starting_with_path(&mut self) -> PResult<PatKind> {
        let lo = self.token.span;
        let (qself, path) = self.parse_pat_path()?;
        if qself.is_none() && self.check(token::Bang) {
            self.parse_pat_mac_invoc(path)
        } else if let Some(end) = self.parse_range_end() {
            let span = lo.to(path.span);
            let begin = Self::mk_expr(span, ExprKind::Path(qself, path));
            self.parse_pat_range_begin_with(begin, end)
        } else if self.check(token::OpenBrace) {
            self.parse_pat_struct(qself, path)
        } else if self.check(token::OpenParen) {
            let (fields, _) = self.parse_paren_comma_seq(Self::parse_pat_allow_top_guard)?;
            Ok(PatKind::TupleStruct(qself, path, fields))
        } else {
            Ok(PatKind::Path(qself, path))
        }
    }

    fn parse_pat_path(&mut self) -> PResult<(Option<Box<QSelf>>, Path)> {
        if self.eat_lt() {
            let (qself, path) = self.parse_qpath(PathStyle::Pat)?;
            Ok((Some(qself), path))
        } else {
            Ok((None, self.parse_path(PathStyle::Pat)?))
        }
    }

    fn is_lit_bad_ident(&self) -> bool {
        matches!(
            self.token.kind,
            token::Literal(lit @ Lit {
                kind: token::Integer | token::Float,
                suffix: Some(_),
                ..
            }) if !is_valid_literal(lit)
        )
    }

    fn parse_pat_deref(&mut self) -> PResult<PatKind> {
        self.expect_and()?;
        let (pinnedness, mutability) = self.parse_pin_and_mut();
        let subpat = self.parse_pat_with_range_pat(false)?;
        Ok(PatKind::Ref(Box::new(subpat), pinnedness, mutability))
    }

    fn parse_pat_tuple_or_parens(&mut self) -> PResult<PatKind> {
        let lo = self.token.span;
        let (mut fields, trailing) = self.parse_paren_comma_seq(Self::parse_pat_allow_top_guard)?;
        let is_paren =
            trailing == Trailing::No && matches!(fields.as_slice(), [pat] if !pat.is_rest());
        if is_paren && let Some(pat) = fields.pop() {
            Ok(PatKind::Paren(Box::new(pat)))
        } else {
            if trailing == Trailing::Yes {
                self.mark_single(lo, fields.len());
            }
            Ok(PatKind::Tuple(fields))
        }
    }

    fn parse_pat_ident_mut(&mut self) -> PResult<PatKind> {
        let mut_span = self.prev_token.span;
        let by_ref = self.parse_byref();
        let pat = self.parse_pat_no_top_alt()?;
        match pat.kind {
            PatKind::Ident(BindingMode::NONE, ident, sub) => Ok(PatKind::Ident(
                BindingMode(by_ref, Mutability::Mut),
                ident,
                sub,
            )),
            _ => Err(Diag::new(
                mut_span,
                "`mut` must be followed by a named binding",
            )),
        }
    }

    fn parse_pat_mac_invoc(&mut self, path: Path) -> PResult<PatKind> {
        self.bump();
        let args = self.parse_delim_args()?;
        Ok(PatKind::MacCall(Box::new(MacCall { path, args })))
    }

    fn parse_range_end(&mut self) -> Option<Spanned<RangeEnd>> {
        let end = if self.eat(token::DotDotDot) {
            RangeEnd::Included(RangeSyntax::DotDotDot)
        } else if self.eat(token::DotDotEq) {
            RangeEnd::Included(RangeSyntax::DotDotEq)
        } else if self.eat(token::DotDot) {
            RangeEnd::Excluded
        } else {
            return None;
        };
        Some(respan(self.prev_token.span, end))
    }

    fn parse_pat_range_begin_with(
        &mut self,
        begin: Box<Expr>,
        range_end: Spanned<RangeEnd>,
    ) -> PResult<PatKind> {
        let end = if self.is_pat_range_end_start(0) {
            Some(self.parse_pat_range_end()?)
        } else if let RangeEnd::Included(_) = range_end.node {
            return Err(Diag::new(range_end.span, "inclusive range with no end"));
        } else {
            None
        };
        Ok(PatKind::Range(Some(begin), end, range_end))
    }

    fn parse_pat_range_to(&mut self, range_end: Spanned<RangeEnd>) -> PResult<PatKind> {
        if let RangeEnd::Included(RangeSyntax::DotDotDot) = range_end.node {
            return Err(Diag::new(
                range_end.span,
                "range-to patterns with `...` are not allowed",
            ));
        }
        let end = self.parse_pat_range_end()?;
        Ok(PatKind::Range(None, Some(end), range_end))
    }

    fn is_pat_range_end_start(&self, dist: usize) -> bool {
        self.check_inline_const(dist)
            || self.look_ahead(dist, |token| {
                token.is_path_start()
                    || token.is_bool_lit()
                    || token.is_lifetime()
                    || matches!(token.kind, token::Literal(..) | token::Minus | token::Dot)
            })
    }

    fn parse_pat_range_end(&mut self) -> PResult<Box<Expr>> {
        if !self.token.is_path_start() {
            return self.parse_literal_maybe_minus();
        }
        let lo = self.token.span;
        let (qself, path) = self.parse_pat_path()?;
        let span = lo.to(self.prev_token.span);
        Ok(Self::mk_expr(span, ExprKind::Path(qself, path)))
    }

    fn is_start_of_pat_with_path(&self) -> bool {
        self.token.is_path_start()
            || self.token.is_ident() && !self.token.is_bool_lit() && !self.token.is_keyword(kw::In)
    }

    fn can_be_ident_pat(&self) -> bool {
        self.token.is_ident()
            && !self.token.is_bool_lit()
            && !self.token.is_path_segment_keyword()
            && !self.token.is_keyword(kw::In)
            && self.look_ahead(1, |token| {
                !matches!(
                    token.kind,
                    token::OpenParen
                        | token::OpenBrace
                        | token::DotDotDot
                        | token::DotDotEq
                        | token::DotDot
                        | token::PathSep
                        | token::Bang
                )
            })
    }

    fn parse_pat_ident(&mut self, binding_mode: BindingMode) -> PResult<PatKind> {
        let ident = self.parse_ident()?;
        let sub = if self.eat(token::At) {
            Some(Box::new(self.parse_pat_no_top_alt()?))
        } else {
            None
        };
        Ok(PatKind::Ident(binding_mode, ident, sub))
    }

    fn parse_pat_struct(&mut self, qself: Option<Box<QSelf>>, path: Path) -> PResult<PatKind> {
        self.expect(token::OpenBrace)?;
        let (fields, rest) = self.parse_pat_fields()?;
        self.expect(token::CloseBrace)?;
        Ok(PatKind::Struct(qself, path, fields, rest))
    }

    fn parse_pat_builtin(&mut self) -> PResult<PatKind> {
        self.parse_builtin(|parser, _, ident| {
            if ident.name != sym::deref {
                return Ok(None);
            }
            let pat = parser.parse_pat_allow_top_guard()?;
            Ok(Some(PatKind::Deref(Box::new(pat))))
        })
    }

    fn parse_pat_fields(&mut self) -> PResult<(ThinVec<PatField>, PatFieldsRest)> {
        let mut fields = ThinVec::new();
        while !self.check(token::CloseBrace) {
            if self.eat(token::DotDot) {
                return Ok((fields, PatFieldsRest::Rest(self.prev_token.span)));
            }
            let attrs = self.parse_outer_attributes()?;
            fields.push(self.parse_pat_field(attrs)?);
            if !self.eat(token::Comma) {
                break;
            }
        }
        Ok((fields, PatFieldsRest::None))
    }

    fn parse_pat_field(&mut self, attrs: AttrVec) -> PResult<PatField> {
        let lo = self.token.span;
        let (ident, pat, is_shorthand) = if self.look_ahead(1, |token| token.kind == token::Colon) {
            let ident = self.parse_field_name()?;
            self.bump();
            (ident, self.parse_pat_allow_top_guard()?, false)
        } else {
            let mutability = self.parse_mutability();
            let by_ref = self.parse_byref();
            let ident = self.parse_ident()?;
            let span = lo.to(self.prev_token.span);
            let pat = Self::mk_pat_ident(span, BindingMode(by_ref, mutability), ident);
            (ident, pat, true)
        };
        Ok(PatField {
            ident,
            span: lo.to(pat.span),
            pat: Box::new(pat),
            is_shorthand,
            attrs,
        })
    }

    fn mk_pat_ident(span: Span, binding_mode: BindingMode, ident: Ident) -> Pat {
        Self::mk_pat(span, PatKind::Ident(binding_mode, ident, None))
    }

    pub(super) fn mk_pat(span: Span, kind: PatKind) -> Pat {
        Pat { kind, span }
    }
}
