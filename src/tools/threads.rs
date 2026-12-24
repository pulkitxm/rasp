use std::sync::{Mutex, PoisonError};

const OPEN_FOR_EACH_WORKER: usize = 2;

pub(crate) fn side_by_side<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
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
    std::thread::scope(|scope| {
        let most = crate::fmt::worker_threads() * OPEN_FOR_EACH_WORKER;
        for _ in 1..most.min(items.len()) {
            if std::thread::Builder::new()
                .spawn_scoped(scope, run)
                .is_err()
            {
                break;
            }
        }
        run();
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(place, _)| *place);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..500).collect();
        let doubled = side_by_side(&items, |item| item * 2);
        let expected: Vec<u32> = items.iter().map(|item| item * 2).collect();
        assert_eq!(doubled, expected);
        let none: [u32; 0] = [];
        assert_eq!(side_by_side(&none, |item| *item), none);
    }
}
