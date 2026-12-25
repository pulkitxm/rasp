/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::bug;

pub(crate) trait Count: Sized {
    #[must_use]
    fn plus(self, other: Self) -> Self;

    #[must_use]
    fn times(self, other: Self) -> Self;

    #[track_caller]
    #[must_use]
    fn minus(self, other: Self) -> Self;
}

macro_rules! counts {
    ($($number:ty),+) => {$(
        impl Count for $number {
            #[inline]
            fn plus(self, other: Self) -> Self {
                self.saturating_add(other)
            }

            #[inline]
            fn times(self, other: Self) -> Self {
                self.saturating_mul(other)
            }

            #[inline]
            fn minus(self, other: Self) -> Self {
                if let Some(rest) = self.checked_sub(other) {
                    return rest;
                }
                bug::report();
                0
            }
        }
    )+};
}

counts!(usize, u32);
