#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub(super) struct Text {
    pub(super) value: String,
    places: Vec<(usize, usize)>,
}

impl Text {
    pub(super) fn push(&mut self, piece: &str, at: usize) {
        let from = self.value.len();
        let follows = self
            .places
            .last()
            .is_some_and(|(start, place)| at == place + (from - start));
        if !follows && !piece.is_empty() {
            self.places.push((from, at));
        }
        self.value.push_str(piece);
    }

    pub(super) fn append(&mut self, other: &Self) {
        let from = self.value.len();
        self.value.push_str(&other.value);
        let moved = other.places.iter().map(|(start, at)| (from + start, *at));
        self.places.extend(moved);
    }

    pub(super) fn place(&self, offset: usize) -> Option<usize> {
        let after = self.places.partition_point(|(start, _)| *start <= offset);
        let (start, at) = self.places.get(after.checked_sub(1)?)?;
        Some(at + (offset - start))
    }
}
