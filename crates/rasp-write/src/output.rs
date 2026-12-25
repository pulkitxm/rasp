use std::io::{ErrorKind, Result, Stdout, StdoutLock, Write};
use std::sync::atomic::{AtomicBool, Ordering};

static HAS_READER: AtomicBool = AtomicBool::new(true);

#[derive(Debug)]
pub struct Output<W>(W);

#[must_use]
pub fn stdout() -> Output<Stdout> {
    Output(std::io::stdout())
}

impl Output<Stdout> {
    #[must_use]
    pub fn lock(self) -> Output<StdoutLock<'static>> {
        Output(self.0.lock())
    }
}

impl<W: Write> Output<W> {
    fn unless_closed<T>(
        &mut self,
        closed: T,
        write: impl FnOnce(&mut W) -> Result<T>,
    ) -> Result<T> {
        if !HAS_READER.load(Ordering::Relaxed) {
            return Ok(closed);
        }
        match write(&mut self.0) {
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {
                HAS_READER.store(false, Ordering::Relaxed);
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
