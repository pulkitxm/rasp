use std::cell::Cell;
use std::rc::Rc;

const BASE: usize = 64_000_000;
pub(crate) const REPORT: usize = 256;
const PER_BYTE: usize = 256;

pub(crate) const EXHAUSTED: &str = "this workflow is too large to check completely. its aliases, lists and expressions expand to more work than one file may take, so findings may be missing";

#[derive(Debug, Clone)]
pub(crate) struct Budget {
    left: Rc<Cell<usize>>,
}

impl Budget {
    pub(crate) fn new(source_length: usize) -> Self {
        let units = source_length.saturating_mul(PER_BYTE).saturating_add(BASE);
        Self {
            left: Rc::new(Cell::new(units)),
        }
    }

    pub(crate) fn spend(&self, units: usize) -> bool {
        self.left.set(self.left.get().saturating_sub(units));
        !self.is_spent()
    }

    pub(crate) fn exhaust(&self) {
        self.left.set(0);
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.left.get() == 0
    }
}
