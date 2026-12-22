use std::fmt;

use crate::syntax::span::{self as sp, DUMMY_SP, Span, Symbol, kw, sym};
pub(crate) use LitKind::*;
pub(crate) use TokenKind::*;

use crate::syntax::ast;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum CommentKind {
    Line,
    Block,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Delimiter {
    Parenthesis,
    Brace,
    Bracket,
}

impl Delimiter {
    pub(crate) fn as_open_token_kind(&self) -> TokenKind {
        match *self {
            Delimiter::Parenthesis => OpenParen,
            Delimiter::Brace => OpenBrace,
            Delimiter::Bracket => OpenBracket,
        }
    }

    pub(crate) fn as_close_token_kind(&self) -> TokenKind {
        match *self {
            Delimiter::Parenthesis => CloseParen,
            Delimiter::Brace => CloseBrace,
            Delimiter::Bracket => CloseBracket,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum LitKind {
    Bool,
    Byte,
    Char,
    Integer,
    Float,
    Str,
    StrRaw(u8),
    ByteStr,
    ByteStrRaw(u8),
    CStr,
    CStrRaw(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Lit {
    pub(crate) kind: LitKind,
    pub(crate) symbol: Symbol,
    pub(crate) suffix: Option<Symbol>,
}

impl Lit {
    pub(crate) fn new(kind: LitKind, symbol: Symbol, suffix: Option<Symbol>) -> Lit {
        Lit {
            kind,
            symbol,
            suffix,
        }
    }

    pub(crate) fn is_semantic_float(&self) -> bool {
        match self.kind {
            LitKind::Float => true,
            LitKind::Integer => match self.suffix {
                Some(sym) => sym == sym::f32 || sym == sym::f64,
                None => false,
            },
            _ => false,
        }
    }

    pub(crate) fn from_token(token: &Token) -> Option<Lit> {
        match token.kind {
            Ident(name, IdentKind::Normal) if name.is_bool_lit() => {
                Some(Lit::new(Bool, name, None))
            }
            Literal(token_lit) => Some(token_lit),
            _ => None,
        }
    }
}

impl fmt::Display for Lit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Lit {
            kind,
            symbol,
            suffix,
        } = *self;
        match kind {
            Byte => write!(f, "b'{symbol}'")?,
            Char => write!(f, "'{symbol}'")?,
            Str => write!(f, "\"{symbol}\"")?,
            StrRaw(n) => write!(
                f,
                "r{delim}\"{string}\"{delim}",
                delim = "#".repeat(n as usize),
                string = symbol
            )?,
            ByteStr => write!(f, "b\"{symbol}\"")?,
            ByteStrRaw(n) => write!(
                f,
                "br{delim}\"{string}\"{delim}",
                delim = "#".repeat(n as usize),
                string = symbol
            )?,
            CStr => write!(f, "c\"{symbol}\"")?,
            CStrRaw(n) => write!(
                f,
                "cr{delim}\"{symbol}\"{delim}",
                delim = "#".repeat(n as usize)
            )?,
            Integer | Float | Bool => write!(f, "{symbol}")?,
        }

        if let Some(suffix) = suffix {
            write!(f, "{suffix}")?;
        }

        Ok(())
    }
}

pub(crate) fn ident_can_begin_expr(name: Symbol, span: Span, kind: IdentKind) -> bool {
    let ident_token = Token::new(Ident(name, kind), span);

    !ident_token.is_reserved_ident()
        || ident_token.is_path_segment_keyword()
        || [
            kw::Async,
            kw::Do,
            kw::Box,
            kw::Break,
            kw::Const,
            kw::Continue,
            kw::False,
            kw::For,
            kw::Gen,
            kw::If,
            kw::Let,
            kw::Loop,
            kw::Match,
            kw::Move,
            kw::Return,
            kw::True,
            kw::Try,
            kw::Unsafe,
            kw::While,
            kw::Yield,
            kw::Safe,
            kw::Static,
        ]
        .contains(&name)
}

fn ident_can_begin_type(name: Symbol, span: Span, kind: IdentKind) -> bool {
    let ident_token = Token::new(Ident(name, kind), span);

    !ident_token.is_reserved_ident()
        || ident_token.is_path_segment_keyword()
        || [
            kw::Underscore,
            kw::For,
            kw::Impl,
            kw::Fn,
            kw::Unsafe,
            kw::Extern,
            kw::Typeof,
            kw::Dyn,
        ]
        .contains(&name)
}

#[derive(PartialEq, Eq, Hash, Debug, Copy, Clone)]
pub(crate) enum IdentKind {
    Normal,
    Raw,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum TokenKind {
    Eq,
    Lt,
    Le,
    EqEq,
    Ne,
    Ge,
    Gt,
    AndAnd,
    OrOr,
    Bang,
    Tilde,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    And,
    Or,
    Shl,
    Shr,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    CaretEq,
    AndEq,
    OrEq,
    ShlEq,
    ShrEq,

    At,
    Dot,
    DotDot,
    DotDotDot,
    DotDotEq,
    Comma,
    Semi,
    Colon,
    PathSep,
    RArrow,
    LArrow,
    FatArrow,
    Pound,
    Dollar,
    Question,
    SingleQuote,
    OpenParen,
    CloseParen,
    OpenBrace,
    CloseBrace,
    OpenBracket,
    CloseBracket,

    Literal(Lit),

    Ident(Symbol, IdentKind),

    Lifetime(Symbol, IdentKind),

    DocComment(CommentKind, ast::AttrStyle, Symbol),

    Eof,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Token {
    pub(crate) kind: TokenKind,
    pub(crate) span: Span,
}

impl TokenKind {
    pub(crate) fn lit(kind: LitKind, symbol: Symbol, suffix: Option<Symbol>) -> TokenKind {
        Literal(Lit::new(kind, symbol, suffix))
    }

    pub(crate) fn break_two_token_op(&self, n: u32) -> Option<(TokenKind, TokenKind)> {
        Some(match (self, n) {
            (Le, 1) => (Lt, Eq),
            (EqEq, 1) => (Eq, Eq),
            (Ne, 1) => (Bang, Eq),
            (Ge, 1) => (Gt, Eq),
            (AndAnd, 1) => (And, And),
            (OrOr, 1) => (Or, Or),
            (Shl, 1) => (Lt, Lt),
            (Shr, 1) => (Gt, Gt),
            (PlusEq, 1) => (Plus, Eq),
            (MinusEq, 1) => (Minus, Eq),
            (StarEq, 1) => (Star, Eq),
            (SlashEq, 1) => (Slash, Eq),
            (PercentEq, 1) => (Percent, Eq),
            (CaretEq, 1) => (Caret, Eq),
            (AndEq, 1) => (And, Eq),
            (OrEq, 1) => (Or, Eq),
            (ShlEq, 1) => (Lt, Le),
            (ShlEq, 2) => (Shl, Eq),
            (ShrEq, 1) => (Gt, Ge),
            (ShrEq, 2) => (Shr, Eq),
            (DotDot, 1) => (Dot, Dot),
            (DotDotDot, 1) => (Dot, DotDot),
            (DotDotDot, 2) => (DotDot, Dot),
            (DotDotEq, 2) => (DotDot, Eq),
            (PathSep, 1) => (Colon, Colon),
            (RArrow, 1) => (Minus, Gt),
            (LArrow, 1) => (Lt, Minus),
            (FatArrow, 1) => (Eq, Gt),
            _ => return None,
        })
    }

    pub(crate) fn should_end_const_arg(&self) -> bool {
        matches!(self, Gt | Ge | Shr | ShrEq)
    }

    pub(crate) fn is_delim(&self) -> bool {
        self.open_delim().is_some() || self.close_delim().is_some()
    }

    pub(crate) fn open_delim(&self) -> Option<Delimiter> {
        match *self {
            OpenParen => Some(Delimiter::Parenthesis),
            OpenBrace => Some(Delimiter::Brace),
            OpenBracket => Some(Delimiter::Bracket),

            _ => None,
        }
    }

    pub(crate) fn close_delim(&self) -> Option<Delimiter> {
        match *self {
            CloseParen => Some(Delimiter::Parenthesis),
            CloseBrace => Some(Delimiter::Brace),
            CloseBracket => Some(Delimiter::Bracket),

            _ => None,
        }
    }

    pub(crate) fn is_close_delim_or_eof(&self) -> bool {
        match self {
            CloseParen | CloseBrace | CloseBracket | Eof => true,
            _ => false,
        }
    }
}

impl Token {
    pub(crate) const fn new(kind: TokenKind, span: Span) -> Self {
        Token { kind, span }
    }

    pub(crate) const fn dummy() -> Self {
        Token::new(TokenKind::Question, DUMMY_SP)
    }

    pub(crate) fn from_ast_ident(ident: sp::Ident) -> Self {
        let kind = if ident.is_raw_guess() {
            IdentKind::Raw
        } else {
            IdentKind::Normal
        };
        Token::new(Ident(ident.name, kind), ident.span)
    }

    pub(crate) fn is_range_separator(&self) -> bool {
        [DotDot, DotDotDot, DotDotEq].contains(&self.kind)
    }

    pub(crate) fn is_punct(&self) -> bool {
        match self.kind {
            Eq | Lt | Le | EqEq | Ne | Ge | Gt | AndAnd | OrOr | Bang | Tilde | Plus | Minus
            | Star | Slash | Percent | Caret | And | Or | Shl | Shr | PlusEq | MinusEq | StarEq
            | SlashEq | PercentEq | CaretEq | AndEq | OrEq | ShlEq | ShrEq | At | Dot | DotDot
            | DotDotDot | DotDotEq | Comma | Semi | Colon | PathSep | RArrow | LArrow
            | FatArrow | Pound | Dollar | Question | SingleQuote => true,

            OpenParen | CloseParen | OpenBrace | CloseBrace | OpenBracket | CloseBracket
            | Literal(..) | DocComment(..) | Ident(..) | Lifetime(..) | Eof => false,
        }
    }

    pub(crate) fn is_like_plus(&self) -> bool {
        matches!(self.kind, Plus | PlusEq)
    }

    pub(crate) fn can_begin_expr(&self) -> bool {
        match self.kind {
            Ident(name, kind) => ident_can_begin_expr(name, self.span, kind),
            OpenParen | OpenBrace | OpenBracket | Literal(..) | Bang | Minus | Star | Or | OrOr
            | And | AndAnd | DotDot | DotDotDot | DotDotEq | Lt | Shl | PathSep | Lifetime(..)
            | Pound => true,

            _ => false,
        }
    }

    pub(crate) fn can_begin_pattern(&self, or_allowed: bool) -> bool {
        match &self.kind {
            Ident(..) | OpenParen | OpenBracket | And | Minus | AndAnd | Literal(_) | DotDot
            | DotDotDot | PathSep | Lt | Shl => true,
            Or => or_allowed,

            _ => false,
        }
    }

    pub(crate) fn can_begin_type(&self) -> bool {
        match self.kind {
            Ident(name, kind) => ident_can_begin_type(name, self.span, kind),
            OpenParen | OpenBracket | Bang | Star | And | AndAnd | Question | Lifetime(..) | Lt
            | Shl | PathSep => true,
            _ => false,
        }
    }

    pub(crate) fn can_begin_const_arg(&self) -> bool {
        match self.kind {
            OpenBrace | Literal(..) | Minus => true,
            Ident(name, IdentKind::Normal) if name.is_bool_lit() => true,

            _ => false,
        }
    }

    pub(crate) fn can_begin_item(&self) -> bool {
        match self.kind {
            Ident(name, _) => [
                kw::Fn,
                kw::Use,
                kw::Struct,
                kw::Enum,
                kw::Pub,
                kw::Trait,
                kw::Extern,
                kw::Impl,
                kw::Unsafe,
                kw::Const,
                kw::Safe,
                kw::Static,
                kw::Union,
                kw::Macro,
                kw::Mod,
                kw::Type,
            ]
            .contains(&name),
            _ => false,
        }
    }

    pub(crate) fn is_lit(&self) -> bool {
        matches!(self.kind, Literal(..))
    }

    pub(crate) fn can_begin_literal_maybe_minus(&self) -> bool {
        match self.kind {
            Literal(..) | Minus => true,
            Ident(name, IdentKind::Normal) if name.is_bool_lit() => true,

            _ => false,
        }
    }

    pub(crate) fn can_begin_string_literal(&self) -> bool {
        match self.kind {
            Literal(..) => true,

            _ => false,
        }
    }

    #[inline]
    pub(crate) fn ident(&self) -> Option<(sp::Ident, IdentKind)> {
        match self.kind {
            Ident(name, kind) => Some((sp::Ident::new(name, self.span), kind)),

            _ => None,
        }
    }

    #[inline]
    pub(crate) fn lifetime(&self) -> Option<(sp::Ident, IdentKind)> {
        match self.kind {
            Lifetime(name, kind) => Some((sp::Ident::new(name, self.span), kind)),

            _ => None,
        }
    }

    pub(crate) fn is_ident(&self) -> bool {
        self.ident().is_some()
    }

    pub(crate) fn is_lifetime(&self) -> bool {
        self.lifetime().is_some()
    }

    pub(crate) fn is_ident_named(&self, name: Symbol) -> bool {
        self.ident().is_some_and(|(ident, _)| ident.name == name)
    }

    pub(crate) fn is_mutability(&self) -> bool {
        self.is_keyword(kw::Mut) || self.is_keyword(kw::Const)
    }

    pub(crate) fn is_qpath_start(&self) -> bool {
        matches!(self.kind, Lt | Shl)
    }

    pub(crate) fn is_path_start(&self) -> bool {
        self.kind == PathSep
            || self.is_qpath_start()
            || self.is_path_segment_keyword()
            || self.is_non_reserved_ident()
    }

    pub(crate) fn is_keyword(&self, kw: Symbol) -> bool {
        self.non_raw_ident().is_some_and(|id| id.name == kw)
    }

    pub(crate) fn is_path_segment_keyword(&self) -> bool {
        self.non_raw_ident()
            .is_some_and(sp::Ident::is_path_segment_keyword)
    }

    pub(crate) fn is_reserved_ident(&self) -> bool {
        self.non_raw_ident().is_some_and(sp::Ident::is_reserved)
    }

    pub(crate) fn is_non_reserved_ident(&self) -> bool {
        self.non_reserved_ident().is_some()
    }

    pub(crate) fn non_reserved_ident(&self) -> Option<sp::Ident> {
        self.ident()
            .filter(|&(id, kind)| kind == IdentKind::Raw || !id.is_reserved())
            .map(|(id, _)| id)
    }

    pub(crate) fn non_raw_ident(&self) -> Option<sp::Ident> {
        match self.ident() {
            Some((id, IdentKind::Normal)) => Some(id),
            _ => None,
        }
    }

    pub(crate) fn is_bool_lit(&self) -> bool {
        self.non_raw_ident().is_some_and(|id| id.name.is_bool_lit())
    }

    pub(crate) fn is_numeric_lit(&self) -> bool {
        matches!(
            self.kind,
            Literal(Lit {
                kind: LitKind::Integer,
                ..
            }) | Literal(Lit {
                kind: LitKind::Float,
                ..
            })
        )
    }

    pub(crate) fn is_integer_lit(&self) -> bool {
        matches!(
            self.kind,
            Literal(Lit {
                kind: LitKind::Integer,
                ..
            })
        )
    }

    pub(crate) fn glue(&self, joint: &Token) -> Option<Token> {
        let kind = match (&self.kind, &joint.kind) {
            (Eq, Eq) => EqEq,
            (Eq, Gt) => FatArrow,
            (Eq, _) => return None,

            (Lt, Eq) => Le,
            (Lt, Lt) => Shl,
            (Lt, Le) => ShlEq,
            (Lt, Minus) => LArrow,
            (Lt, _) => return None,

            (Gt, Eq) => Ge,
            (Gt, Gt) => Shr,
            (Gt, Ge) => ShrEq,
            (Gt, _) => return None,

            (Bang, Eq) => Ne,
            (Bang, _) => return None,

            (Plus, Eq) => PlusEq,
            (Plus, _) => return None,

            (Minus, Eq) => MinusEq,
            (Minus, Gt) => RArrow,
            (Minus, _) => return None,

            (Star, Eq) => StarEq,
            (Star, _) => return None,

            (Slash, Eq) => SlashEq,
            (Slash, _) => return None,

            (Percent, Eq) => PercentEq,
            (Percent, _) => return None,

            (Caret, Eq) => CaretEq,
            (Caret, _) => return None,

            (And, Eq) => AndEq,
            (And, And) => AndAnd,
            (And, _) => return None,

            (Or, Eq) => OrEq,
            (Or, Or) => OrOr,
            (Or, _) => return None,

            (Shl, Eq) => ShlEq,
            (Shl, _) => return None,

            (Shr, Eq) => ShrEq,
            (Shr, _) => return None,

            (Dot, Dot) => DotDot,
            (Dot, DotDot) => DotDotDot,
            (Dot, _) => return None,

            (DotDot, Dot) => DotDotDot,
            (DotDot, Eq) => DotDotEq,
            (DotDot, _) => return None,

            (Colon, Colon) => PathSep,
            (Colon, _) => return None,

            (SingleQuote, Ident(name, kind)) => {
                Lifetime(Symbol::intern(&format!("'{name}")), *kind)
            }
            (SingleQuote, _) => return None,

            (
                Le | EqEq | Ne | Ge | AndAnd | OrOr | Tilde | PlusEq | MinusEq | StarEq | SlashEq
                | PercentEq | CaretEq | AndEq | OrEq | ShlEq | ShrEq | At | DotDotDot | DotDotEq
                | Comma | Semi | PathSep | RArrow | LArrow | FatArrow | Pound | Dollar | Question
                | OpenParen | CloseParen | OpenBrace | CloseBrace | OpenBracket | CloseBracket
                | Literal(..) | Ident(..) | Lifetime(..) | DocComment(..) | Eof,
                _,
            ) => {
                return None;
            }
        };

        Some(Token::new(kind, self.span.to(joint.span)))
    }
}

impl PartialEq<TokenKind> for Token {
    #[inline]
    fn eq(&self, rhs: &TokenKind) -> bool {
        self.kind == *rhs
    }
}
