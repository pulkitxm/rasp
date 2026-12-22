use std::fmt;
use std::ops::{Add, Sub};

pub(crate) use crate::syntax::session::Edition;
pub(crate) use crate::syntax::symbol::{Ident, Symbol, kw, sym};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BytePos(pub(crate) u32);

impl BytePos {
    pub(crate) fn from_usize(position: usize) -> Self {
        Self(u32::try_from(position).unwrap_or(u32::MAX))
    }

    pub(crate) fn to_usize(self) -> usize {
        self.0 as usize
    }
}

impl Add for BytePos {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

impl Sub for BytePos {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Span {
    lo: BytePos,
    hi: BytePos,
}

pub(crate) const DUMMY_SP: Span = Span {
    lo: BytePos(0),
    hi: BytePos(0),
};

impl Span {
    pub(crate) fn new(lo: BytePos, hi: BytePos) -> Self {
        if lo <= hi {
            Self { lo, hi }
        } else {
            Self { lo: hi, hi: lo }
        }
    }

    pub(crate) fn lo(self) -> BytePos {
        self.lo
    }

    pub(crate) fn hi(self) -> BytePos {
        self.hi
    }

    pub(crate) fn with_lo(self, lo: BytePos) -> Self {
        Self::new(lo, self.hi)
    }

    pub(crate) fn with_hi(self, hi: BytePos) -> Self {
        Self::new(self.lo, hi)
    }

    pub(crate) fn is_dummy(self) -> bool {
        self == DUMMY_SP
    }

    pub(crate) fn is_empty(self) -> bool {
        self.lo == self.hi
    }

    pub(crate) fn shrink_to_lo(self) -> Self {
        Self::new(self.lo, self.lo)
    }

    pub(crate) fn shrink_to_hi(self) -> Self {
        Self::new(self.hi, self.hi)
    }

    pub(crate) fn contains(self, other: Self) -> bool {
        self.lo <= other.lo && other.hi <= self.hi
    }

    pub(crate) fn to(self, end: Self) -> Self {
        Self::new(self.lo.min(end.lo), self.hi.max(end.hi))
    }

    pub(crate) fn between(self, end: Self) -> Self {
        Self::new(self.hi, end.lo)
    }

    pub(crate) fn until(self, end: Self) -> Self {
        Self::new(self.lo, end.lo)
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.lo.0, self.hi.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Spanned<T> {
    pub(crate) node: T,
    pub(crate) span: Span,
}

pub(crate) fn respan<T>(span: Span, node: T) -> Spanned<T> {
    Spanned { node, span }
}
