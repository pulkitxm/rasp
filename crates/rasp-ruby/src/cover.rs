use std::collections::BTreeMap;

use crate::source::Range;

#[derive(Debug, Default)]
pub(crate) struct Cover {
    ends: BTreeMap<usize, usize>,
}

impl Cover {
    pub(crate) fn insert(&mut self, begin: usize, end: usize) {
        if self.contains(begin, end) {
            return;
        }
        let hidden = self
            .ends
            .range(begin..)
            .take_while(|(_, last)| **last <= end);
        let hidden: Vec<usize> = hidden.map(|(first, _)| *first).collect();
        for first in hidden {
            self.ends.remove(&first);
        }
        self.ends.insert(begin, end);
    }

    pub(crate) fn contains(&self, begin: usize, end: usize) -> bool {
        let nearest = self.ends.range(..=begin).next_back();
        nearest.is_some_and(|(_, last)| *last >= end)
    }

    pub(crate) fn contains_range(&self, range: Range<'_>) -> bool {
        self.contains(range.begin_pos(), range.end_pos())
    }
}

impl<'a> FromIterator<Range<'a>> for Cover {
    fn from_iter<T: IntoIterator<Item = Range<'a>>>(ranges: T) -> Self {
        let mut cover = Self::default();
        for range in ranges {
            cover.insert(range.begin_pos(), range.end_pos());
        }
        cover
    }
}

#[cfg(test)]
mod tests {
    use super::Cover;

    #[test]
    fn a_range_is_covered_only_by_a_single_range_around_it() {
        let ranges = [
            (5, 9),
            (2, 4),
            (3, 8),
            (3, 6),
            (12, 12),
            (1, 3),
            (0, 1),
            (5, 10),
        ];
        let mut cover = Cover::default();
        for count in 0..=ranges.len() {
            for begin in 0..14 {
                for end in begin..14 {
                    let known = &ranges[..count];
                    let expected = known.iter().any(|&(a, b)| a <= begin && end <= b);
                    assert_eq!(
                        cover.contains(begin, end),
                        expected,
                        "{count} {begin} {end}"
                    );
                }
            }
            if let Some(&(begin, end)) = ranges.get(count) {
                cover.insert(begin, end);
            }
        }
    }
}
