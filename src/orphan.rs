use std::fs::File;
use std::io::{Seek as _, Write as _};

use sysinfo::{Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System};

const STARTING: &str = "starting";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Left {
    Running(u32),
    Starting,
}

pub(crate) fn note_start(lock: &File) {
    write(lock, STARTING);
}

pub(crate) fn note(lock: &File, process: Option<u32>) {
    let text = process
        .and_then(|id| Some(format!("{id} {}", started(id)?)))
        .unwrap_or_default();
    write(lock, &text);
}

fn write(mut lock: &File, text: &str) {
    let noted = lock
        .set_len(0)
        .and_then(|()| lock.rewind())
        .and_then(|()| lock.write_all(text.as_bytes()));
    drop(noted);
}

pub(crate) fn of(mut lock: &File) -> Option<Left> {
    lock.rewind().ok()?;
    let text = std::io::read_to_string(lock).ok()?;
    if text == STARTING {
        return Some(Left::Starting);
    }
    let (id, start) = text.split_once(' ')?;
    let id = id.parse().ok()?;
    (started(id)?.to_string() == start).then_some(Left::Running(id))
}

fn started(id: u32) -> Option<u64> {
    let id = Pid::from_u32(id);
    let mut system = System::new();
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing().without_tasks(),
    );
    system
        .process(id)
        .filter(|process| {
            !matches!(
                process.status(),
                ProcessStatus::Zombie | ProcessStatus::Dead
            )
        })
        .map(sysinfo::Process::start_time)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::{Left, note, note_start, of};

    #[test]
    fn only_the_process_that_was_noted_counts() {
        let mut lock = tempfile::tempfile().unwrap();
        assert_eq!(of(&lock), None);
        let own = std::process::id();
        note(&lock, Some(own));
        assert_eq!(of(&lock), Some(Left::Running(own)));
        lock.write_all(b"1").unwrap();
        assert_eq!(of(&lock), None, "another start means another process");
        note_start(&lock);
        assert_eq!(of(&lock), Some(Left::Starting));
        note(&lock, None);
        assert_eq!(of(&lock), None);
    }
}
