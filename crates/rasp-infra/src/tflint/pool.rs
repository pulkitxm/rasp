use std::cell::{Cell, OnceCell};

const CHUNKS: usize = 40;

#[derive(Debug)]
pub(super) struct Pool<T> {
    chunks: Vec<OnceCell<Vec<OnceCell<T>>>>,
    used: Cell<usize>,
}

fn empty<T>(count: usize) -> Vec<OnceCell<T>> {
    std::iter::repeat_with(OnceCell::new).take(count).collect()
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self {
            chunks: empty(CHUNKS),
            used: Cell::new(1),
        }
    }
}

impl<T> Pool<T> {
    pub(super) fn add(&self, value: T) -> Option<&T> {
        let used = self.used.get();
        let level = used.ilog2();
        let size = 1_usize << level;
        let chunk = self.chunks.get(usize::try_from(level).ok()?)?;
        let cell = chunk.get_or_init(|| empty(size)).get(used - size)?;
        self.used.set(used + 1);
        Some(cell.get_or_init(|| value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_value_in_place() {
        let pool = Pool::default();
        let kept: Vec<&String> = (0..1000)
            .filter_map(|index: usize| pool.add(index.to_string()))
            .collect();
        assert_eq!(kept.len(), 1000);
        assert!(
            kept.iter()
                .enumerate()
                .all(|(at, text)| **text == at.to_string())
        );
    }
}
