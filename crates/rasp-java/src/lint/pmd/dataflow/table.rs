use std::collections::HashSet;
use std::rc::Rc;

const CHUNK: usize = 16;
const MOST_PAIRS: usize = 256;

type Chunk = Rc<[Option<Definition>; CHUNK]>;

#[derive(Debug, Clone, Default)]
pub struct Definition {
    pub values: Rc<[u32]>,
    pub has_initial_value: bool,
    pub is_unknown: bool,
}

impl Definition {
    pub fn merge(&mut self, other: &Self) {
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

#[derive(Debug, Clone, Default)]
pub struct Table {
    chunks: Rc<Vec<Option<Chunk>>>,
    count: usize,
}

impl Table {
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn get(&self, slot: usize) -> Option<&Definition> {
        let chunk = self.chunks.get(slot / CHUNK)?.as_ref()?;
        chunk.get(slot % CHUNK)?.as_ref()
    }

    pub fn changed<'t>(
        &'t self,
        base: &'t Self,
    ) -> impl Iterator<Item = (usize, &'t Definition)> {
        let chunks = self.chunks.iter().enumerate();
        chunks
            .filter_map(|(index, chunk)| {
                let chunk = chunk.as_ref()?;
                let old = base.chunks.get(index).and_then(Option::as_ref);
                let is_same = old.is_some_and(|old| Rc::ptr_eq(chunk, old));
                (!is_same).then_some((index, chunk))
            })
            .flat_map(|(index, chunk)| {
                chunk.iter().enumerate().filter_map(move |(place, found)| {
                    Some((index * CHUNK + place, found.as_ref()?))
                })
            })
    }

    pub fn insert(&mut self, slot: usize, definition: Definition) -> Option<Definition> {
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

    pub fn remove(&mut self, slot: usize) {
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

    pub fn merge(&mut self, other: &Self) {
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
            match into {
                Some(into) => self.count += merge_chunk(into, from),
                None => {
                    self.count += from.iter().flatten().count();
                    *into = Some(Rc::clone(from));
                }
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
