use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Seek as _, Write as _};
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::path::Path;
use std::process::Command;

use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

const LONGEST_WAIT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};
const OPEN_FILES: &str = if cfg!(target_os = "linux") {
    "/proc/self/fd"
} else {
    "/dev/fd"
};

pub(super) struct Handover {
    state: OwnedFd,
    notes: Vec<(i32, OwnedFd)>,
}

impl Handover {
    pub(super) fn new(state: &[u8]) -> std::io::Result<Self> {
        Ok(Self {
            state: keep(state)?,
            notes: crate::child::note_signals()?,
        })
    }

    pub(super) fn name(&self) -> OsString {
        let notes = self
            .notes
            .iter()
            .map(|(signal, note)| format!(",{signal}:{}", note.as_raw_fd()));
        let state = self.state.as_raw_fd().to_string();
        std::iter::once(state)
            .chain(notes)
            .collect::<String>()
            .into()
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the other systems start the command"
    )]
    pub(super) fn replace_with(self, command: &mut Command) -> std::io::Error {
        let passed = || std::iter::once(&self.state).chain(self.notes.iter().map(|(_, note)| note));
        for descriptor in passed() {
            if let Err(error) = fcntl(descriptor, FcntlArg::F_SETFD(FdFlag::empty())) {
                return error.into();
            }
        }
        match super::execute(command) {
            Ok(never) => match never {},
            Err(error) => error,
        }
    }
}

fn keep(state: &[u8]) -> std::io::Result<OwnedFd> {
    let (reader, mut writer) = rasp_write::pipe()?;
    _ = fcntl(&writer, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
    if writer.write_all(state).is_ok() {
        return Ok(reader.into());
    }
    super::in_a_temporary_folder(|folder| {
        let mut file = tempfile::tempfile_in(folder)?;
        file.write_all(state)?;
        file.rewind()?;
        Ok(file.into())
    })
}

pub(super) fn take(name: &OsStr) -> Option<(Vec<u8>, Option<i32>)> {
    let mut parts = name.to_str()?.split(',');
    let state = parts.next()?.parse().ok()?;
    let notes = parts
        .map(|part| {
            let (signal, note) = part.split_once(':')?;
            Some((signal.parse().ok()?, note.parse().ok()?))
        })
        .collect::<Option<Vec<(i32, i32)>>>()?;
    let text = read(state);
    let received = notes
        .iter()
        .filter(|(_, note)| read(*note).is_some_and(|written| !written.is_empty()))
        .map(|(signal, _)| *signal)
        .next();
    crate::child::heed(notes.into_iter().map(|(signal, _)| signal).collect());
    Some((text.unwrap_or_default(), received))
}

fn read(descriptor: i32) -> Option<Vec<u8>> {
    let file = File::open(Path::new(OPEN_FILES).join(descriptor.to_string()));
    _ = nix::unistd::close(descriptor);
    let mut file = file.ok()?;
    _ = poll(
        &mut [PollFd::new(&file, PollFlags::IN)],
        Some(&LONGEST_WAIT),
    );
    _ = fcntl(&file, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).ok()?;
    let mut text = Vec::new();
    drop(std::io::copy(&mut file, &mut text));
    Some(text)
}
