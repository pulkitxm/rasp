use std::io::{self, PipeReader, PipeWriter};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
#[cfg(target_vendor = "apple")]
use std::{
    os::fd::OwnedFd,
    path::Path,
    sync::{Mutex, PoisonError, RwLock},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pipes {
    pub stdin: bool,
    pub stdout: bool,
    pub stderr: bool,
}

impl Pipes {
    pub const NONE: Self = Self {
        stdin: false,
        stdout: false,
        stderr: false,
    };
    pub const ALL: Self = Self {
        stdin: true,
        ..Self::OUT
    };
    pub const OUT: Self = Self {
        stdin: false,
        stdout: true,
        stderr: true,
    };

    pub fn ask_for(self, command: &mut Command) -> &mut Command {
        if self.stdin {
            _ = command.stdin(Stdio::piped());
        }
        if self.stdout {
            _ = command.stdout(Stdio::piped());
        }
        if self.stderr {
            _ = command.stderr(Stdio::piped());
        }
        command
    }
}

pub trait Start {
    fn start(&mut self) -> io::Result<Child>;
    fn start_with(&mut self, pipes: Pipes) -> io::Result<Child>;
    fn finish(&mut self) -> io::Result<ExitStatus>;
    fn capture(&mut self) -> io::Result<Output>;
}

#[cfg(target_vendor = "apple")]
static STARTS: RwLock<()> = RwLock::new(());

#[cfg(target_vendor = "apple")]
static MADE_AHEAD: Mutex<Vec<(PipeReader, PipeWriter)>> = Mutex::new(Vec::new());

#[cfg(target_vendor = "apple")]
const AT_ONCE: usize = 16;

impl Start for Command {
    fn start(&mut self) -> io::Result<Child> {
        starting(|| spawn(self))
    }

    #[cfg(target_vendor = "apple")]
    fn start_with(&mut self, pipes: Pipes) -> io::Result<Child> {
        if makes_a_pipe_of_its_own(self) {
            return starting(|| spawn(pipes.ask_for(self)));
        }
        let wanted = |is_wanted: bool| is_wanted.then(pipe).transpose();
        let (theirs, stdin) = wanted(pipes.stdin)?.unzip();
        let (stdout, for_stdout) = wanted(pipes.stdout)?.unzip();
        let (stderr, for_stderr) = wanted(pipes.stderr)?.unzip();
        if let Some(reader) = theirs {
            _ = self.stdin(reader);
        }
        if let Some(writer) = for_stdout {
            _ = self.stdout(writer);
        }
        if let Some(writer) = for_stderr {
            _ = self.stderr(writer);
        }
        let beside_others = STARTS.read().unwrap_or_else(PoisonError::into_inner);
        let started = spawn(self);
        drop(beside_others);
        if let Ok(mut made) = MADE_AHEAD.try_lock() {
            make_ahead_if_nothing_starts(&mut made);
        }
        if pipes.stdin {
            _ = self.stdin(Stdio::null());
        }
        if pipes.stdout {
            _ = self.stdout(Stdio::null());
        }
        if pipes.stderr {
            _ = self.stderr(Stdio::null());
        }
        let mut child = started?;
        child.stdin = stdin.map(|end| OwnedFd::from(end).into());
        child.stdout = stdout.map(|end| OwnedFd::from(end).into());
        child.stderr = stderr.map(|end| OwnedFd::from(end).into());
        Ok(child)
    }

    #[cfg(not(target_vendor = "apple"))]
    fn start_with(&mut self, pipes: Pipes) -> io::Result<Child> {
        spawn(pipes.ask_for(self))
    }

    fn finish(&mut self) -> io::Result<ExitStatus> {
        self.start_with(Pipes::NONE)?.wait()
    }

    fn capture(&mut self) -> io::Result<Output> {
        self.stdin(Stdio::null())
            .start_with(Pipes::OUT)?
            .wait_with_output()
    }
}

#[cfg(target_vendor = "apple")]
fn makes_a_pipe_of_its_own(command: &Command) -> bool {
    let program = Path::new(command.get_program());
    if program.components().nth(1).is_none() && !program.has_root() {
        return command.get_envs().any(|(name, _)| name == "PATH");
    }
    program.is_relative() && command.get_current_dir().is_some()
}

#[expect(
    clippy::disallowed_methods,
    reason = "this is the place where rasp starts programs"
)]
fn spawn(command: &mut Command) -> io::Result<Child> {
    command.spawn()
}

#[expect(
    clippy::disallowed_methods,
    reason = "this is the place where rasp makes pipes"
)]
fn make_a_pipe() -> io::Result<(PipeReader, PipeWriter)> {
    io::pipe()
}

#[cfg(target_vendor = "apple")]
pub fn pipe() -> io::Result<(PipeReader, PipeWriter)> {
    let mut made = MADE_AHEAD.lock().unwrap_or_else(PoisonError::into_inner);
    make_ahead_if_nothing_starts(&mut made);
    if let Some(pipe) = made.pop() {
        return Ok(pipe);
    }
    starting(|| {
        let first = make_a_pipe()?;
        made.extend(pipes_up_to(AT_ONCE));
        Ok(first)
    })
}

#[cfg(target_vendor = "apple")]
fn make_ahead_if_nothing_starts(made: &mut Vec<(PipeReader, PipeWriter)>) {
    let missing = AT_ONCE.saturating_sub(made.len());
    if missing > 0
        && let Ok(alone) = STARTS.try_write()
    {
        made.extend(pipes_up_to(missing));
        drop(alone);
    }
}

#[cfg(target_vendor = "apple")]
fn pipes_up_to(count: usize) -> impl Iterator<Item = (PipeReader, PipeWriter)> {
    (0..count).map_while(|_| make_a_pipe().ok())
}

#[cfg(not(target_vendor = "apple"))]
pub fn pipe() -> io::Result<(PipeReader, PipeWriter)> {
    make_a_pipe()
}

pub fn starting<T>(start: impl FnOnce() -> T) -> T {
    #[cfg(target_vendor = "apple")]
    let _alone = STARTS.write().unwrap_or_else(PoisonError::into_inner);
    start()
}

#[cfg(all(test, target_vendor = "apple"))]
mod tests {
    use std::fs::File;
    use std::io::Read as _;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use nix::fcntl::{FcntlArg, FdFlag, fcntl};

    use super::*;

    const GAP: Duration = Duration::from_millis(300);
    const SLOW: &str = "20";

    #[test]
    fn a_program_that_starts_beside_a_new_pipe_does_not_hold_it_open() {
        let (opened, open) = channel();
        let (mut reader, writer, slow) = std::thread::scope(|scope| {
            let pipe = scope.spawn(move || {
                starting(|| {
                    let (reader, writer) = nix::unistd::pipe().unwrap();
                    opened.send(()).unwrap();
                    std::thread::sleep(GAP);
                    for end in [&reader, &writer] {
                        _ = fcntl(end, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).unwrap();
                    }
                    (File::from(reader), writer)
                })
            });
            open.recv().unwrap();
            let slow = Command::new("sleep").arg(SLOW).start().unwrap();
            let (reader, writer) = pipe.join().unwrap();
            (reader, writer, slow)
        });
        let mut slow = slow;
        drop(writer);
        let (ended, end) = channel();
        drop(std::thread::spawn(move || {
            ended.send(reader.read_to_end(&mut Vec::new()))
        }));
        let heard = end.recv_timeout(Duration::from_secs(10));
        slow.kill().unwrap();
        _ = slow.wait().unwrap();
        assert_eq!(heard.unwrap().unwrap(), 0);
    }

    #[test]
    fn programs_run_side_by_side() {
        let started = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                _ = scope.spawn(|| Command::new("sleep").arg("2").capture().unwrap());
            }
        });
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
