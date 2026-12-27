use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use crate::free::let_the_waiting_go_first;
use crate::names::{Fix, put_unless_linked, together};
use crate::room::Rooms;
use crate::{EVERY_NAME, put};

const THREADS: usize = 64;
const OPEN_FILES_FOR_EACH: usize = 8;

#[derive(Debug)]
pub struct Unsaved {
    pub path: PathBuf,
    pub error: io::Error,
}

struct Desk {
    waiting: Mutex<Receiver<Fix>>,
    unsaved: Mutex<Vec<Unsaved>>,
    crowded: Mutex<Vec<Fix>>,
    linked: Mutex<Vec<Fix>>,
    rooms: Rooms,
    merges: bool,
}

pub struct Writers {
    jobs: Option<SyncSender<Fix>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    most: usize,
    desk: Arc<Desk>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for Writers {
    fn default() -> Self {
        Self::new(true)
    }
}

impl Writers {
    pub fn of_whole_texts() -> Self {
        Self::new(false)
    }

    fn new(merges: bool) -> Self {
        let (jobs, waiting) = sync_channel(THREADS);
        Self {
            jobs: Some(jobs),
            threads: Mutex::default(),
            most: most_threads(),
            desk: Arc::new(Desk {
                waiting: Mutex::new(waiting),
                unsaved: Mutex::default(),
                crowded: Mutex::default(),
                linked: Mutex::default(),
                rooms: Rooms::default(),
                merges,
            }),
        }
    }

    pub fn update(&self, path: &Path, read: impl Into<Vec<u8>>, contents: impl Into<Vec<u8>>) {
        let job = Fix {
            path: path.to_path_buf(),
            read: read.into(),
            contents: contents.into(),
        };
        let mut threads = lock(&self.threads);
        if threads.len() < self.most {
            let desk = Arc::clone(&self.desk);
            let thread = std::thread::Builder::new().spawn(move || desk.work());
            threads.extend(thread);
        }
        let alone = threads.is_empty();
        drop(threads);
        match &self.jobs {
            Some(jobs) if !alone => {
                if let Err(refused) = jobs.send(job) {
                    self.desk.save(refused.0);
                }
            }
            _ => self.desk.save(job),
        }
    }

    pub fn finish(self) -> Vec<Unsaved> {
        self.finish_among(std::iter::empty())
    }

    pub fn finish_among<'a>(mut self, checked: impl IntoIterator<Item = &'a Path>) -> Vec<Unsaved> {
        self.close();
        self.desk.save_linked(checked);
        let mut unsaved = std::mem::take(&mut *lock(&self.desk.unsaved));
        unsaved.sort_by(|a, b| a.path.cmp(&b.path));
        unsaved
    }

    fn close(&mut self) {
        drop(self.jobs.take());
        for thread in lock(&self.threads).drain(..) {
            if let Err(panic) = thread.join() {
                std::panic::resume_unwind(panic);
            }
        }
        let crowded = std::mem::take(&mut *lock(&self.desk.crowded));
        for job in crowded {
            if let Err(error) = self.desk.put(&job) {
                self.desk.fail(job, error);
            }
        }
        crate::swap::tidy();
    }
}

impl Drop for Writers {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.close();
            let unwritten = std::mem::take(&mut *lock(&self.desk.linked));
            for fix in unwritten {
                crate::note_unsaved(&fix.path);
            }
        }
    }
}

impl Desk {
    fn work(&self) {
        loop {
            let job = lock(&self.waiting).recv();
            let Ok(job) = job else {
                return;
            };
            let_the_waiting_go_first();
            self.save(job);
        }
    }

    fn save(&self, job: Fix) {
        let Err(error) = self.put(&job) else {
            return;
        };
        let mut crowded = lock(&self.crowded);
        if is_full(&error) && crowded.len() < THREADS {
            crowded.push(job);
        } else {
            drop(crowded);
            self.fail(job, error);
        }
    }

    fn put(&self, job: &Fix) -> io::Result<()> {
        let Fix {
            path,
            read,
            contents,
        } = job;
        if self.merges {
            return put(&self.rooms, path, Some(read), contents, EVERY_NAME).map(drop);
        }
        if !put_unless_linked(&self.rooms, path, read, contents, false)? {
            lock(&self.linked).push(job.clone());
        }
        Ok(())
    }

    fn save_linked<'a>(&self, checked: impl IntoIterator<Item = &'a Path>) {
        let linked = std::mem::take(&mut *lock(&self.linked));
        let waiting: Vec<&Fix> = linked.iter().collect();
        let written = together(&self.rooms, &waiting, checked, false);
        for (fix, written) in linked.into_iter().zip(written) {
            if let Err(error) = written {
                self.fail(fix, error);
            }
        }
    }

    fn fail(&self, job: Fix, error: io::Error) {
        crate::note_unsaved(&job.path);
        lock(&self.unsaved).push(Unsaved {
            path: job.path,
            error,
        });
    }
}

fn is_full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    ) || has_too_many_open_files(error)
}

#[cfg(unix)]
pub fn has_too_many_open_files(error: &io::Error) -> bool {
    use nix::errno::Errno;
    let code = error.raw_os_error();
    [Errno::EMFILE, Errno::ENFILE]
        .map(|errno| Some(errno as i32))
        .contains(&code)
}

#[cfg(not(unix))]
pub const fn has_too_many_open_files(_: &io::Error) -> bool {
    false
}

pub(crate) fn most_threads() -> usize {
    fitting(open_files(), already_open())
}

fn fitting(most: usize, open: usize) -> usize {
    let free = most.saturating_sub(open);
    free.div_euclid(OPEN_FILES_FOR_EACH).clamp(1, THREADS)
}

#[cfg(unix)]
fn open_files() -> usize {
    use nix::sys::resource::{Resource, getrlimit};
    getrlimit(Resource::RLIMIT_NOFILE)
        .ok()
        .and_then(|(allowed, _)| usize::try_from(allowed).ok())
        .unwrap_or(usize::MAX)
}

#[cfg(unix)]
fn already_open() -> usize {
    match std::fs::read_dir("/dev/fd") {
        Ok(open) => open.count(),
        Err(error) if has_too_many_open_files(&error) => usize::MAX,
        Err(_) => 0,
    }
}

#[cfg(not(unix))]
const fn open_files() -> usize {
    usize::MAX
}

#[cfg(not(unix))]
const fn already_open() -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::{THREADS, fitting};

    #[test]
    fn writers_leave_numbers_of_open_files_to_the_readers() {
        assert_eq!(fitting(16, 12), 1);
        assert_eq!(fitting(16, 5), 1);
        assert_eq!(fitting(32, 10), 2);
        assert_eq!(fitting(256, 240), 2);
        assert_eq!(fitting(256, usize::MAX), 1);
        assert_eq!(fitting(1024, 10), THREADS);
        assert_eq!(fitting(usize::MAX, 0), THREADS);
    }
}
