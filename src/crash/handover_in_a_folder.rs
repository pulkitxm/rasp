use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

const PREFIX: &str = "rasp-crash-";
const STATE_FILE: &str = "state.json";

pub(super) struct Handover(tempfile::TempDir);

impl Handover {
    pub(super) fn new(state: &[u8]) -> std::io::Result<Self> {
        super::in_a_temporary_folder(|place| {
            let folder = tempfile::Builder::new().prefix(PREFIX).tempdir_in(place)?;
            std::fs::write(folder.path().join(STATE_FILE), state)?;
            Ok(Self(folder))
        })
    }

    pub(super) fn name(&self) -> OsString {
        self.0.path().into()
    }

    pub(super) fn replace_with(self, command: &mut Command) -> std::io::Error {
        let ended = crate::process_tree::ProcessTree::foreground(command, rasp_write::Pipes::NONE)
            .and_then(|mut restarted| restarted.wait());
        match ended {
            Ok(status) => {
                remove(self.0.path());
                super::remove_temporary();
                super::end(status.code().unwrap_or(2), ())
            }
            Err(error) => error,
        }
    }
}

pub(super) fn take(name: &OsStr) -> Option<(Vec<u8>, Option<i32>)> {
    let folder = Path::new(name);
    if !folder.file_name()?.to_str()?.starts_with(PREFIX) {
        return None;
    }
    let text = std::fs::read(folder.join(STATE_FILE)).ok()?;
    remove(folder);
    Some((text, None))
}

fn remove(folder: &Path) {
    drop(std::fs::remove_file(folder.join(STATE_FILE)));
    drop(std::fs::remove_dir(folder));
}
