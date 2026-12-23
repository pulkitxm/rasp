use crate::ast::Id;
use std::ops::{Index, IndexMut, Range};

pub(crate) trait Key: Copy {
    fn at(self) -> usize;
}

impl Key for usize {
    fn at(self) -> usize {
        self
    }
}

impl Key for u32 {
    fn at(self) -> usize {
        self as usize
    }
}

impl Key for Id {
    fn at(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arena<T>(Vec<T>);

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> From<Vec<T>> for Arena<T> {
    fn from(items: Vec<T>) -> Self {
        Self(items)
    }
}

impl<T> FromIterator<T> for Arena<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Self(items.into_iter().collect())
    }
}

impl<'a, T> IntoIterator for &'a Arena<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Arena<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<K: Key, T> Index<K> for Arena<T> {
    type Output = T;

    #[expect(
        clippy::indexing_slicing,
        reason = "a key is only made by the structure that owns the arena it reads"
    )]
    fn index(&self, key: K) -> &T {
        &self.0[key.at()]
    }
}

impl<K: Key, T> IndexMut<K> for Arena<T> {
    #[expect(
        clippy::indexing_slicing,
        reason = "a key is only made by the structure that owns the arena it reads"
    )]
    fn index_mut(&mut self, key: K) -> &mut T {
        &mut self.0[key.at()]
    }
}

impl<T> Arena<T> {
    pub(crate) fn pop(&mut self) -> Option<T> {
        self.0.pop()
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub(crate) fn into_iter(self) -> std::vec::IntoIter<T> {
        self.0.into_iter()
    }

    pub(crate) fn find_mut<K: Key>(&mut self, key: K) -> Option<&mut T> {
        self.0.get_mut(key.at())
    }

    pub(crate) fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.0.iter_mut()
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) const fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn push(&mut self, item: T) {
        self.0.push(item);
    }

    pub(crate) fn find<K: Key>(&self, key: K) -> Option<&T> {
        self.0.get(key.at())
    }

    pub(crate) fn last(&self) -> Option<&T> {
        self.0.last()
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.0.iter()
    }

    pub(crate) fn partition_point(&self, is_before: impl FnMut(&T) -> bool) -> usize {
        self.0.partition_point(is_before)
    }

    pub(crate) fn extend_from_slice(&mut self, items: &[T])
    where
        T: Clone,
    {
        self.0.extend_from_slice(items);
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "a range is only made from the length of the arena it reads"
    )]
    pub(crate) fn part<K: Key>(&self, range: Range<K>) -> &[T] {
        &self.0[range.start.at()..range.end.at()]
    }
}
