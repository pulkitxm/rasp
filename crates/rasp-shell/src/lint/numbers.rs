#[derive(Clone, Default)]
pub(super) struct Numbers(Vec<u64>);

impl Numbers {
    pub(super) fn insert(&mut self, number: u32) {
        let (at, bit) = place(number);
        if self.0.len() <= at {
            self.0.resize(at + 1, 0);
        }
        if let Some(word) = self.0.get_mut(at) {
            *word |= bit;
        }
    }

    pub(super) fn remove(&mut self, number: u32) {
        let (at, bit) = place(number);
        if let Some(word) = self.0.get_mut(at) {
            *word &= !bit;
        }
    }

    pub(super) fn contains(&self, number: u32) -> bool {
        let (at, bit) = place(number);
        self.0.get(at).is_some_and(|word| word & bit != 0)
    }

    pub(super) fn extend(&mut self, other: &Self) {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        for (word, more) in self.0.iter_mut().zip(&other.0) {
            *word |= more;
        }
    }

    pub(super) fn is_within(&self, other: &Self) -> bool {
        let words = other.0.iter().copied().chain(std::iter::repeat(0));
        self.0.iter().zip(words).all(|(word, all)| word & !all == 0)
    }

    pub(super) fn shares_none_with(&self, other: &Self) -> bool {
        let mut words = self.0.iter().zip(&other.0);
        words.all(|(word, other)| word & other == 0)
    }
}

const fn place(number: u32) -> (usize, u64) {
    ((number >> 6) as usize, 1 << (number & 63))
}

#[cfg(test)]
mod tests {
    use super::Numbers;

    fn numbers(all: &[u32]) -> Numbers {
        let mut found = Numbers::default();
        for number in all {
            found.insert(*number);
        }
        found
    }

    #[test]
    fn numbers_are_kept_and_compared() {
        let (small, mut large) = (numbers(&[0, 63]), numbers(&[0, 63, 64, 200]));
        assert!(small.is_within(&large));
        assert!(!large.is_within(&small));
        assert!(numbers(&[1, 300]).shares_none_with(&large));
        assert!(!small.shares_none_with(&large));
        large.remove(64);
        large.remove(1000);
        assert!(!large.contains(64) && large.contains(200) && !large.contains(1000));
        let mut both = small;
        both.extend(&large);
        assert!(large.is_within(&both) && both.is_within(&large));
    }
}
