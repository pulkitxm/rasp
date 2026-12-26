use std::error::Error as _;
use std::io;
use std::sync::OnceLock;

static STARTED: OnceLock<Result<(), String>> = OnceLock::new();

pub fn start_workers(threads: Option<usize>) -> io::Result<()> {
    if rayon::current_thread_index().is_some() {
        return Ok(());
    }
    let started = STARTED.get_or_init(|| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads.unwrap_or_default());
        match pool.build_global() {
            Err(error) if error.source().is_some() => Err(format!(
                "cannot start the threads that check files: {error}"
            )),
            _ => Ok(()),
        }
    });
    started.clone().map_err(io::Error::other)
}
