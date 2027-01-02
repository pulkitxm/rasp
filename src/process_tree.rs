use std::io::Result;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};

#[cfg(unix)]
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, WaitIdStatus};

#[cfg(unix)]
#[derive(Debug)]
pub(crate) struct ProcessTree {
    leader: std::process::Child,
    ended: Option<ExitStatus>,
}

#[cfg(unix)]
impl ProcessTree {
    pub(crate) fn spawn(command: &mut Command) -> Result<Self> {
        use std::os::unix::process::CommandExt as _;
        Self::foreground(command.process_group(0))
    }

    pub(crate) fn foreground(command: &mut Command) -> Result<Self> {
        Ok(Self {
            leader: command.spawn()?,
            ended: None,
        })
    }

    pub(crate) fn id(&self) -> u32 {
        self.leader.id()
    }

    pub(crate) const fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.leader.stdin.take()
    }

    pub(crate) const fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.leader.stdout.take()
    }

    pub(crate) const fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.leader.stderr.take()
    }

    pub(crate) fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        if self.ended.is_none() {
            self.ended = seen(self.id(), WaitIdOptions::NOHANG)?.and_then(|seen| status(&seen));
        }
        Ok(self.ended)
    }

    pub(crate) fn try_wait_unless_asked(&mut self) -> Result<Option<ExitStatus>> {
        const ASKS: [Signal; 2] = [Signal::TTIN, Signal::TTOU];
        let Some(seen) = seen(self.id(), WaitIdOptions::NOHANG | WaitIdOptions::STOPPED)? else {
            return Ok(None);
        };
        let stopped_by = seen.stopping_signal();
        if ASKS.iter().any(|ask| stopped_by == Some(ask.as_raw())) {
            self.kill();
            return Err(std::io::Error::other(
                "it waits for an answer on the terminal, and rasp cannot pass one on",
            ));
        }
        Ok(status(&seen))
    }

    pub(crate) fn wait(&mut self) -> Result<ExitStatus> {
        drop(self.leader.stdin.take());
        loop {
            if let Some(status) = seen(self.id(), WaitIdOptions::empty())?
                .as_ref()
                .and_then(status)
            {
                return Ok(status);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    pub(crate) fn kill(&mut self) {
        if is_a_child(self.id()) {
            kill_group(self.id());
            drop(self.leader.kill());
            drop(self.wait());
            #[cfg(target_os = "linux")]
            crate::child::wait_until_nothing_lives_in_the_group(self.id());
        }
    }
}

#[cfg(unix)]
impl Drop for ProcessTree {
    fn drop(&mut self) {
        drop(self.leader.try_wait());
    }
}

#[cfg(unix)]
fn number(id: u32) -> Result<Pid> {
    let id = i32::try_from(id).ok().and_then(Pid::from_raw);
    id.ok_or_else(|| std::io::ErrorKind::InvalidInput.into())
}

#[cfg(unix)]
fn seen(id: u32, how: WaitIdOptions) -> Result<Option<WaitIdStatus>> {
    let how = how | WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    let child = WaitId::Pid(number(id)?);
    Ok(rustix::io::retry_on_intr(|| {
        rustix::process::waitid(child.clone(), how)
    })?)
}

#[cfg(unix)]
fn status(seen: &WaitIdStatus) -> Option<ExitStatus> {
    use std::os::unix::process::ExitStatusExt as _;
    const DUMPED: i32 = 0x80;
    let raw = seen
        .exit_status()
        .map(|code| (code & 0xff) << 8)
        .or_else(|| {
            let dumped = if seen.dumped() { DUMPED } else { 0 };
            seen.terminating_signal().map(|signal| signal | dumped)
        })?;
    Some(ExitStatus::from_raw(raw))
}

#[cfg(unix)]
pub(crate) fn forget_the_ended() {
    let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG;
    while matches!(rustix::process::waitid(WaitId::All, how), Ok(Some(_))) {}
}

#[cfg(unix)]
pub(crate) fn is_a_child(id: u32) -> bool {
    seen(id, WaitIdOptions::NOHANG).is_ok()
}

#[cfg(unix)]
pub(crate) fn runs(child: u32) -> bool {
    seen(child, WaitIdOptions::NOHANG)
        .is_ok_and(|seen| seen.is_none_or(|seen| status(&seen).is_none()))
}

#[cfg(windows)]
pub(crate) fn runs(child: u32) -> bool {
    let pid = sysinfo::Pid::from_u32(child);
    let mut system = sysinfo::System::new();
    _ = system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().without_tasks(),
    );
    system.process(pid).is_some()
}

#[cfg(unix)]
const KILL_ATTEMPTS: u32 = if cfg!(target_os = "linux") { 1 } else { 250 };

#[cfg(unix)]
pub(crate) fn kill_group(child: u32) {
    kill_group_until_it_is_gone(child, KILL_ATTEMPTS);
}

#[cfg(unix)]
pub(crate) fn kill_group_until_it_is_gone(child: u32, attempts: u32) {
    let Ok(group) = number(child) else {
        return;
    };
    for attempt in 0..attempts {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if !is_a_child(child) || rustix::process::kill_process_group(group, Signal::KILL).is_err() {
            return;
        }
    }
}

#[cfg(unix)]
pub(crate) fn kill_own_group() {
    _ = rustix::process::kill_process_group(rustix::process::getpid(), Signal::KILL);
}

#[cfg(unix)]
pub(crate) fn signal(child: u32, signal: Signal) {
    if is_a_child(child)
        && let Ok(child) = number(child)
    {
        _ = rustix::process::kill_process(child, signal);
    }
}

#[cfg(unix)]
pub(crate) fn ask_to_end(child: u32) {
    signal(child, Signal::TERM);
}

#[cfg(windows)]
#[derive(Debug)]
pub(crate) struct ProcessTree {
    leader: Box<dyn process_wrap::std::ChildWrapper>,
    ends_with_rasp: std::sync::Arc<win32job::Job>,
}

#[cfg(unix)]
pub(crate) const fn spare_the_started() {}

#[cfg(windows)]
pub(crate) use crate::cradle::spare_the_started;

#[cfg(windows)]
#[derive(Debug)]
struct EndWithRasp(std::sync::Arc<win32job::Job>);

#[cfg(windows)]
impl process_wrap::std::CommandWrapper for EndWithRasp {
    fn wrap_child(
        &mut self,
        mut suspended: Box<dyn process_wrap::std::ChildWrapper>,
        _core: &process_wrap::std::CommandWrap,
    ) -> Result<Box<dyn process_wrap::std::ChildWrapper>> {
        use std::os::windows::io::AsRawHandle as _;
        let assigned = suspended
            .process_handle()
            .ok_or_else(|| std::io::Error::other("the child has no process handle"))
            .and_then(|handle| {
                self.0
                    .assign_process(handle.as_raw_handle().addr().cast_signed())
                    .map_err(std::io::Error::other)
            });
        if let Err(error) = assigned {
            drop(suspended.start_kill());
            return Err(error);
        }
        Ok(suspended)
    }
}

#[cfg(windows)]
impl ProcessTree {
    pub(crate) fn spawn(command: &mut Command) -> Result<Self> {
        use process_wrap::std::{CommandWrap, JobObject};
        let mut limits = win32job::ExtendedLimitInfo::new();
        _ = limits.limit_kill_on_job_close();
        let job = win32job::Job::create_with_limit_info(&limits).map_err(std::io::Error::other)?;
        let ends_with_rasp = std::sync::Arc::new(job);
        let mut wrapped = CommandWrap::from(std::mem::replace(command, Command::new("")));
        _ = wrapped
            .wrap(EndWithRasp(std::sync::Arc::clone(&ends_with_rasp)))
            .wrap(JobObject);
        let starting = crate::cradle::Starting::new();
        let leader = wrapped.spawn();
        drop(starting);
        *command = wrapped.into_command();
        Ok(Self {
            leader: leader?,
            ends_with_rasp,
        })
    }

    pub(crate) fn foreground(command: &mut Command) -> Result<Self> {
        Self::spawn(command)
    }

    pub(crate) fn id(&self) -> u32 {
        self.leader.id()
    }

    pub(crate) fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.leader.stdin().take()
    }

    pub(crate) fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.leader.stdout().take()
    }

    pub(crate) fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.leader.stderr().take()
    }

    pub(crate) fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        let status = self.leader.inner_mut().try_wait()?;
        if status.is_some() {
            self.keep_background_processes();
        }
        Ok(status)
    }

    pub(crate) fn try_wait_unless_asked(&mut self) -> Result<Option<ExitStatus>> {
        self.try_wait()
    }

    pub(crate) fn wait(&mut self) -> Result<ExitStatus> {
        let status = self.leader.inner_mut().wait()?;
        self.keep_background_processes();
        Ok(status)
    }

    pub(crate) fn kill(&mut self) {
        drop(self.leader.start_kill());
        drop(self.leader.inner_mut().wait());
        self.kill_until_nothing_runs();
    }

    fn kill_until_nothing_runs(&mut self) {
        const GONE_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);
        let asked = std::time::Instant::now();
        while self.runs_something() && asked.elapsed() < GONE_WITHIN {
            std::thread::sleep(std::time::Duration::from_millis(1));
            drop(self.leader.start_kill());
        }
    }

    fn runs_something(&self) -> bool {
        let job = self.ends_with_rasp.query_basic_and_io_accounting_info();
        job.is_ok_and(|job| job.active_processes > 0)
    }

    pub(crate) fn hold(mut self) -> Result<ExitStatus> {
        let status = self.leader.inner_mut().wait();
        drop(self.leader.start_kill());
        self.kill_until_nothing_runs();
        status
    }

    pub(crate) fn members(&self) -> Option<Vec<sysinfo::Pid>> {
        let members = self.ends_with_rasp.query_process_id_list().ok()?;
        Some(members.into_iter().map(sysinfo::Pid::from).collect())
    }

    pub(crate) fn processor_time(&self) -> Option<std::time::Duration> {
        let used = self.ends_with_rasp.query_basic_and_io_accounting_info();
        used.ok()
            .map(|used| used.total_user_time.saturating_add(used.total_kernel_time))
    }

    pub(crate) fn outlive_rasp(&self) {
        self.keep_background_processes();
        spare_the_started();
    }

    fn keep_background_processes(&self) {
        drop(
            self.ends_with_rasp
                .set_extended_limit_info(&win32job::ExtendedLimitInfo::new()),
        );
    }
}
