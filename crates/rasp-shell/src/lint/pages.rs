use std::rc::Rc;

const BITS: usize = 5;
const SIZE: usize = 1 << BITS;

type Page<T> = Rc<[Option<T>; SIZE]>;

#[derive(Clone)]
pub(super) struct Pages<T> {
    pages: Vec<Option<Page<T>>>,
}

impl<T> Default for Pages<T> {
    fn default() -> Self {
        Self { pages: Vec::new() }
    }
}

impl<T: Copy> Pages<T> {
    pub(super) fn get(&self, at: usize) -> Option<T> {
        let page = self.pages.get(at >> BITS)?.as_ref()?;
        page.get(at % SIZE).copied().flatten()
    }

    pub(super) fn replace(&mut self, at: usize, value: Option<T>) -> Option<T> {
        let page = at >> BITS;
        if self.pages.len() <= page {
            if value.is_none() {
                return None;
            }
            self.pages.resize(page + 1, None);
        }
        let page = self.pages.get_mut(page)?;
        let page = page.get_or_insert_with(|| Rc::new([None; SIZE]));
        let slot = Rc::make_mut(page).get_mut(at % SIZE)?;
        std::mem::replace(slot, value)
    }

    pub(super) fn insert(&mut self, at: usize, value: T) {
        _ = self.replace(at, Some(value));
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, T)> {
        self.pages.iter().enumerate().flat_map(|(page, slots)| {
            slots
                .iter()
                .flat_map(|slots| slots.iter())
                .enumerate()
                .filter_map(move |(at, value)| Some(((page << BITS) + at, (*value)?)))
        })
    }

    pub(super) fn changed(&self, other: &Self) -> Vec<usize> {
        let mut found = Vec::new();
        for page in 0..self.pages.len().max(other.pages.len()) {
            let ours = self.pages.get(page).and_then(Option::as_ref);
            let theirs = other.pages.get(page).and_then(Option::as_ref);
            let shared = match (ours, theirs) {
                (Some(ours), Some(theirs)) => Rc::ptr_eq(ours, theirs),
                (None, None) => true,
                _ => false,
            };
            if shared {
                continue;
            }
            found.extend(
                (0..SIZE)
                    .map(|at| (page << BITS) + at)
                    .filter(|at| self.get(*at).is_some() || other.get(*at).is_some()),
            );
        }
        found
    }
}
