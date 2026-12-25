use std::cell::Cell;

thread_local! {
    static READ: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn add(bytes: usize) {
    READ.with(|read| read.set(read.get() + bytes));
}

pub(super) fn take() -> usize {
    READ.with(Cell::take)
}
