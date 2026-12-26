use std::path::Path;
use std::sync::{Mutex, PoisonError};

const OPEN_FOR_EACH_WORKER: usize = 2;

pub(crate) fn largest_first<T: Sync, R: Send>(
    items: &[T],
    path: impl Fn(&T) -> &Path,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let size = |item| std::fs::metadata(path(item)).map_or(0, |found| found.len());
    let mut waiting: Vec<_> = items.iter().enumerate().collect();
    waiting.sort_by_cached_key(|(_, item)| std::cmp::Reverse(size(item)));
    let waiting = Mutex::new(waiting.into_iter());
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
        let most = match items.len() {
            0 | 1 => 1,
            _ if !rasp_write::other_threads_have_workers() => 1,
            count => count.min(crate::fmt::worker_threads() * OPEN_FOR_EACH_WORKER),
        };
        for _ in 1..most {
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
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use super::largest_first;

    #[test]
    fn large_files_start_first_and_results_keep_their_order() {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<_> = (0..100_u8)
            .map(|number| dir.path().join(number.to_string()))
            .collect();
        for (size, file) in (0..100_usize).zip(&files) {
            std::fs::write(file, "a".repeat(size)).unwrap();
        }
        let started = Mutex::new(Vec::new());
        let results = largest_first(&files, PathBuf::as_path, |file| {
            started.lock().unwrap().push(file.clone());
            std::thread::sleep(std::time::Duration::from_millis(1));
            file.clone()
        });
        assert_eq!(results, files);
        let started = started.into_inner().unwrap();
        let place = |of: &Path| started.iter().position(|file| file == of).unwrap();
        assert!(place(&files[99]) < place(&files[0]));
        let none: [PathBuf; 0] = [];
        assert_eq!(largest_first(&none, PathBuf::as_path, |_| 1), [0; 0]);
    }
}
