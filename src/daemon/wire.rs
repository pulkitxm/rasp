use std::io::{Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, FdFlag, fcntl};
use nix::sys::socket::{AddressFamily, SockFlag, SockType, UnixAddr};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::engine::{Request, Unseen};

const MOST_BYTES: usize = 256 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Job {
    pub(super) key: String,
    pub(super) root: PathBuf,
    pub(super) rules: Vec<String>,
}

impl Job {
    pub(super) fn of(request: &Request<'_>) -> Result<Self> {
        Ok(Self {
            key: key(request)?,
            root: request.root.to_path_buf(),
            rules: request.rule_filter.clone(),
        })
    }
}

fn key(request: &Request<'_>) -> Result<String> {
    let home = request.tree.home(request.root)?;
    let parts = (
        request.root,
        &request.rule_filter,
        &home.config,
        crate::cache::dir_inside(request.root),
        crate::cache::base_dir(request.root),
    );
    let text = format!("{parts:?}");
    Ok(format!("{:032x}", crate::cache::content(text.as_bytes())))
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Ask {
    Check {
        job: Job,
        top: (u64, u64),
        patience: Duration,
    },
    Status,
    Stop,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply<O> {
    Known {
        outcome: O,
        changed: Vec<PathBuf>,
        left_out: Vec<PathBuf>,
        behind: Vec<PathBuf>,
    },
    Miss,
    Status(Status),
    Stopping,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Status {
    pub(super) pid: u32,
    pub(super) project: PathBuf,
    pub(super) uptime_seconds: u64,
    pub(super) files: usize,
    pub(super) answers: usize,
    pub(super) served: u64,
    pub(super) missed: u64,
    pub(super) watching: bool,
    pub(super) refused: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Shadow<O> {
    pub(super) build: String,
    pub(super) key: String,
    pub(super) outcome: O,
    pub(super) files: Vec<PathBuf>,
    pub(super) dirs: Vec<PathBuf>,
    pub(super) left_out: Vec<PathBuf>,
    pub(super) unseen: Vec<Unseen>,
    pub(super) large: bool,
    pub(super) nested: bool,
    pub(super) reads_more: bool,
}

pub(super) fn send(mut stream: &UnixStream, message: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    Ok(())
}

pub(super) fn receive<T: DeserializeOwned>(mut stream: &UnixStream, within: Duration) -> Result<T> {
    let begun = Instant::now();
    let mut line = Vec::new();
    let mut part = vec![0; 1 << 16];
    while line.last() != Some(&b'\n') {
        let left = within.saturating_sub(begun.elapsed());
        if left.is_zero() || line.len() > MOST_BYTES {
            bail!("the message took too long");
        }
        if let Err(error) = stream.set_read_timeout(Some(left))
            && error.raw_os_error().map(Errno::from_raw) != Some(Errno::EINVAL)
        {
            return Err(error.into());
        }
        let read = stream.read(&mut part)?;
        if read == 0 {
            bail!("the message was cut short");
        }
        line.extend_from_slice(part.get(..read).unwrap_or_default());
    }
    Ok(serde_json::from_slice(&line)?)
}

pub(super) enum Line {
    Open(UnixStream),
    Busy,
    Dead,
}

pub(super) fn connect(socket: &Path) -> Line {
    let line = || {
        let address = UnixAddr::new(socket).map_err(|_| Line::Dead)?;
        let fd = nix::sys::socket::socket(
            AddressFamily::Unix,
            SockType::Stream,
            SockFlag::empty(),
            None,
        )
        .map_err(|_| Line::Dead)?;
        _ = fcntl(&fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC));
        let stream = UnixStream::from(fd);
        stream.set_nonblocking(true).map_err(|_| Line::Dead)?;
        match nix::sys::socket::connect(stream.as_raw_fd(), &address) {
            Ok(()) => {}
            Err(Errno::EAGAIN | Errno::EINPROGRESS) => return Err(Line::Busy),
            Err(_) => return Err(Line::Dead),
        }
        stream.set_nonblocking(false).map_err(|_| Line::Dead)?;
        Ok(stream)
    };
    line().map_or_else(|other| other, Line::Open)
}

#[cfg(test)]
mod tests;
