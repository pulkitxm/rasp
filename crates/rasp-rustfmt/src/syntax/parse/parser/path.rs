/*! Ported from `compiler/rustc_parse/src/parser/path.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use thin_vec::ThinVec;

use super::function::FnParseMode;
use super::ty::{AllowPlus, RecoverQPath, RecoverReturnSign};
use crate::syntax::ast::token::{self, Token, TokenKind};
use crate::syntax::ast::{
    AngleBracketedArg, AngleBracketedArgs, AnonConst, AssocItemConstraint, AssocItemConstraintKind,
    BlockCheckMode, Expr, ExprKind, GenericArg, GenericArgs, ParenthesizedArgs, Path, PathSegment,
    QSelf, TyKind, UnOp,
};
use crate::syntax::parse::parser::{Parser, Restrictions};
use crate::syntax::session::{Diag, PResult};
use crate::syntax::span::{Ident, kw};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathStyle {
    Expr,
    Pat,
    Type,
    Mod,
}

impl PathStyle {
    fn has_generic_ambiguity(self) -> bool {
        matches!(self, Self::Expr | Self::Pat)
    }
}

fn is_args_start(token: &Token) -> bool {
    matches!(
        token.kind,
        token::Lt | token::Shl | token::OpenParen | token::LArrow
    )
}

fn is_valid_const_arg(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Block(..) | ExprKind::Lit(_) | ExprKind::ConstBlock(_) => true,
        ExprKind::Unary(UnOp::Neg, operand) => matches!(operand.kind, ExprKind::Lit(_)),
        ExprKind::Path(None, path) => path.is_single_argless_ident(),
        _ => false,
    }
}

impl Parser {
    pub(super) fn parse_qpath(&mut self, style: PathStyle) -> PResult<(Box<QSelf>, Path)> {
        let lo = self.prev_token.span;
        let ty = self.parse_ty()?;
        let (path_span, mut segments) = if self.eat_keyword(kw::As) {
            let path = self.parse_path(PathStyle::Type)?;
            (path.span, path.segments)
        } else {
            (self.token.span, ThinVec::new())
        };
        self.expect(token::Gt)?;
        let qself = Box::new(QSelf {
            ty,
            path_span,
            position: segments.len(),
        });
        if !self.is_import_coupler() {
            self.expect(token::PathSep)?;
            self.parse_path_segments(&mut segments, style)?;
        }
        let span = lo.to(self.prev_token.span);
        Ok((qself, Path { span, segments }))
    }

    pub(crate) fn parse_path(&mut self, style: PathStyle) -> PResult<Path> {
        let lo = self.token.span;
        let mut segments = ThinVec::new();
        if self.eat(token::PathSep) {
            segments.push(PathSegment::path_root(lo.shrink_to_lo()));
        }
        self.parse_path_segments(&mut segments, style)?;
        let span = lo.to(self.prev_token.span);
        Ok(Path { span, segments })
    }

    fn parse_path_segments(
        &mut self,
        segments: &mut ThinVec<PathSegment>,
        style: PathStyle,
    ) -> PResult<()> {
        loop {
            let segment = self.parse_path_segment(style)?;
            if style.has_generic_ambiguity() {
                self.check_trailing_angle_brackets(&segment, token::PathSep)?;
            }
            segments.push(segment);
            if self.is_import_coupler() || !self.eat(token::PathSep) {
                return Ok(());
            }
        }
    }

    fn check_trailing_angle_brackets(&self, segment: &PathSegment, end: TokenKind) -> PResult<()> {
        let has_angle_args = segment
            .args
            .as_ref()
            .is_some_and(|args| args.is_angle_bracketed());
        if !has_angle_args {
            return Ok(());
        }
        let mut position = 0;
        while self.look_ahead(position, |token| {
            matches!(token.kind, token::Shr | token::Gt)
        }) {
            position = position.plus(1);
        }
        if position > 0 && self.look_ahead(position, |token| token.kind == end) {
            return Err(Diag::new(self.token.span, "unmatched angle bracket"));
        }
        Ok(())
    }

    pub(super) fn parse_path_segment(&mut self, style: PathStyle) -> PResult<PathSegment> {
        let ident = self.parse_path_segment_ident()?;
        let has_args = style == PathStyle::Type && is_args_start(&self.token)
            || style != PathStyle::Mod
                && self.check(token::PathSep)
                && self.look_ahead(1, is_args_start);
        if !has_args {
            return Ok(PathSegment::from_ident(ident));
        }
        self.eat(token::PathSep);
        let lo = self.token.span;
        let args = if self.eat_lt() {
            let args = self.parse_angle_args()?;
            self.expect_gt()?;
            let span = lo.to(self.prev_token.span);
            AngleBracketedArgs { span, args }.into()
        } else if self.look_ahead(1, |token| token.kind == token::DotDot) {
            self.expect(token::OpenParen)?;
            self.expect(token::DotDot)?;
            self.expect(token::CloseParen)?;
            let span = lo.to(self.prev_token.span);
            Box::new(GenericArgs::ParenthesizedElided(span))
        } else {
            self.parse_parenthesized_args(ident)?.into()
        };
        Ok(PathSegment {
            ident,
            args: Some(args),
        })
    }

    fn parse_parenthesized_args(&mut self, ident: Ident) -> PResult<ParenthesizedArgs> {
        let lo = self.token.span;
        let mode = FnParseMode {
            req_name: |_, _| false,
            req_body: false,
        };
        let mut first_param = true;
        let (inputs, _) = self.parse_paren_comma_seq(|parser| {
            let param = parser.parse_param_general(&mode, first_param)?;
            first_param = false;
            if matches!(param.ty.kind, TyKind::CVarArgs) {
                return Err(Diag::new(
                    param.span,
                    "`Fn` traits cannot take C-variadic parameters",
                ));
            }
            if !param.attrs.is_empty() {
                return Err(Diag::new(
                    param.span,
                    "`Fn` traits cannot take attributes in parameters",
                ));
            }
            Ok(param)
        })?;
        let inputs_span = lo.to(self.prev_token.span);
        let output = self.parse_ret_ty(AllowPlus::No, RecoverQPath::No, RecoverReturnSign::No)?;
        let span = ident.span.to(self.prev_token.span);
        Ok(ParenthesizedArgs {
            span,
            inputs,
            inputs_span,
            output,
        })
    }

    pub(super) fn parse_path_segment_ident(&mut self) -> PResult<Ident> {
        match self.token.non_raw_ident() {
            Some(ident) if ident.is_path_segment_keyword() => {
                self.bump();
                Ok(ident)
            }
            _ => self.parse_ident(),
        }
    }

    fn parse_angle_args(&mut self) -> PResult<ThinVec<AngleBracketedArg>> {
        let mut args = ThinVec::new();
        while let Some(arg) = self.parse_angle_arg()? {
            args.push(arg);
            if !self.eat(token::Comma) {
                break;
            }
        }
        Ok(args)
    }

    fn parse_angle_arg(&mut self) -> PResult<Option<AngleBracketedArg>> {
        let lo = self.token.span;
        let Some(arg) = self.parse_generic_arg()? else {
            return Ok(None);
        };
        if (self.check(token::Colon) || self.check(token::Eq))
            && let GenericArg::Type(ty) = &arg
            && let TyKind::Path(None, path) = &ty.kind
            && let [segment] = path.segments.as_slice()
        {
            let kind = if self.eat(token::Colon) {
                let bounds = self.parse_generic_bounds()?;
                AssocItemConstraintKind::Bound { bounds }
            } else {
                self.parse_assoc_equality_term()?
            };
            return Ok(Some(AngleBracketedArg::Constraint(AssocItemConstraint {
                ident: segment.ident,
                gen_args: segment.args.as_deref().cloned(),
                kind,
                span: lo.to(self.prev_token.span),
            })));
        }
        Ok(Some(AngleBracketedArg::Arg(arg)))
    }

    fn parse_assoc_equality_term(&mut self) -> PResult<AssocItemConstraintKind> {
        self.expect(token::Eq)?;
        let span = self.token.span;
        let term = match self.parse_generic_arg()? {
            Some(GenericArg::Type(ty)) => ty.into(),
            Some(GenericArg::Const(value)) => value.into(),
            Some(GenericArg::Lifetime(_)) => {
                return Err(Diag::new(
                    span,
                    "lifetimes are not permitted in this context",
                ));
            }
            None => return self.expected("type"),
        };
        Ok(AssocItemConstraintKind::Equality { term })
    }

    pub(super) fn parse_const_arg(&mut self) -> PResult<AnonConst> {
        let value = if self.check(token::OpenBrace) {
            self.parse_expr_block(None, self.token.span, BlockCheckMode::Default)?
        } else {
            self.parse_unambiguous_unbraced_const_arg()?
        };
        Ok(AnonConst { value })
    }

    fn parse_unambiguous_unbraced_const_arg(&mut self) -> PResult<Box<Expr>> {
        let attrs = self.parse_outer_attributes()?;
        let (expr, _) = self.parse_expr_res(Restrictions::CONST_EXPR, attrs)?;
        if is_valid_const_arg(&expr) {
            Ok(expr)
        } else {
            Err(Diag::new(
                expr.span,
                "expressions must be enclosed in braces to be used as const generic arguments",
            ))
        }
    }

    fn parse_generic_arg(&mut self) -> PResult<Option<GenericArg>> {
        if self.check_lifetime() && self.look_ahead(1, |token| !token.is_like_plus()) {
            self.expect_lifetime().map(GenericArg::Lifetime).map(Some)
        } else if self.check_const_arg() {
            self.parse_const_arg().map(GenericArg::Const).map(Some)
        } else if self.token.can_begin_type() {
            self.parse_ty().map(GenericArg::Type).map(Some)
        } else {
            Ok(None)
        }
    }
}
