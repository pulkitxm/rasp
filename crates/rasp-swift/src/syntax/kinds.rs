use super::SyntaxKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds([u64; 2]);

impl Kinds {
    pub const ALL: Self = Self([u64::MAX; 2]);
    pub const NONE: Self = Self([0; 2]);
    pub const SEMICOLON: Self = Self::one(SyntaxKind::Token);

    pub const fn one(kind: SyntaxKind) -> Self {
        let bit = kind as usize % 128;
        let mut words = [0; 2];
        words[bit / 64] = 1 << (bit % 64);
        Self(words)
    }

    pub const fn of(kinds: &[SyntaxKind]) -> Self {
        let mut all = Self::NONE;
        let mut index = 0;
        while index < kinds.len() {
            all = all.with(Self::one(kinds[index]));
            index += 1;
        }
        all
    }

    pub const fn with(self, other: Self) -> Self {
        Self([self.0[0] | other.0[0], self.0[1] | other.0[1]])
    }

    pub const fn may_share(self, other: Self) -> bool {
        self.0[0] & other.0[0] != 0 || self.0[1] & other.0[1] != 0
    }
}
