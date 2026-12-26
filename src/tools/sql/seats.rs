use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;

static TAKEN: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Seat;

impl Seat {
    pub(super) fn take() -> Self {
        _ = TAKEN.fetch_add(1, Ordering::Relaxed);
        Self
    }

    fn take_free() -> Option<Self> {
        let taken = TAKEN.fetch_add(1, Ordering::Relaxed);
        let seat = Self;
        let is_free = taken < crate::fmt::worker_threads()
            && rasp_write::stack::fits_another(taken, crate::fmt::STACK_SIZE);
        is_free.then_some(seat)
    }

    fn is_needed() -> bool {
        TAKEN.load(Ordering::Relaxed) > crate::fmt::worker_threads()
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        _ = TAKEN.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(super) fn each<T: Send>(
    count: usize,
    side_by_side: bool,
    work: impl Fn(usize) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    if !side_by_side || count < 2 {
        return (0..count).map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(count));
    let take = || Some(next.fetch_add(1, Ordering::Relaxed)).filter(|index| *index < count);
    let run = |index| {
        let result = work(index);
        if result.is_err() {
            next.store(count, Ordering::Relaxed);
        }
        done.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((index, result));
    };
    let help = |seat: Seat| {
        while !Seat::is_needed()
            && let Some(index) = take()
        {
            run(index);
        }
        drop(seat);
    };
    std::thread::scope(|scope| {
        while let Some(index) = take() {
            for _ in index + 1..count {
                let Some(seat) = Seat::take_free() else {
                    break;
                };
                let thread = std::thread::Builder::new().stack_size(crate::fmt::STACK_SIZE);
                if thread.spawn_scoped(scope, move || help(seat)).is_err() {
                    break;
                }
            }
            run(index);
        }
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::{Seat, each};

    #[test]
    fn every_piece_is_done_once_and_in_order() {
        let _seat = Seat::take();
        for count in [0, 1, 2, 3, 500] {
            for side_by_side in [false, true] {
                let found = each(count, side_by_side, Ok).unwrap();
                assert_eq!(found, (0..count).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn an_error_of_one_piece_is_the_result() {
        let found = each(100, true, |index| {
            anyhow::ensure!(index != 40, "piece {index}");
            Ok(index)
        });
        assert_eq!(found.unwrap_err().to_string(), "piece 40");
    }
}
