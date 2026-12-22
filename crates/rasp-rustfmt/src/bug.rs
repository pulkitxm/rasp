use std::cell::Cell;
use std::panic::Location;

thread_local! {
    static FOUND: Cell<Option<&'static Location<'static>>> = const { Cell::new(None) };
}

#[track_caller]
pub(crate) fn report() {
    if FOUND.get().is_none() {
        FOUND.set(Some(Location::caller()));
    }
}

pub(crate) fn guard<T>(run: impl FnOnce() -> T) -> Result<T, &'static Location<'static>> {
    let outer = FOUND.take();
    let result = run();
    FOUND.replace(outer).map_or(Ok(result), Err)
}
