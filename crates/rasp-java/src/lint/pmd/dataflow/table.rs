use std::collections::HashSet;
use std::rc::Rc;

const CHUNK: usize = 16;
const MOST_PAIRS: usize = 256;

type Chunk = Rc<[Option<Definition>; CHUNK]>;

#[derive(Debug, Clone, Default)]
pub(super) struct Definition {
    pub values: Rc<[u32]>,
    pub has_initial_value: bool,
    pub is_unknown: bool,
}

impl Definition {
    pub(super) fn merge(&mut self, other: &Self) {
        self.has_initial_value |= other.has_initial_value;
        self.is_unknown |= other.is_unknown;
        if Rc::ptr_eq(&self.values, &other.values) || other.values.is_empty() {
            return;
        }
        if self.values.is_empty() {
            self.values = Rc::clone(&other.values);
            return;
        }
        let added = missing(&self.values, &other.values);
        if !added.is_empty() {
            self.values = self.values.iter().copied().chain(added).collect();
        }
    }
}

fn missing(known: &[u32], other: &[u32]) -> Vec<u32> {
    if known.len().saturating_mul(other.len()) <= MOST_PAIRS {
        let is_new = |value: &&u32| !known.contains(value);
        return other.iter().filter(is_new).copied().collect();
    }
    let known: HashSet<u32> = known.iter().copied().collect();
    let is_new = |value: &&u32| !known.contains(value);
    other.iter().filter(is_new).copied().collect()
}

#[expect(
    clippy::rc_buffer,
    reason = "the buffer is shared once built and never changed"
)]
#[derive(Debug, Clone, Default)]
pub(super) struct Table {
    chunks: Rc<Vec<Option<Chunk>>>,
    count: usize,
}

impl Table {
    pub(super) const fn is_empty(&self) -> bool {
        self.count == 0
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn get(&self, slot: usize) -> Option<&Definition> {
        let chunk = self.chunks.get(slot / CHUNK)?.as_ref()?;
        chunk.get(slot % CHUNK)?.as_ref()
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn insert(&mut self, slot: usize, definition: Definition) -> Option<Definition> {
        let chunks = Rc::make_mut(&mut self.chunks);
        let index = slot / CHUNK;
        if chunks.len() <= index {
            chunks.resize(index + 1, None);
        }
        let chunk = chunks.get_mut(index)?.get_or_insert_with(Chunk::default);
        let place = Rc::make_mut(chunk).get_mut(slot % CHUNK)?;
        let previous = place.replace(definition);
        self.count += usize::from(previous.is_none());
        previous
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn remove(&mut self, slot: usize) {
        if self.get(slot).is_none() {
            return;
        }
        let chunk = Rc::make_mut(&mut self.chunks).get_mut(slot / CHUNK);
        if let Some(Some(chunk)) = chunk
            && let Some(place) = Rc::make_mut(chunk).get_mut(slot % CHUNK)
        {
            *place = None;
            self.count -= 1;
        }
    }

    pub(super) fn merge(&mut self, other: &Self) {
        if Rc::ptr_eq(&self.chunks, &other.chunks) || other.is_empty() {
            return;
        }
        if self.is_empty() {
            self.clone_from(other);
            return;
        }
        let chunks = Rc::make_mut(&mut self.chunks);
        if chunks.len() < other.chunks.len() {
            chunks.resize(other.chunks.len(), None);
        }
        for (into, from) in chunks.iter_mut().zip(other.chunks.iter()) {
            let Some(from) = from else {
                continue;
            };
            if let Some(into) = into {
                self.count += merge_chunk(into, from);
            } else {
                self.count += from.iter().flatten().count();
                *into = Some(Rc::clone(from));
            }
        }
    }
}

fn merge_chunk(into: &mut Chunk, from: &Chunk) -> usize {
    if Rc::ptr_eq(into, from) {
        return 0;
    }
    let mut added = 0;
    for (into, from) in Rc::make_mut(into).iter_mut().zip(from.iter()) {
        match (into.as_mut(), from) {
            (Some(into), Some(from)) => into.merge(from),
            (None, Some(from)) => {
                *into = Some(from.clone());
                added += 1;
            }
            (_, None) => {}
        }
    }
    added
}
