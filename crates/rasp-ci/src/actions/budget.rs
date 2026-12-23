use std::cell::Cell;
use std::rc::Rc;

const BASE: usize = 16_000_000;
pub(crate) const REPORT: usize = 256;
const PER_BYTE: usize = 64;

#[derive(Debug, Clone)]
pub(crate) struct Budget {
    left: Rc<Cell<usize>>,
    too_deep: Rc<Cell<bool>>,
}

impl Budget {
    pub(crate) fn new(source_length: usize) -> Self {
        let units = source_length.saturating_mul(PER_BYTE).saturating_add(BASE);
        Self {
            left: Rc::new(Cell::new(units)),
            too_deep: Rc::default(),
        }
    }

    pub(crate) fn spend(&self, units: usize) -> bool {
        self.left.set(self.left.get().saturating_sub(units));
        !self.is_spent()
    }

    pub(crate) fn exhaust(&self) {
        self.left.set(0);
    }

    pub(crate) fn note_depth(&self) {
        self.too_deep.set(true);
    }

    pub(crate) fn is_too_deep(&self) -> bool {
        self.too_deep.get()
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.left.get() == 0
    }
}
