use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::path::Path;

use anyhow::Result;

pub(crate) struct Turn {
    _lock: Option<File>,
}

impl Turn {
    pub(crate) fn take(top: &Path) -> Result<Self> {
        let lock = File::open(top).ok();
        if let Some(folder) = &lock
            && matches!(folder.try_lock(), Err(TryLockError::WouldBlock))
        {
            writeln!(
                std::io::stderr().lock(),
                "another rasp moves the configs of this project; this one starts when it is done"
            )?;
            folder.lock()?;
        }
        Ok(Self { _lock: lock })
    }
}
