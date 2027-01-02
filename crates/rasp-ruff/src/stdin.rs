use std::io;
use std::io::{Read, Write};
use std::sync::{Mutex, PoisonError};

static GIVEN: Mutex<Option<Vec<u8>>> = Mutex::new(None);

pub fn give_standard_input(bytes: Vec<u8>) {
    *GIVEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(bytes);
}

/// Read a string from `stdin`.
pub(crate) fn read_from_stdin() -> Result<String, io::Error> {
    let given = GIVEN.lock().unwrap_or_else(PoisonError::into_inner).take();
    let mut buffer = String::new();
    if let Some(bytes) = given {
        bytes.as_slice().read_to_string(&mut buffer)?;
    } else {
        io::stdin().lock().read_to_string(&mut buffer)?;
    }
    Ok(buffer)
}

/// Read bytes from `stdin` and write them to `stdout`.
pub(crate) fn parrot_stdin() -> Result<(), io::Error> {
    let buffer = read_from_stdin()?;
    rasp_write::stdout().write_all(buffer.as_bytes())?;
    Ok(())
}
