use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use rayon::iter::{
    IndexedParallelIterator, IntoParallelIterator, IntoParallelRefIterator, ParallelIterator,
};
use ruff_workspace::resolver::ResolvedFile;

use crate::logging::{self, Line};

type Listed = Result<ResolvedFile, rasp_grep::ignore::Error>;

pub(crate) const MANY: usize = 64;
const TOGETHER: usize = 16;

pub(crate) fn of_each<T: Sync>(items: &[T], holds: impl Fn(&T) -> bool + Sync) -> Vec<bool> {
    if items.len() < MANY || rayon::current_thread_index().is_none() {
        return items.iter().map(holds).collect();
    }
    let items = items.par_iter().with_min_len(TOGETHER);
    items.map(&holds).collect()
}

struct InOrder<L> {
    next: usize,
    waiting: HashMap<usize, L>,
}

impl<L> InOrder<L> {
    fn new() -> Self {
        Self {
            next: 0,
            waiting: HashMap::new(),
        }
    }

    fn done(&mut self, at: usize, lines: L, say: impl Fn(L)) {
        self.waiting.insert(at, lines);
        while let Some(lines) = self.waiting.remove(&self.next) {
            say(lines);
            self.next += 1;
        }
    }
}

fn say_all(lines: Vec<Line>) {
    lines.into_iter().for_each(Line::say);
}

fn size(file: &Listed) -> u64 {
    file.as_ref()
        .ok()
        .and_then(|file| file.path().metadata().ok())
        .map_or(0, |metadata| metadata.len())
}

pub(crate) fn over_files<'f, R: Send>(
    files: &'f [Listed],
    work: impl Fn(&'f Listed) -> Option<R> + Sync,
) -> Vec<R> {
    largest_first(files, size, work)
}

fn largest_first<'i, T: Sync, R: Send>(
    items: &'i [T],
    size: impl Fn(&T) -> u64 + Sync,
    work: impl Fn(&'i T) -> Option<R> + Sync,
) -> Vec<R> {
    let mut order: Vec<(Reverse<u64>, usize)> = items
        .par_iter()
        .enumerate()
        .map(|(at, item)| (Reverse(size(item)), at))
        .collect();
    order.sort_unstable();
    let next = AtomicUsize::new(0);
    let take = || order.get(next.fetch_add(1, Ordering::Relaxed));
    let said = Mutex::new(InOrder::new());
    let mut done: Vec<(usize, R)> = (0..rayon::current_num_threads())
        .into_par_iter()
        .with_max_len(1)
        .flat_map_iter(|_| {
            std::iter::from_fn(take).filter_map(|(_, at)| {
                let (result, lines) = logging::holding(|| work(&items[*at]));
                said.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .done(*at, lines, say_all);
                result.map(|result| (*at, result))
            })
        })
        .collect();
    done.sort_unstable_by_key(|(at, ..)| *at);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    use super::{InOrder, MANY, largest_first, of_each};

    fn pool(threads: usize) -> rayon::ThreadPool {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
    }

    #[test]
    fn many_items_are_asked_by_more_than_one_thread() {
        let items: Vec<usize> = (0..MANY).collect();
        let (first, has_second) = (OnceLock::new(), AtomicBool::new(false));
        let is_odd = |item: &usize| {
            let here = std::thread::current().id();
            if *first.get_or_init(|| here) == here {
                while !has_second.load(Ordering::Relaxed) {
                    std::thread::yield_now();
                }
            } else {
                has_second.store(true, Ordering::Relaxed);
            }
            item % 2 == 1
        };
        let found = pool(2).install(|| of_each(&items, is_odd));
        let expected: Vec<bool> = items.iter().map(|item| item % 2 == 1).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn few_items_and_items_outside_a_pool_stay_on_their_thread() {
        let items: Vec<usize> = (0..MANY).collect();
        let is_here = |items: &[usize]| {
            let here = std::thread::current().id();
            let found = of_each(items, |_| std::thread::current().id() == here);
            found.len() == items.len() && !found.contains(&false)
        };
        assert!(is_here(&items));
        assert!(pool(2).install(|| is_here(&items[1..])));
    }

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u64> = (0..500).map(|at| at * 7919 % 101).collect();
        let odd = |item: &u64| (item % 2 == 1).then_some(*item);
        let expected: Vec<u64> = items.iter().filter_map(odd).collect();
        for threads in [1, 2, 7] {
            let found = pool(threads).install(|| largest_first(&items, |item| *item, odd));
            assert_eq!(found, expected);
        }
        assert!(largest_first(&[], |item| *item, odd).is_empty());
    }

    #[test]
    fn lines_are_said_as_soon_as_every_file_before_them_is_done() {
        let said = Mutex::new(Vec::new());
        let say = |line| said.lock().unwrap().push(line);
        let mut lines = InOrder::new();
        for (at, expected) in [(2, &[][..]), (0, &[0]), (3, &[0]), (1, &[0, 1, 2, 3])] {
            lines.done(at, at, say);
            assert_eq!(*said.lock().unwrap(), expected);
        }
    }

    #[test]
    fn the_largest_item_starts_first() {
        let begun = Mutex::new(Vec::new());
        let items = [3, 9, 1, 9, 5];
        let work = |item: &u64| {
            begun.lock().unwrap().push(*item);
            Some(())
        };
        assert_eq!(
            pool(1)
                .install(|| largest_first(&items, |item| *item, work))
                .len(),
            items.len()
        );
        assert_eq!(*begun.lock().unwrap(), [9, 9, 5, 3, 1]);
    }
}
