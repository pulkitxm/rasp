use std::collections::BTreeSet;
use std::io::Write as _;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use super::MIB;

const PATIENCE: Duration = Duration::from_mins(5);
const HEAVY: u64 = 3 * 1024 * MIB;

static HEAVY_TOOLS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn warn(text: &str) {
    drop(writeln!(rasp_write::stderr().lock(), "warning: {text}"));
}

pub(super) fn is_new(said: &Mutex<BTreeSet<String>>, tool: &str, bytes: u64) -> bool {
    bytes > HEAVY
        && said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(tool.to_owned())
}

pub(super) fn say_if_heavy(tool: &str, bytes: u64) {
    if is_new(&HEAVY_TOOLS, tool, bytes) {
        warn(&format!("{tool} needs more than 3 GB of memory here"));
    }
}

#[cfg(unix)]
pub(super) fn largest_ended() -> u64 {
    use nix::sys::resource::{UsageWho, getrusage};
    const UNIT: u64 = if cfg!(target_vendor = "apple") {
        1
    } else {
        1024
    };
    getrusage(UsageWho::RUSAGE_CHILDREN)
        .ok()
        .and_then(|usage| u64::try_from(usage.max_rss()).ok())
        .unwrap_or_default()
        .saturating_mul(UNIT)
}

#[cfg(not(unix))]
pub(super) const fn largest_ended() -> u64 {
    0
}

pub(crate) struct Patience(#[expect(dead_code, reason = "dropping it ends the wait")] Sender<()>);

pub(crate) fn patience(tool: &str, files: usize) -> Patience {
    let (running, ended) = channel();
    let files = crate::style::plural(files, "file");
    let text = format!("{tool} has run for 5 minutes on {files} and is not done yet");
    drop(
        thread::Builder::new()
            .name("rasp-patience".to_owned())
            .spawn(move || {
                if ran_out(&ended, PATIENCE) {
                    warn(&text);
                }
            }),
    );
    Patience(running)
}

fn ran_out(ended: &Receiver<()>, patience: Duration) -> bool {
    ended.recv_timeout(patience) == Err(RecvTimeoutError::Timeout)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::{HEAVY, is_new, ran_out};

    #[test]
    fn a_tool_over_three_gigabytes_is_named_once() {
        let said = Mutex::new(BTreeSet::new());
        assert!(!is_new(&said, "clang-tidy", HEAVY));
        assert!(is_new(&said, "clang-tidy", HEAVY + 1));
        assert!(!is_new(&said, "clang-tidy", HEAVY + 2));
        assert!(is_new(&said, "java", HEAVY + 1));
    }

    #[test]
    fn only_a_tool_that_still_runs_is_named_as_slow() {
        let (running, ended) = channel::<()>();
        assert!(ran_out(&ended, Duration::ZERO));
        drop(running);
        assert!(!ran_out(&ended, Duration::MAX));
    }
}
