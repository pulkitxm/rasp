use std::fs::File;
use std::io;
use std::path::Path;

pub fn open_to_read(path: &Path) -> io::Result<File> {
    platform::open(path)
}

pub fn refuse_a_pipe(path: &Path) -> io::Result<()> {
    if platform::is_a_pipe(path) {
        let why = format!("{} is a named pipe, not a file", path.display());
        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    }
    Ok(())
}

pub fn bytes_of_file(path: &Path) -> io::Result<Vec<u8>> {
    platform::bytes(path)
}

pub fn text_of_file(path: &Path) -> io::Result<String> {
    String::from_utf8(platform::bytes(path)?).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "stream did not contain valid UTF-8",
        )
    })
}

#[cfg(not(unix))]
mod platform {
    use std::fs::File;
    use std::io;
    use std::path::Path;

    pub(super) fn open(path: &Path) -> io::Result<File> {
        File::open(path)
    }

    pub(super) fn bytes(path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub(super) const fn is_a_pipe(_: &Path) -> bool {
        false
    }
}

#[cfg(unix)]
mod platform {
    use std::collections::BTreeSet;
    use std::fs::File;
    use std::io::{self, Read as _};
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::{FileTypeExt as _, OpenOptionsExt as _};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};

    const LONGEST_SILENCE: Duration = Duration::from_secs(5);
    const PAUSE: Duration = Duration::from_millis(10);
    const KNOWS_A_WRITER_THAT_LEFT: bool = cfg!(target_os = "linux");

    static SILENT: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

    fn leads_to_a_stream(path: &Path) -> bool {
        let path = path.as_os_str().as_bytes();
        path.starts_with(b"/dev/") || path.starts_with(b"/proc/")
    }

    fn open_at_once(path: &Path) -> io::Result<File> {
        File::options()
            .read(true)
            .custom_flags(OFlags::NONBLOCK.bits().cast_signed())
            .open(path)
    }

    pub(super) fn bytes(path: &Path) -> io::Result<Vec<u8>> {
        if leads_to_a_stream(path) {
            return std::fs::read(path);
        }
        let mut file = open_at_once(path)?;
        let mut contents = Vec::new();
        let read = file.read_to_end(&mut contents);
        let may_be_early = match &read {
            Ok(_) => contents.is_empty(),
            Err(error) => error.kind() == io::ErrorKind::WouldBlock,
        };
        if may_be_early && file.metadata()?.file_type().is_fifo() {
            await_a_writer(path, &file, LONGEST_SILENCE)?;
            _ = file.read_to_end(&mut contents)?;
        } else {
            _ = read?;
        }
        Ok(contents)
    }

    pub(super) fn open(path: &Path) -> io::Result<File> {
        if leads_to_a_stream(path) {
            return File::open(path);
        }
        let file = open_at_once(path)?;
        if file.metadata()?.file_type().is_fifo() {
            await_a_writer(path, &file, LONGEST_SILENCE)?;
        }
        Ok(file)
    }

    pub(super) fn is_a_pipe(path: &Path) -> bool {
        std::fs::metadata(path).is_ok_and(|found| found.file_type().is_fifo())
    }

    pub(super) fn await_a_writer(path: &Path, pipe: &File, longest: Duration) -> io::Result<()> {
        let silent = || SILENT.lock().unwrap_or_else(PoisonError::into_inner);
        let started = Instant::now();
        let is_known = silent().contains(path);
        let longest = if is_known { Duration::ZERO } else { longest };
        loop {
            let left = longest.saturating_sub(started.elapsed());
            let mut looked = [PollFd::new(pipe, PollFlags::IN)];
            let wait = Timespec::try_from(left).map_err(io::Error::other)?;
            let is_ready = match poll(&mut looked, Some(&wait)) {
                Ok(0) | Err(rustix::io::Errno::INTR) => false,
                Ok(_) => looked
                    .iter()
                    .any(|seen| KNOWS_A_WRITER_THAT_LEFT || seen.revents().contains(PollFlags::IN)),
                Err(error) => return Err(error.into()),
            };
            if is_ready {
                _ = silent().remove(path);
                return Ok(fcntl_setfl(pipe, fcntl_getfl(pipe)? - OFlags::NONBLOCK)?);
            }
            if started.elapsed() >= longest {
                _ = silent().insert(path.to_path_buf());
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "it is a named pipe, and no program writes to it",
                ));
            }
            std::thread::sleep(PAUSE.min(left));
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::{Duration, Instant};

    use super::{bytes_of_file, open_to_read, platform, refuse_a_pipe, text_of_file};

    fn pipe() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pipe");
        nix::unistd::mkfifo(&path, nix::sys::stat::Mode::S_IRWXU).unwrap();
        (dir, path)
    }

    #[test]
    fn a_pipe_is_read_when_a_program_writes_to_it() {
        let (_dir, path) = pipe();
        let text = "line\n".repeat(50_000);
        std::thread::scope(|scope| {
            _ = scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                std::fs::write(&path, &text).unwrap();
            });
            assert!(text_of_file(&path).unwrap() == text);
        });
    }

    #[test]
    fn a_pipe_without_a_writer_is_an_error_and_waited_for_once() {
        let (_dir, path) = pipe();
        let open = || {
            std::fs::File::options()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap()
        };
        let first = platform::await_a_writer(&path, &open(), Duration::from_millis(50));
        assert_eq!(first.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        let started = Instant::now();
        let error = open_to_read(&path).unwrap_err().to_string();
        assert!(error.contains("named pipe"), "{error}");
        let refused = refuse_a_pipe(&path).unwrap_err().to_string();
        assert!(
            refused.ends_with("pipe is a named pipe, not a file"),
            "{refused}"
        );
        refuse_a_pipe(path.parent().unwrap()).unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn devices_and_files_are_read_as_before() {
        assert_eq!(bytes_of_file("/dev/null".as_ref()).unwrap(), b"");
        let mut file = tempfile::NamedTempFile::new().unwrap();
        std::io::Write::write_all(&mut file, b"a\xff").unwrap();
        assert_eq!(bytes_of_file(file.path()).unwrap(), b"a\xff");
        let error = text_of_file(file.path()).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }
}
