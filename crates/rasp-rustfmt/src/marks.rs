/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use std::ops::Range;

use crate::count::Count;

#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    base: usize,
    is_parsed: bool,
    splits: Vec<usize>,
    optional: Vec<usize>,
    singles: Vec<usize>,
    closures: Vec<usize>,
    macros: Vec<Range<usize>>,
}

impl Marks {
    pub(crate) fn split(&mut self, at: usize) {
        self.splits.push(at);
    }

    pub(crate) fn optional(&mut self, at: usize) {
        self.optional.push(at);
    }

    pub(crate) fn single(&mut self, at: usize) {
        self.singles.push(at);
    }

    pub(crate) fn closure(&mut self, at: usize) {
        self.closures.push(at);
    }

    pub(crate) fn tokens_of_macro(&mut self, range: Range<usize>) {
        self.macros.push(range);
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.splits.extend(other.splits);
        self.optional.extend(other.optional);
        self.singles.extend(other.singles);
        self.closures.extend(other.closures);
        self.macros.extend(other.macros);
    }

    pub(crate) fn of(mut self, text: &str) -> Self {
        self.base = text.as_ptr().addr();
        self.is_parsed = true;
        self.singles.sort_unstable();
        self.closures.sort_unstable();
        self
    }

    pub(crate) fn is_parsed(&self) -> bool {
        self.is_parsed
    }

    pub(crate) fn knows(&self, token: &str) -> bool {
        let at = self.offset(token);
        let next = self.macros.partition_point(|range| range.start <= at);
        let around = next.checked_sub(1).and_then(|index| self.macros.get(index));
        self.is_parsed && around.is_none_or(|range| !range.contains(&at))
    }

    pub(crate) fn splits_after(&self, token: &str) -> bool {
        let end = self.offset(token).plus(token.len());
        self.splits.binary_search(&end).is_ok()
    }

    pub(crate) fn is_optional(&self, token: &str) -> bool {
        self.optional.binary_search(&self.offset(token)).is_ok()
    }

    pub(crate) fn is_single(&self, open: &str) -> bool {
        self.singles.binary_search(&self.offset(open)).is_ok()
    }

    pub(crate) fn opens_closure(&self, bar: &str) -> bool {
        self.closures.binary_search(&self.offset(bar)).is_ok()
    }

    fn offset(&self, token: &str) -> usize {
        token.as_ptr().addr().wrapping_sub(self.base)
    }
}
