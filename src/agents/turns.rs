use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::mcp::{CANCELLED, ToolError};

const LOOK_EVERY: Duration = Duration::from_millis(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Use {
    Reads,
    Writes,
}

static QUEUE: Mutex<VecDeque<(u64, Use)>> = Mutex::new(VecDeque::new());
static LAST: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static KEPT: Cell<Option<Turn>> = const { Cell::new(None) };
}

#[derive(Debug)]
pub(super) struct Turn {
    number: u64,
    files: Use,
}

fn queue() -> MutexGuard<'static, VecDeque<(u64, Use)>> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Turn {
    pub(super) fn line_up(files: Use) -> Self {
        let mut queue = queue();
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        queue.push_back((number, files));
        drop(queue);
        Self { number, files }
    }

    fn has_come(&self) -> bool {
        queue()
            .iter()
            .take_while(|(number, _)| *number != self.number)
            .all(|(_, files)| *files == Use::Reads && self.files == Use::Reads)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        queue().retain(|(number, _)| *number != self.number);
    }
}

pub(super) fn keeping<T>(turn: Option<Turn>, call: impl FnOnce() -> T) -> T {
    KEPT.set(turn);
    let answer = call();
    drop(KEPT.take());
    answer
}

pub(super) fn wait(files: Use, cancelled: &AtomicBool) -> Result<Turn, ToolError> {
    let kept = KEPT.take().filter(|turn| turn.files == files);
    let turn = kept.unwrap_or_else(|| Turn::line_up(files));
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(ToolError(CANCELLED.to_owned()));
        }
        if turn.has_come() {
            return Ok(turn);
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::{Turn, Use, keeping, wait};

    #[test]
    fn readers_go_together_and_a_writer_goes_alone_in_the_order_of_arrival() {
        let [first, second] = [(); 2].map(|()| Turn::line_up(Use::Reads));
        let writer = Turn::line_up(Use::Writes);
        let late = Turn::line_up(Use::Reads);
        assert!(first.has_come() && second.has_come());
        assert!(!writer.has_come() && !late.has_come());
        drop(first);
        assert!(!writer.has_come());
        drop(second);
        assert!(writer.has_come() && !late.has_come());
        let gone = AtomicBool::new(true);
        keeping(Some(writer), || {
            drop(wait(Use::Writes, &gone).unwrap_err());
        });
        assert!(late.has_come());
    }
}
