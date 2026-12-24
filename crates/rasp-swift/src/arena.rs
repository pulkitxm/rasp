use std::cell::Cell;
use std::fmt;

use bumpalo::Bump;

#[derive(Default)]
pub struct Arena {
    bump: Bump,
    has_broken_tree: Cell<bool>,
}

impl fmt::Debug for Arena {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Arena")
    }
}

impl Arena {
    pub fn new() -> Self {
        Self::default()
    }

    #[cold]
    pub fn report_broken_tree(&self) {
        self.has_broken_tree.set(true);
    }

    pub const fn has_broken_tree(&self) -> bool {
        self.has_broken_tree.get()
    }

    pub fn alloc<T: Copy>(&self, value: T) -> &T {
        self.bump.alloc(value)
    }

    pub fn slice<T: Copy>(&self, values: &[T]) -> &[T] {
        if values.is_empty() {
            return &[];
        }
        self.bump.alloc_slice_copy(values)
    }

    pub fn str(&self, text: &str) -> &str {
        if text.is_empty() {
            return "";
        }
        self.bump.alloc_str(text)
    }
}
