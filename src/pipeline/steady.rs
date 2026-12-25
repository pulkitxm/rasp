use std::io::{ErrorKind, Result, StdoutLock, Write};

pub(crate) struct Steady {
    out: StdoutLock<'static>,
    is_closed: bool,
}

pub(crate) fn stdout() -> Steady {
    Steady {
        out: std::io::stdout().lock(),
        is_closed: false,
    }
}

impl Steady {
    fn unless_closed<T>(&mut self, result: Result<T>, otherwise: T) -> Result<T> {
        match result {
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {
                self.is_closed = true;
                Ok(otherwise)
            }
            result => result,
        }
    }
}

impl Write for Steady {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        if self.is_closed {
            return Ok(bytes.len());
        }
        let result = self.out.write(bytes);
        self.unless_closed(result, bytes.len())
    }

    fn flush(&mut self) -> Result<()> {
        if self.is_closed {
            return Ok(());
        }
        let result = self.out.flush();
        self.unless_closed(result, ())
    }
}
