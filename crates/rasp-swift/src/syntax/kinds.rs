use super::SyntaxKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds {
    low: u64,
    high: u64,
}

impl Kinds {
    pub const ALL: Self = Self {
        low: u64::MAX,
        high: u64::MAX,
    };
    pub const NONE: Self = Self { low: 0, high: 0 };
    pub const SEMICOLON: Self = Self::one(SyntaxKind::Token);

    pub const fn one(kind: SyntaxKind) -> Self {
        let bit = kind as usize % 128;
        if bit < 64 {
            Self {
                low: 1 << bit,
                high: 0,
            }
        } else {
            Self {
                low: 0,
                high: 1 << (bit - 64),
            }
        }
    }

    pub const fn of(mut kinds: &[SyntaxKind]) -> Self {
        let mut all = Self::NONE;
        while let Some((kind, rest)) = kinds.split_first() {
            all = all.with(Self::one(*kind));
            kinds = rest;
        }
        all
    }

    pub const fn with(self, other: Self) -> Self {
        Self {
            low: self.low | other.low,
            high: self.high | other.high,
        }
    }

    pub const fn may_share(self, other: Self) -> bool {
        self.low & other.low != 0 || self.high & other.high != 0
    }
}
