#[derive(Debug, Default)]
pub(crate) struct RangeSet(Vec<(u32, u32)>);

impl RangeSet {
    pub(crate) fn add(&mut self, start: u32, end: u32) {
        if start >= end {
            return;
        }
        let from = self.0.partition_point(|range| range.1 < start);
        let to = self.0.partition_point(|range| range.0 <= end);
        let mut merged = (start, end);
        for range in self.0.iter().take(to.max(from)).skip(from) {
            merged = (merged.0.min(range.0), merged.1.max(range.1));
        }
        drop(self.0.splice(from..to.max(from), [merged]));
    }

    #[must_use]
    pub(crate) fn encloses(&self, start: u32, end: u32) -> bool {
        let next = self.0.partition_point(|range| range.0 <= start);
        let before = next.checked_sub(1).and_then(|at| self.0.get(at));
        before.is_some_and(|range| range.1 >= end)
    }

    #[must_use]
    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub(crate) fn as_slice(&self) -> &[(u32, u32)] {
        &self.0
    }

    #[must_use]
    pub(crate) fn gaps(&self, start: u32, end: u32) -> Vec<(u32, u32)> {
        let mut gaps = Vec::new();
        let mut at = start;
        for range in &self.0 {
            if range.0 > at && at < end {
                gaps.push((at, range.0.min(end)));
            }
            at = at.max(range.1);
        }
        if at < end {
            gaps.push((at, end));
        }
        gaps
    }
}
