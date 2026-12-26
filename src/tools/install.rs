use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use sha2::{Digest as _, Sha256};
use url::Position;

use crate::output::hex;
use crate::schema::fetch::{SILENT_FOR, Silent, Timeouts, transient};

const BLOCK: u64 = 4 * 1024 * 1024;
const CONNECTIONS_PER_FILE: usize = 6;
const CONNECTIONS: usize = 16;
const LARGEST: u64 = 512 * 1024 * 1024;
const LEFTOVER: (&str, &str) = (".rasp-install-", ".tmp");
const NO_PARTS: &str = "the server stopped sending parts of the file";

pub(super) struct Source<'a> {
    pub(super) what: &'a str,
    pub(super) url: &'a str,
    pub(super) sha256: &'a str,
    pub(super) spans: &'a [(u64, u64)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Block {
    index: usize,
    at: u64,
    start: u64,
    length: u64,
}

enum Broken {
    Network(ureq::Error),
    Disk(std::io::Error),
    NoParts,
}

impl From<ureq::Error> for Broken {
    fn from(error: ureq::Error) -> Self {
        Self::Network(error)
    }
}

struct Slots {
    free: Mutex<usize>,
    changed: Condvar,
}

struct Slot<'a>(&'a Slots);

impl Slots {
    const fn new(free: usize) -> Self {
        Self {
            free: Mutex::new(free),
            changed: Condvar::new(),
        }
    }

    fn take(&self) -> Slot<'_> {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        while *free == 0 {
            free = self
                .changed
                .wait(free)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *free -= 1;
        drop(free);
        Slot(self)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.changed.notify_one();
    }
}

pub(super) struct Client {
    agent: ureq::Agent,
    timeouts: &'static Timeouts,
    block: u64,
    slots: Slots,
    silent: Silent,
}

#[derive(Debug)]
pub(super) struct Download {
    pub(super) file: File,
    pub(super) folder: tempfile::TempDir,
}

pub(super) fn private_folder(home: &Path) -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix(LEFTOVER.0)
        .suffix(LEFTOVER.1)
        .tempdir_in(home)
}

pub(super) fn remove_leftovers(home: &Path, older_than: Duration) {
    let Ok(entries) = std::fs::read_dir(home) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .and_then(|name| name.strip_prefix(LEFTOVER.0)?.strip_suffix(LEFTOVER.1))
            .is_some();
        let old = || {
            let modified = entry.metadata().and_then(|meta| meta.modified());
            modified.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > older_than))
        };
        if ours && old() {
            drop(std::fs::remove_dir_all(entry.path()));
        }
    }
}

impl Download {
    pub(super) fn path(&self) -> PathBuf {
        self.folder.path().join("download")
    }
}

struct Transfer<'a> {
    client: &'a Client,
    source: &'a Source<'a>,
    part: &'a Path,
    progress: &'a Path,
    resolved: Mutex<Option<String>>,
    told: AtomicUsize,
    stopped: AtomicBool,
}

impl Client {
    pub(super) fn new(agent: ureq::Agent, timeouts: &'static Timeouts) -> Self {
        Self {
            agent,
            timeouts,
            block: BLOCK,
            slots: Slots::new(CONNECTIONS),
            silent: Mutex::default(),
        }
    }

    fn silent(&self) -> MutexGuard<'_, BTreeMap<String, Instant>> {
        let mut silent = self.silent.lock().unwrap_or_else(PoisonError::into_inner);
        silent.retain(|_, since| since.elapsed() < SILENT_FOR);
        silent
    }

    pub(super) fn fetch(&self, source: &Source<'_>, part: &Path) -> Result<Download> {
        let Source { what, url, .. } = source;
        let host = host(url)?;
        if self.silent().contains_key(&host) {
            bail!("cannot download {what} from {url}: {host} did not answer a moment ago");
        }
        let progress = part.with_extension("blocks");
        let transfer = Transfer {
            client: self,
            source,
            part,
            progress: &progress,
            resolved: Mutex::default(),
            told: AtomicUsize::new(1),
            stopped: AtomicBool::new(false),
        };
        loop {
            let (resumed, mut download) = match transfer.fill() {
                Err(error) if needs_the_whole_file(&error) => {
                    drop(std::fs::remove_file(&progress));
                    (false, transfer.whole(None)?)
                }
                filled => filled?,
            };
            let digest = digest(&mut download.file)?;
            if digest == source.sha256 {
                _ = download.file.seek(SeekFrom::Start(0))?;
                return Ok(download);
            }
            if !resumed {
                bail!(
                    "checksum mismatch for {}: expected {}, got {digest}",
                    source.url,
                    source.sha256
                );
            }
        }
    }
}

fn needs_the_whole_file(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.to_string() == NO_PARTS
            || matches!(
                cause.downcast_ref::<ureq::Error>(),
                Some(ureq::Error::StatusCode(416))
            )
            || cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == ErrorKind::NotFound)
    })
}

fn digest(file: &mut File) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
}

fn blocks(spans: &[(u64, u64)], size: u64) -> Vec<Block> {
    let mut found = Vec::new();
    let mut at = 0;
    for &(from, to) in spans {
        let mut start = from;
        while start < to {
            let length = size.min(to - start);
            found.push(Block {
                index: found.len(),
                at,
                start,
                length,
            });
            start += length;
            at += length;
        }
    }
    found
}

fn host(url: &str) -> Result<String> {
    Ok(url::Url::parse(url)?[Position::BeforeHost..Position::AfterPort].to_owned())
}

fn total(response: &ureq::http::Response<ureq::Body>, start: u64) -> Option<u64> {
    let range = response.headers().get("content-range")?.to_str().ok()?;
    let (range, total) = range.strip_prefix("bytes ")?.split_once('/')?;
    let (first, _) = range.split_once('-')?;
    (first.parse() == Ok(start)).then_some(())?;
    total.parse().ok()
}

fn within(spans: &[(u64, u64)], at: u64, end: u64) -> Vec<(usize, usize)> {
    let whole = [(at, end)];
    let spans = if spans.is_empty() { &whole } else { spans };
    spans
        .iter()
        .map(|&(from, to)| (from.max(at), to.min(end)))
        .filter(|(from, to)| from < to)
        .filter_map(|(from, to)| {
            Some((
                usize::try_from(from - at).ok()?,
                usize::try_from(to - at).ok()?,
            ))
        })
        .collect()
}

fn pour(
    mut body: impl std::io::Read,
    mut write: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> Result<(), Broken> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = body.read(&mut buffer).map_err(ureq::Error::from)?;
        if read == 0 {
            return Ok(());
        }
        write(buffer.get(..read).unwrap_or_default()).map_err(Broken::Disk)?;
    }
}

fn copy(
    mut response: ureq::http::Response<ureq::Body>,
    file: &mut File,
    left: &mut Block,
) -> Result<(), Broken> {
    if response.status() != 206 || total(&response, left.start).is_none() {
        return Err(Broken::NoParts);
    }
    _ = file.seek(SeekFrom::Start(left.at)).map_err(Broken::Disk)?;
    let body = response.body_mut().as_reader().take(left.length);
    pour(body, |bytes| {
        file.write_all(bytes)?;
        let written = u64::try_from(bytes.len()).unwrap_or_default();
        left.at += written;
        left.start += written;
        left.length -= written;
        Ok(())
    })?;
    if left.length == 0 {
        return Ok(());
    }
    Err(ureq::Error::Io(std::io::Error::new(
        ErrorKind::UnexpectedEof,
        "the connection was closed early",
    ))
    .into())
}

impl Transfer<'_> {
    fn header(&self, total: u64) -> String {
        format!("{} {total} {}", self.source.sha256, self.client.block)
    }

    fn saved(&self) -> Option<(u64, BTreeSet<usize>)> {
        let text = std::fs::read_to_string(self.progress).ok()?;
        let mut lines = text
            .split_inclusive('\n')
            .filter_map(|line| line.strip_suffix('\n'));
        let header = lines.next()?;
        let total: u64 = header.split(' ').nth(1)?.parse().ok()?;
        let fits = std::fs::metadata(self.part).is_ok_and(|meta| meta.len() == total);
        (fits && header == self.header(total)).then_some(())?;
        Some((total, lines.filter_map(|line| line.parse().ok()).collect()))
    }

    fn folder(&self) -> std::io::Result<tempfile::TempDir> {
        private_folder(self.part.parent().unwrap_or_else(|| Path::new(".")))
    }

    fn take(&self) -> Result<Download> {
        let take = || {
            let folder = self.folder()?;
            let path = folder.path().join("download");
            super::managed::rename(self.part, &path)?;
            drop(std::fs::remove_file(self.progress));
            let file = File::open(path)?;
            Ok(Download { file, folder })
        };
        take().map_err(|error: std::io::Error| anyhow::Error::new(error).context(self.unwritable()))
    }

    fn start(&self, total: u64) -> std::io::Result<()> {
        drop(std::fs::remove_file(self.progress));
        File::create(self.part)?.set_len(total)?;
        std::fs::write(self.progress, format!("{}\n", self.header(total)))
    }

    fn fill(&self) -> Result<(bool, Download)> {
        let spans = self.source.spans;
        if let Some((total, done)) = self.saved() {
            let whole = [(0, total)];
            let spans = if spans.is_empty() { &whole } else { spans };
            let mut left = blocks(spans, self.client.block);
            left.retain(|block| !done.contains(&block.index));
            self.finish(left, None)?;
            return Ok((true, self.take()?));
        }
        let first = if spans.is_empty() {
            Block {
                index: 0,
                at: 0,
                start: 0,
                length: self.client.block,
            }
        } else {
            *blocks(spans, self.client.block)
                .first()
                .context("the tool has no bytes to download")?
        };
        let slot = self.client.slots.take();
        let mut failures = 0;
        let response = loop {
            match self.ask(first) {
                Ok(response) => break response,
                Err(error) => failures = self.pause(error, failures)?,
            }
        };
        let Some(length) = total(&response, first.start).filter(|_| response.status() == 206)
        else {
            drop(slot);
            let whole = self.whole((response.status() != 206).then_some(response))?;
            return Ok((false, whole));
        };
        if length > LARGEST {
            bail!("{} is larger than {LARGEST} bytes", self.source.url);
        }
        let whole = [(0, length)];
        let spans = if spans.is_empty() { &whole } else { spans };
        let plan = blocks(spans, self.client.block);
        self.start(plan.iter().map(|block| block.length).sum())
            .with_context(|| self.unwritable())?;
        self.finish(plan, Some((response, slot)))?;
        Ok((false, self.take()?))
    }

    fn finish(
        &self,
        blocks: Vec<Block>,
        first: Option<(ureq::http::Response<ureq::Body>, Slot<'_>)>,
    ) -> Result<()> {
        let workers = CONNECTIONS_PER_FILE.min(blocks.len());
        let mut queue = VecDeque::from(blocks);
        let first = first.and_then(|(response, slot)| Some((queue.pop_front()?, response, slot)));
        let queue = Mutex::new(queue);
        let work = || -> Result<()> {
            loop {
                let next = queue
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front();
                let Some(block) = next.filter(|_| !self.stopped.load(Ordering::Relaxed)) else {
                    return Ok(());
                };
                let slot = self.client.slots.take();
                self.block(block, None)
                    .inspect_err(|_| self.stopped.store(true, Ordering::Relaxed))?;
                drop(slot);
            }
        };
        std::thread::scope(|scope| {
            let start = |_| std::thread::Builder::new().spawn_scoped(scope, work).ok();
            let others: Vec<_> = (1..workers).map_while(start).collect();
            let mut result = match first {
                Some((block, response, slot)) => {
                    let result = self
                        .block(block, Some(response))
                        .inspect_err(|_| self.stopped.store(true, Ordering::Relaxed));
                    drop(slot);
                    result
                }
                None => Ok(()),
            };
            result = result.and_then(|()| work());
            for other in others {
                let joined = other
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("the download panicked")));
                result = result.and(joined);
            }
            result
        })
    }

    fn resolved(&self) -> MutexGuard<'_, Option<String>> {
        self.resolved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ask(&self, block: Block) -> Result<ureq::http::Response<ureq::Body>, Broken> {
        let last = block.start + block.length - 1;
        let known = self.resolved().clone();
        let ask = |url: &str| {
            self.client
                .agent
                .get(url)
                .header("range", format!("bytes={}-{last}", block.start))
                .header("accept-encoding", "identity")
                .call()
        };
        if let Some(url) = known {
            match ask(&url) {
                Err(ureq::Error::StatusCode(400..=428)) => {}
                other => return Ok(other?),
            }
        }
        let response = ask(self.source.url)?;
        let uri = ureq::ResponseExt::get_uri(&response).to_string();
        *self.resolved() = Some(uri);
        Ok(response)
    }

    fn block(
        &self,
        block: Block,
        mut response: Option<ureq::http::Response<ureq::Body>>,
    ) -> Result<()> {
        let mut file = File::options()
            .write(true)
            .open(self.part)
            .with_context(|| self.unwritable())?;
        let mut left = block;
        let mut failures = 0;
        while left.length > 0 {
            let before = left.length;
            let result = response
                .take()
                .map_or_else(|| self.ask(left), Ok)
                .and_then(|response| copy(response, &mut file, &mut left));
            if let Err(error) = result {
                if self.stopped.load(Ordering::Relaxed) {
                    return Ok(());
                }
                *self.resolved() = None;
                if before - left.length >= 64 * 1024 {
                    failures = 0;
                }
                failures = self.pause(error, failures)?;
            }
        }
        File::options()
            .append(true)
            .open(self.progress)
            .and_then(|mut progress| progress.write_all(format!("{}\n", block.index).as_bytes()))
            .with_context(|| self.unwritable())
    }

    fn whole(&self, mut response: Option<ureq::http::Response<ureq::Body>>) -> Result<Download> {
        let folder = self.folder().with_context(|| self.unwritable())?;
        let path = folder.path().join("download");
        let mut failures = 0;
        loop {
            let ask = || {
                let request = self.client.agent.get(self.source.url);
                let request = request.header("accept-encoding", "identity");
                request.call().map_err(Broken::from)
            };
            let result = response
                .take()
                .map_or_else(ask, Ok)
                .and_then(|mut response| {
                    let mut file = File::create(&path).map_err(Broken::Disk)?;
                    let mut at = 0;
                    let body = response.body_mut().as_reader().take(LARGEST);
                    pour(body, |bytes| {
                        let end = at + u64::try_from(bytes.len()).unwrap_or_default();
                        for (from, to) in within(self.source.spans, at, end) {
                            file.write_all(bytes.get(from..to).unwrap_or_default())?;
                        }
                        at = end;
                        Ok(())
                    })
                });
            match result {
                Ok(()) => {
                    drop(std::fs::remove_file(self.part));
                    let file = File::open(&path).with_context(|| self.unwritable())?;
                    return Ok(Download { file, folder });
                }
                Err(error) => failures = self.pause(error, failures)?,
            }
        }
    }

    fn unwritable(&self) -> String {
        format!("cannot write {}", self.part.display())
    }

    fn pause(&self, error: Broken, failures: usize) -> Result<usize> {
        let Source { what, url, .. } = self.source;
        let (error, again, silent) = match error {
            Broken::Network(error) => {
                let again = transient(&error);
                let silent = again && !matches!(error, ureq::Error::StatusCode(_));
                (anyhow::Error::new(error), again, silent)
            }
            Broken::Disk(error) => return Err(error).with_context(|| self.unwritable()),
            Broken::NoParts => (anyhow::anyhow!(NO_PARTS), true, false),
        };
        let backoff = if self.client.silent().is_empty() {
            self.client.timeouts.backoff
        } else {
            &[]
        };
        let attempt = failures + 1;
        let Some(pause) = backoff.get(failures).filter(|_| again) else {
            let mut tries = String::new();
            if attempt > 1 {
                _ = write!(tries, " after {attempt} attempts");
            }
            if silent {
                _ = self.client.silent().insert(host(url)?, Instant::now());
            }
            return Err(error.context(format!("cannot download {what} from {url}{tries}")));
        };
        if self.told.fetch_max(attempt + 1, Ordering::Relaxed) <= attempt {
            let attempts = backoff.len() + 1;
            drop(writeln!(
                std::io::stderr().lock(),
                "rasp: retrying download of {what} (attempt {} of {attempts}): {error}",
                attempt + 1
            ));
        }
        std::thread::sleep(*pause);
        Ok(attempt)
    }
}

pub(super) struct Hold(Option<File>);

pub(super) fn hold(path: &Path, part: &Path, what: &str, patience: Duration) -> Result<Hold> {
    let mut options = File::options();
    _ = options.read(true).write(true).create(true).truncate(false);
    let Ok(file) = options.open(path) else {
        return Ok(Hold(None));
    };
    let changed = || {
        [part.to_owned(), part.with_extension("blocks")].map(|path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok()
        })
    };
    let state = || {
        let meta = file.metadata().ok()?;
        Some((meta.len(), meta.modified().ok()))
    };
    let before = state();
    let started = Instant::now();
    let mut told = false;
    let mut progress = (started, changed());
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(_)) => return Ok(Hold(None)),
        }
        std::thread::sleep(Duration::from_millis(20));
        let now = changed();
        if now != progress.1 {
            progress = (Instant::now(), now);
        } else if progress.0.elapsed() > patience {
            return Ok(Hold(None));
        }
        if !told && started.elapsed() > Duration::from_secs(1) {
            told = true;
            drop(writeln!(
                std::io::stderr().lock(),
                "rasp: waiting for another rasp that installs {what}"
            ));
        }
    }
    if state() != before
        && let Ok(reason) = std::io::read_to_string(&file)
        && !reason.is_empty()
    {
        bail!(reason);
    }
    file.set_len(0)?;
    Ok(Hold(Some(file)))
}

impl Hold {
    pub(super) const fn is_alone(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn fail(&self, reason: &str) {
        if let Some(mut file) = self.0.as_ref() {
            drop(file.write_all(reason.as_bytes()));
        }
    }
}

pub(super) fn say_once(text: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Ordering::Relaxed) {
        drop(writeln!(std::io::stderr().lock(), "rasp: {text}"));
    }
}

pub(super) fn has_no_room(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<std::io::Error>().is_some_and(|error| {
            matches!(
                error.kind(),
                ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::ReadOnlyFilesystem
            )
        })
    })
}

#[cfg(unix)]
pub(super) fn spare_dir(create: bool) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _};
    let user = nix::unistd::geteuid().as_raw();
    let dir = tempfile::env::temp_dir().join(format!("rasp-tools-{user}"));
    if create {
        drop(std::fs::DirBuilder::new().mode(0o700).create(&dir));
    }
    let meta = std::fs::symlink_metadata(&dir).ok()?;
    (meta.is_dir() && meta.uid() == user && meta.mode() & 0o022 == 0).then_some(dir)
}

#[cfg(not(unix))]
pub(super) fn spare_dir(create: bool) -> Option<PathBuf> {
    let dir = tempfile::env::temp_dir().join("rasp-tools");
    if create {
        std::fs::create_dir_all(&dir).ok()?;
    }
    dir.is_dir().then_some(dir)
}

#[cfg(test)]
mod tests;
