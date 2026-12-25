use std::io::{ErrorKind, Result, Stderr, StderrLock, Stdout, StdoutLock, Write};
use std::sync::atomic::{AtomicBool, Ordering};

static STDOUT_HAS_READER: AtomicBool = AtomicBool::new(true);
static STDERR_HAS_READER: AtomicBool = AtomicBool::new(true);

#[derive(Debug)]
pub struct Output<W> {
    stream: W,
    has_reader: &'static AtomicBool,
}

#[must_use]
pub fn stdout() -> Output<Stdout> {
    Output {
        stream: std::io::stdout(),
        has_reader: &STDOUT_HAS_READER,
    }
}

#[must_use]
pub fn stderr() -> Output<Stderr> {
    Output {
        stream: std::io::stderr(),
        has_reader: &STDERR_HAS_READER,
    }
}

impl Output<Stdout> {
    #[must_use]
    pub fn lock(self) -> Output<StdoutLock<'static>> {
        Output {
            stream: self.stream.lock(),
            has_reader: self.has_reader,
        }
    }
}

impl Output<Stderr> {
    #[must_use]
    pub fn lock(self) -> Output<StderrLock<'static>> {
        Output {
            stream: self.stream.lock(),
            has_reader: self.has_reader,
        }
    }
}

impl<W: Write> Output<W> {
    fn unless_closed<T>(
        &mut self,
        closed: T,
        write: impl FnOnce(&mut W) -> Result<T>,
    ) -> Result<T> {
        if !self.has_reader.load(Ordering::Relaxed) {
            return Ok(closed);
        }
        match write(&mut self.stream) {
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {
                self.has_reader.store(false, Ordering::Relaxed);
                Ok(closed)
            }
            written => written,
        }
    }
}

impl<W: Write> Write for Output<W> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        self.unless_closed(bytes.len(), |out| out.write(bytes))
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<()> {
        self.unless_closed((), |out| out.write_all(bytes))
    }

    fn flush(&mut self) -> Result<()> {
        self.unless_closed((), Write::flush)
    }
}
