use std::sync::{PoisonError, RwLock};

static MOVING: RwLock<()> = RwLock::new(());

pub(crate) fn moving<T>(act: impl FnOnce() -> T) -> T {
    let _moving = MOVING.read().unwrap_or_else(PoisonError::into_inner);
    act()
}

pub(crate) fn while_nothing_moves<T>(look: impl FnOnce() -> T) -> T {
    let _still = MOVING.write().unwrap_or_else(PoisonError::into_inner);
    look()
}
