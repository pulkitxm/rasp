use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, bail};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::engine::Request;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Job {
    pub(super) key: String,
    pub(super) root: PathBuf,
    pub(super) paths: Vec<PathBuf>,
    pub(super) rules: Vec<String>,
}

impl Job {
    pub(super) fn of(request: &Request<'_>) -> Self {
        Self {
            key: key(request),
            root: request.root.to_path_buf(),
            paths: request.paths.clone(),
            rules: request.rule_filter.clone(),
        }
    }
}

fn key(request: &Request<'_>) -> String {
    let parts = (
        request.root,
        &request.paths,
        &request.rule_filter,
        request.config,
        crate::cache::dir_inside(request.root),
    );
    let text = format!("{parts:?}");
    format!("{:032x}", crate::cache::content(text.as_bytes()))
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Ask {
    Check {
        job: Job,
        top: (u64, u64),
        only: Option<Vec<PathBuf>>,
        patience: Duration,
    },
    Status,
    Stop,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum Reply<O> {
    Known { outcome: O, changed: Vec<PathBuf> },
    Pick { files: Vec<PathBuf> },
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
}

pub(super) fn send(mut stream: &UnixStream, message: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    Ok(())
}

pub(super) fn receive<T: DeserializeOwned>(stream: &UnixStream) -> Result<T> {
    let mut line = Vec::new();
    _ = BufReader::with_capacity(1 << 16, stream).read_until(b'\n', &mut line)?;
    if line.pop() != Some(b'\n') {
        bail!("the message was cut short");
    }
    Ok(serde_json::from_slice(&line)?)
}
