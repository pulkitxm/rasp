use std::io::Result;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use tempfile::{Builder, TempDir};

const PREFIX: &str = "rasp-watch-";
const LOOKS: usize = 50;
const LOOKS_WHILE_GONE: usize = 3;
const BETWEEN_LOOKS: Duration = Duration::from_millis(10);

static SCRATCH: OnceLock<PathBuf> = OnceLock::new();

pub(super) struct Scratch;

pub(super) fn open() -> Result<Scratch> {
    let folder = Builder::new().prefix(PREFIX).tempdir()?.keep();
    drop(SCRATCH.set(folder));
    Ok(Scratch)
}

pub(super) fn folder() -> Result<TempDir> {
    let mut builder = Builder::new();
    _ = builder.prefix(PREFIX);
    SCRATCH.get().map_or_else(
        || builder.tempdir(),
        |scratch| {
            std::fs::create_dir_all(scratch)?;
            builder.tempdir_in(scratch)
        },
    )
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let Some(folder) = SCRATCH.get() else {
            return;
        };
        let mut gone = 0;
        for _ in 0..LOOKS {
            if folder.exists() {
                gone = 0;
                drop(std::fs::remove_dir_all(folder));
            } else {
                gone += 1;
            }
            if gone == LOOKS_WHILE_GONE {
                return;
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
    }
}
