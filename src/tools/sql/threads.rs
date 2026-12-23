use std::sync::{Mutex, PoisonError};

use anyhow::Result;

pub(super) fn side_by_side<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Result<Vec<R>> {
    let waiting = Mutex::new(items.iter().enumerate());
    let done = Mutex::new(Vec::with_capacity(items.len()));
    let run = || {
        loop {
            let next = waiting
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .next();
            let Some((place, item)) = next else {
                break;
            };
            let result = work(item);
            done.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((place, result));
        }
    };
    crate::fmt::on_large_stack(|| {
        std::thread::scope(|scope| {
            for _ in 1..crate::fmt::worker_threads().min(items.len()) {
                let thread = std::thread::Builder::new()
                    .stack_size(crate::fmt::STACK_SIZE)
                    .spawn_scoped(scope, run);
                if thread.is_err() {
                    break;
                }
            }
            run();
        });
    })?;
    super::apart::end_helpers();
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(place, _)| *place);
    Ok(done.into_iter().map(|(_, result)| result).collect())
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..500).collect();
        let doubled = side_by_side(&items, |item| item * 2).unwrap();
        let expected: Vec<u32> = items.iter().map(|item| item * 2).collect();
        assert_eq!(doubled, expected);
        let none: [u32; 0] = [];
        assert_eq!(side_by_side(&none, |item| *item).unwrap(), none);
    }
}
