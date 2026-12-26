use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use crate::room::Rooms;

const THREADS: usize = 64;

#[derive(Debug)]
pub struct Unsaved {
    pub path: PathBuf,
    pub error: io::Error,
}

struct Job {
    path: PathBuf,
    read: Vec<u8>,
    contents: Vec<u8>,
    written: Option<Box<dyn FnOnce() + Send>>,
}

struct Desk {
    waiting: Mutex<Receiver<Job>>,
    unsaved: Mutex<Vec<Unsaved>>,
    crowded: Mutex<Vec<Job>>,
    rooms: Rooms,
    merges: bool,
}

pub struct Writers {
    jobs: Option<SyncSender<Job>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    most: usize,
    desk: Arc<Desk>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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
            most: (open_files() / 8).clamp(1, THREADS),
            desk: Arc::new(Desk {
                waiting: Mutex::new(waiting),
                unsaved: Mutex::default(),
                crowded: Mutex::default(),
                rooms: Rooms::default(),
                merges,
            }),
        }
    }

    pub fn update(&self, path: &Path, read: impl Into<Vec<u8>>, contents: impl Into<Vec<u8>>) {
        self.update_and(path, read, contents, || {});
    }

    pub fn update_and(
        &self,
        path: &Path,
        read: impl Into<Vec<u8>>,
        contents: impl Into<Vec<u8>>,
        written: impl FnOnce() + Send + 'static,
    ) {
        let job = Job {
            path: path.to_path_buf(),
            read: read.into(),
            contents: contents.into(),
            written: Some(Box::new(written)),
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

    pub fn finish(mut self) -> Vec<Unsaved> {
        self.close();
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
        for mut job in crowded {
            if let Err(error) = self.desk.put(&mut job) {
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
            self.save(job);
        }
    }

    fn save(&self, mut job: Job) {
        let Err(error) = self.put(&mut job) else {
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

    fn put(&self, job: &mut Job) -> io::Result<()> {
        crate::undivided(|| {
            crate::put(
                &self.rooms,
                &job.path,
                Some(&job.read),
                &job.contents,
                self.merges,
            )?;
            if let Some(written) = job.written.take() {
                written();
            }
            Ok(())
        })
    }

    fn fail(&self, job: Job, error: io::Error) {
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
    error.raw_os_error() == Some(nix::errno::Errno::EMFILE as i32)
}

#[cfg(not(unix))]
pub const fn has_too_many_open_files(_: &io::Error) -> bool {
    false
}

#[cfg(unix)]
fn open_files() -> usize {
    use nix::sys::resource::{Resource, getrlimit};
    getrlimit(Resource::RLIMIT_NOFILE)
        .ok()
        .and_then(|(allowed, _)| usize::try_from(allowed).ok())
        .unwrap_or(usize::MAX)
}

#[cfg(not(unix))]
const fn open_files() -> usize {
    usize::MAX
}
