/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use std::ops::Range;

use crate::count::Count;

#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    base: usize,
    is_parsed: bool,
    splits: Vec<usize>,
    leading_pipes: Vec<usize>,
    macros: Vec<Range<usize>>,
}

impl Marks {
    pub(crate) fn split(&mut self, at: usize) {
        self.splits.push(at);
    }

    pub(crate) fn leading_pipe(&mut self, at: usize) {
        self.leading_pipes.push(at);
    }

    pub(crate) fn tokens_of_macro(&mut self, range: Range<usize>) {
        self.macros.push(range);
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.splits.extend(other.splits);
        self.leading_pipes.extend(other.leading_pipes);
        self.macros.extend(other.macros);
    }

    pub(crate) fn of(mut self, text: &str) -> Self {
        self.base = text.as_ptr().addr();
        self.is_parsed = true;
        self.splits.sort_unstable();
        self.leading_pipes.sort_unstable();
        self.macros.sort_unstable_by_key(|range| range.start);
        self.macros.dedup_by(|inner, outer| inner.end <= outer.end);
        self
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

    pub(crate) fn is_leading_pipe(&self, token: &str) -> bool {
        self.leading_pipes
            .binary_search(&self.offset(token))
            .is_ok()
    }

    fn offset(&self, token: &str) -> usize {
        token.as_ptr().addr().wrapping_sub(self.base)
    }
}
