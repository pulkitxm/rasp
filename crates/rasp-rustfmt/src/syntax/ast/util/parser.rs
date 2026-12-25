/*! Ported from `compiler/rustc_ast/src/util/parser.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::syntax::span::kw;

use crate::syntax::ast::token::{self, Token};
use crate::syntax::ast::{AssignOpKind, BinOpKind, RangeLimits};

#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) enum AssocOp {
    Binary(BinOpKind),
    AssignOp(AssignOpKind),
    Assign,
    Cast,
    Range(RangeLimits),
}

#[derive(PartialEq, Debug)]
pub(crate) enum Fixity {
    Left,
    Right,
    None,
}

impl AssocOp {
    pub(crate) fn from_token(t: &Token) -> Option<AssocOp> {
        use AssocOp::{Assign, AssignOp, Binary, Cast, Range};
        match t.kind {
            token::Eq => Some(Assign),
            token::Plus => Some(Binary(BinOpKind::Add)),
            token::Minus => Some(Binary(BinOpKind::Sub)),
            token::Star => Some(Binary(BinOpKind::Mul)),
            token::Slash => Some(Binary(BinOpKind::Div)),
            token::Percent => Some(Binary(BinOpKind::Rem)),
            token::Caret => Some(Binary(BinOpKind::BitXor)),
            token::And => Some(Binary(BinOpKind::BitAnd)),
            token::Or => Some(Binary(BinOpKind::BitOr)),
            token::Shl => Some(Binary(BinOpKind::Shl)),
            token::Shr => Some(Binary(BinOpKind::Shr)),
            token::PlusEq => Some(AssignOp(AssignOpKind::AddAssign)),
            token::MinusEq => Some(AssignOp(AssignOpKind::SubAssign)),
            token::StarEq => Some(AssignOp(AssignOpKind::MulAssign)),
            token::SlashEq => Some(AssignOp(AssignOpKind::DivAssign)),
            token::PercentEq => Some(AssignOp(AssignOpKind::RemAssign)),
            token::CaretEq => Some(AssignOp(AssignOpKind::BitXorAssign)),
            token::AndEq => Some(AssignOp(AssignOpKind::BitAndAssign)),
            token::OrEq => Some(AssignOp(AssignOpKind::BitOrAssign)),
            token::ShlEq => Some(AssignOp(AssignOpKind::ShlAssign)),
            token::ShrEq => Some(AssignOp(AssignOpKind::ShrAssign)),
            token::Le => Some(Binary(BinOpKind::Le)),
            token::Ge => Some(Binary(BinOpKind::Ge)),
            token::Gt => Some(Binary(BinOpKind::Gt)),
            token::EqEq => Some(Binary(BinOpKind::Eq)),
            token::Ne => Some(Binary(BinOpKind::Ne)),
            token::AndAnd => Some(Binary(BinOpKind::And)),
            token::OrOr => Some(Binary(BinOpKind::Or)),
            token::DotDot => Some(Range(RangeLimits::HalfOpen)),
            token::DotDotEq | token::DotDotDot => Some(Range(RangeLimits::Closed)),
            token::Lt | token::LArrow => Some(Binary(BinOpKind::Lt)),
            _ if t.is_keyword(kw::As) => Some(Cast),
            _ => None,
        }
    }

    pub(crate) fn precedence(self) -> ExprPrecedence {
        use AssocOp::{Assign, AssignOp, Binary, Cast, Range};
        match self {
            Cast => ExprPrecedence::Cast,
            Binary(bin_op) => bin_op.precedence(),
            Range(_) => ExprPrecedence::Range,
            Assign | AssignOp(_) => ExprPrecedence::Assign,
        }
    }

    pub(crate) fn fixity(self) -> Fixity {
        use AssocOp::{Assign, AssignOp, Binary, Cast, Range};
        match self {
            Assign | AssignOp(_) => Fixity::Right,
            Binary(binop) => binop.fixity(),
            Cast => Fixity::Left,
            Range(_) => Fixity::None,
        }
    }

    pub(crate) fn is_comparison(self) -> bool {
        use AssocOp::{Assign, AssignOp, Binary, Cast, Range};
        match self {
            Binary(binop) => binop.is_comparison(),
            Assign | AssignOp(_) | Cast | Range(_) => false,
        }
    }

    pub(crate) fn is_assign_like(self) -> bool {
        use AssocOp::{Assign, AssignOp, Binary, Cast, Range};
        match self {
            Assign | AssignOp(_) => true,
            Cast | Binary(_) | Range(_) => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(crate) enum ExprPrecedence {
    Assign,
    Range,
    LOr,
    LAnd,
    Compare,
    BitOr,
    BitXor,
    BitAnd,
    Shift,
    Sum,
    Product,
    Cast,
}

pub(crate) fn prec_let_scrutinee_needs_par() -> ExprPrecedence {
    ExprPrecedence::LAnd
}
