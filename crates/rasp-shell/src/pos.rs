const OFFSET_MAX: u32 = u32::MAX - 11;
const COL_BITS: u32 = 14;
const COL_MAX: u32 = (1 << COL_BITS) - 1;
const LINE_MAX: u32 = (1 << (32 - COL_BITS)) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pos {
    offs: u32,
    line_col: u32,
}

impl Pos {
    pub const NONE: Self = Self {
        offs: 0,
        line_col: 0,
    };

    #[must_use]
    pub const fn new(offset: u32, line: u32, col: u32) -> Self {
        let offs = if offset > OFFSET_MAX {
            OFFSET_MAX
        } else {
            offset
        };
        let line = if line > LINE_MAX { 0 } else { line };
        let col = if col > COL_MAX { 0 } else { col };
        Self {
            offs,
            line_col: (line << COL_BITS) | col,
        }
    }

    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offs
    }

    #[must_use]
    pub const fn line(self) -> u32 {
        self.line_col >> COL_BITS
    }

    #[must_use]
    pub const fn col(self) -> u32 {
        self.line_col & COL_MAX
    }

    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.offs != 0 || self.line_col != 0
    }

    #[must_use]
    pub const fn after(self, other: Self) -> bool {
        self.is_valid() && self.offs > other.offs
    }

    #[must_use]
    pub fn add_col(self, count: i32) -> Self {
        if !self.is_valid() {
            return self;
        }
        let offs = self.offs.saturating_add_signed(count).min(OFFSET_MAX);
        let col = match self.col() {
            0 => 0,
            col => match col.checked_add_signed(count) {
                Some(col) if (1..=COL_MAX).contains(&col) => col,
                _ => 0,
            },
        };
        Self {
            offs,
            line_col: (self.line_col & !COL_MAX) | col,
        }
    }

    #[must_use]
    pub fn add_len(self, len: usize) -> Self {
        self.add_col(i32::try_from(len).unwrap_or(i32::MAX))
    }

    #[must_use]
    pub const fn max(self, other: Self) -> Self {
        if other.after(self) { other } else { self }
    }
}

impl std::fmt::Display for Pos {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, part) in [self.line(), self.col()].into_iter().enumerate() {
            if at > 0 {
                f.write_str(":")?;
            }
            if part == 0 {
                f.write_str("?")?;
            } else {
                write!(f, "{part}")?;
            }
        }
        Ok(())
    }
}
