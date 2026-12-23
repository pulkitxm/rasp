use std::cell::Cell;

#[derive(Debug, Default)]
pub struct Offsets {
    keys: Vec<u32>,
    starts: Vec<u32>,
    shifts: Vec<u32>,
    shifted: bool,
    misses: Cell<usize>,
}

impl Offsets {
    pub fn new(keys: Vec<u32>, starts: Vec<u32>) -> Self {
        Self {
            shifts: Vec::new(),
            keys,
            starts,
            shifted: false,
            misses: Cell::new(0),
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub const fn memory(&self) -> usize {
        (self.keys.capacity() + self.starts.capacity() + self.shifts.capacity()) * size_of::<u32>()
    }

    pub fn is_stale(&self) -> bool {
        self.keys.is_empty() || self.misses.get() > self.keys.len()
    }

    pub fn key(&self, node: usize) -> Option<u32> {
        let key = self.keys.get(node).copied().filter(|key| *key > 0);
        if key.is_none() {
            self.misses.set(self.misses.get() + 1);
        }
        key
    }

    pub fn has(&self, node: usize) -> bool {
        self.keys.get(node).is_some_and(|key| *key > 0)
    }

    pub fn forget(&mut self, node: usize) {
        if let Some(key) = self.keys.get_mut(node) {
            *key = 0;
        }
    }

    pub fn shift(&mut self, key: u32, by: u32) {
        if !self.shifted {
            self.shifts = vec![0; self.starts.len() + 1];
            self.shifted = true;
        }
        let mut at = key as usize;
        while let Some(shift) = self.shifts.get_mut(at) {
            *shift = shift.wrapping_add(by);
            at += at.isolate_lowest_one();
        }
    }

    pub fn start(&self, node: usize) -> Option<u32> {
        let key = self.key(node)? as usize;
        let mut start = *self.starts.get(key.checked_sub(1)?)?;
        if self.shifted {
            let mut at = key;
            while at > 0 {
                start = start.wrapping_add(*self.shifts.get(at)?);
                at &= at.wrapping_sub(1);
            }
        }
        Some(start)
    }
}
