use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use etcetera::BaseStrategy as _;
use serde::Serialize;
use serde::de::DeserializeOwned;
use xxhash_rust::xxh3::{Xxh3, xxh3_64, xxh3_128};

const MAGIC: &[u8; 8] = b"RASPRC02";
const RACY_WINDOW: Duration = Duration::from_secs(2);
const SPARE_ENTRIES: usize = 50_000;

pub(crate) fn disabled() -> bool {
    std::env::var_os("RASP_NO_CACHE").is_some_and(|value| !value.is_empty() && value != "0")
}

pub(crate) fn base_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("RASP_CACHE_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    etcetera::choose_base_strategy()
        .ok()
        .map(|base| base.cache_dir().join("rasp").join("results"))
}

pub(crate) fn repo_key(root: &Path) -> String {
    format!("{:016x}", xxh3_64(root.as_os_str().as_encoded_bytes()))
}

pub(crate) fn repo_dir(root: &Path) -> Option<PathBuf> {
    base_dir().map(|dir| dir.join(repo_key(root)))
}

fn build_id() -> u128 {
    static ID: std::sync::LazyLock<u128> = std::sync::LazyLock::new(|| {
        let mut hasher = Xxh3::new();
        hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
        if let Ok(meta) = std::env::current_exe().and_then(std::fs::metadata) {
            hasher.update(&meta.len().to_le_bytes());
            if let Ok(modified) = meta.modified() {
                hasher.update(&nanos(modified).to_le_bytes());
            }
        }
        hasher.digest128()
    });
    *ID
}

pub(crate) fn namespace(tool: &str, parts: &[&str]) -> u128 {
    let mut hasher = Xxh3::new();
    hasher.update(&build_id().to_le_bytes());
    hasher.update(tool.as_bytes());
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hasher.digest128()
}

fn nanos(time: SystemTime) -> i128 {
    time.duration_since(UNIX_EPOCH).map_or_else(
        |before| -i128::try_from(before.duration().as_nanos()).unwrap_or(i128::MAX),
        |after| i128::try_from(after.as_nanos()).unwrap_or(i128::MAX),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: i128,
}

impl Stamp {
    const UNKNOWN: Self = Self {
        size: u64::MAX,
        modified: i128::MIN,
    };

    fn of(meta: &std::fs::Metadata) -> Self {
        let Ok(modified) = meta.modified() else {
            return Self::UNKNOWN;
        };
        let recent = SystemTime::now()
            .duration_since(modified)
            .map_or(true, |age| age < RACY_WINDOW);
        if recent {
            return Self::UNKNOWN;
        }
        Self {
            size: meta.len(),
            modified: nanos(modified),
        }
    }

    fn known(self) -> bool {
        self != Self::UNKNOWN
    }
}

#[derive(Debug, Clone)]
struct Entry {
    stamp: Stamp,
    content: u128,
    namespace: u128,
    payload: Arc<[u8]>,
    touched: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Counters {
    pub(crate) hits: usize,
    pub(crate) misses: usize,
}

#[derive(Debug, Default)]
struct State {
    namespace: u128,
    entries: HashMap<String, Entry>,
}

#[derive(Debug)]
pub(crate) struct ResultCache {
    file: Option<PathBuf>,
    state: Mutex<State>,
    dirty: AtomicBool,
    hits: AtomicUsize,
    misses: AtomicUsize,
}

static RESIDENT: std::sync::OnceLock<Mutex<HashMap<PathBuf, Arc<ResultCache>>>> =
    std::sync::OnceLock::new();

pub(crate) fn keep_resident() {
    _ = RESIDENT.get_or_init(Mutex::default);
}

pub(crate) fn acquire(root: &Path, tool: &str, namespace: u128) -> Arc<ResultCache> {
    let Some(resident) = RESIDENT.get() else {
        return Arc::new(ResultCache::open(root, tool, namespace));
    };
    let key = root.join(format!("#{tool}"));
    let mut map = resident
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cache = map
        .entry(key)
        .or_insert_with(|| Arc::new(ResultCache::open(root, tool, namespace)));
    cache.retarget(namespace);
    Arc::clone(cache)
}

pub(crate) fn resident_caches() -> Vec<Arc<ResultCache>> {
    RESIDENT.get().map_or_else(Vec::new, |resident| {
        resident
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .map(Arc::clone)
            .collect()
    })
}

pub(crate) struct Computed<T> {
    pub(crate) value: T,
    pub(crate) cacheable: bool,
}

impl<T> Computed<T> {
    pub(crate) const fn keep(value: T) -> Self {
        Self {
            value,
            cacheable: true,
        }
    }

    pub(crate) const fn skip(value: T) -> Self {
        Self {
            value,
            cacheable: false,
        }
    }
}

impl ResultCache {
    pub(crate) fn off() -> Self {
        Self {
            file: None,
            state: Mutex::default(),
            dirty: AtomicBool::new(false),
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
        }
    }

    pub(crate) fn open(root: &Path, tool: &str, namespace: u128) -> Self {
        if disabled() {
            return Self::off();
        }
        let Some(file) = repo_dir(root).map(|dir| dir.join(format!("{tool}.bin"))) else {
            return Self::off();
        };
        let entries = std::fs::read(&file)
            .ok()
            .and_then(|bytes| decode(&bytes))
            .unwrap_or_default();
        Self {
            file: Some(file),
            state: Mutex::new(State { namespace, entries }),
            dirty: AtomicBool::new(false),
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
        }
    }

    #[cfg(test)]
    fn at(file: PathBuf, namespace: u128) -> Self {
        let entries = std::fs::read(&file)
            .ok()
            .and_then(|bytes| decode(&bytes))
            .unwrap_or_default();
        Self {
            file: Some(file),
            state: Mutex::new(State { namespace, entries }),
            dirty: AtomicBool::new(false),
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
        }
    }

    pub(crate) const fn enabled(&self) -> bool {
        self.file.is_some()
    }

    fn retarget(&self, namespace: u128) {
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
        let mut state = self.lock();
        state.namespace = namespace;
        for entry in state.entries.values_mut() {
            entry.touched = false;
        }
    }

    pub(crate) fn counters(&self) -> Counters {
        Counters {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn get_or_compute<T, F>(&self, path: &Path, rel: &str, compute: F) -> Option<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce(Option<Vec<u8>>) -> Option<Computed<T>>,
    {
        if !self.enabled() {
            return compute(None).map(|computed| computed.value);
        }
        let (namespace, known) = {
            let state = self.lock();
            (state.namespace, state.entries.get(rel).cloned())
        };
        let Ok(meta) = std::fs::metadata(path) else {
            return compute(None).map(|computed| computed.value);
        };
        let stamp = Stamp::of(&meta);
        if let Some(entry) = &known
            && entry.namespace == namespace
            && stamp.known()
            && entry.stamp == stamp
            && let Some(value) = self.hit(rel, entry, stamp)
        {
            return Some(value);
        }
        let Ok(bytes) = std::fs::read(path) else {
            return compute(None).map(|computed| computed.value);
        };
        let content = xxh3_128(&bytes);
        if let Some(entry) = &known
            && entry.namespace == namespace
            && entry.content == content
            && let Some(value) = self.hit(rel, entry, stamp)
        {
            return Some(value);
        }
        _ = self.misses.fetch_add(1, Ordering::Relaxed);
        let computed = compute(Some(bytes))?;
        if computed.cacheable
            && let Ok(payload) = serde_json::to_vec(&computed.value)
        {
            _ = self.lock().entries.insert(
                rel.to_owned(),
                Entry {
                    stamp,
                    content,
                    namespace,
                    payload: payload.into(),
                    touched: true,
                },
            );
            self.dirty.store(true, Ordering::Relaxed);
        }
        Some(computed.value)
    }

    fn hit<T: DeserializeOwned>(&self, rel: &str, entry: &Entry, stamp: Stamp) -> Option<T> {
        let value = serde_json::from_slice(&entry.payload).ok()?;
        _ = self.hits.fetch_add(1, Ordering::Relaxed);
        if let Some(stored) = self.lock().entries.get_mut(rel) {
            stored.touched = true;
            if stored.stamp != stamp {
                stored.stamp = stamp;
                self.dirty.store(true, Ordering::Relaxed);
            }
        }
        Some(value)
    }

    pub(crate) fn save(&self) -> Result<()> {
        let Some(file) = &self.file else {
            return Ok(());
        };
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let bytes = {
            let mut state = self.lock();
            let entries = &mut state.entries;
            let touched = entries.values().filter(|e| e.touched).count();
            if touched > 0 && entries.len() > touched + SPARE_ENTRIES {
                entries.retain(|_, entry| entry.touched);
            }
            encode(entries)
        };
        let dir = file.parent().context("cache file has no parent")?;
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let temp = dir.join(format!(
            ".{}.{}.tmp",
            file.file_name().and_then(|n| n.to_str()).unwrap_or("cache"),
            std::process::id()
        ));
        let mut out = std::fs::File::create(&temp)?;
        out.write_all(&bytes)?;
        drop(out);
        std::fs::rename(&temp, file)?;
        Ok(())
    }
}

impl Drop for ResultCache {
    fn drop(&mut self) {
        drop(self.save());
    }
}

fn encode(entries: &HashMap<String, Entry>) -> Vec<u8> {
    let mut sorted: Vec<(&String, &Entry)> = entries.iter().collect();
    sorted.sort_unstable_by(|a, b| a.0.cmp(b.0));
    let mut out = Vec::with_capacity(16 + sorted.len() * 96);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(sorted.len() as u64).to_le_bytes());
    for (rel, entry) in sorted {
        out.extend_from_slice(&(rel.len() as u64).to_le_bytes());
        out.extend_from_slice(rel.as_bytes());
        out.extend_from_slice(&entry.stamp.size.to_le_bytes());
        out.extend_from_slice(&entry.stamp.modified.to_le_bytes());
        out.extend_from_slice(&entry.content.to_le_bytes());
        out.extend_from_slice(&entry.namespace.to_le_bytes());
        out.extend_from_slice(&(entry.payload.len() as u64).to_le_bytes());
        out.extend_from_slice(&entry.payload);
    }
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.bytes.split_at_checked(len)?;
        self.bytes = rest;
        Some(head)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn len(&mut self) -> Option<usize> {
        usize::try_from(u64::from_le_bytes(self.array()?)).ok()
    }
}

fn decode(bytes: &[u8]) -> Option<HashMap<String, Entry>> {
    let mut reader = Reader { bytes };
    if reader.take(MAGIC.len())? != MAGIC {
        return None;
    }
    let count = reader.len()?;
    let mut entries = HashMap::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        let len = reader.len()?;
        let rel = std::str::from_utf8(reader.take(len)?).ok()?.to_owned();
        let size = u64::from_le_bytes(reader.array()?);
        let modified = i128::from_le_bytes(reader.array()?);
        let content = u128::from_le_bytes(reader.array()?);
        let namespace = u128::from_le_bytes(reader.array()?);
        let len = reader.len()?;
        let payload: Arc<[u8]> = reader.take(len)?.into();
        _ = entries.insert(
            rel,
            Entry {
                stamp: Stamp { size, modified },
                content,
                namespace,
                payload,
                touched: false,
            },
        );
    }
    Some(entries)
}

#[derive(Debug, Default)]
pub(crate) struct Stats {
    pub(crate) repos: usize,
    pub(crate) files: usize,
    pub(crate) entries: usize,
    pub(crate) bytes: u64,
    pub(crate) tools: Vec<(String, usize, u64)>,
}

pub(crate) fn stats(root: Option<&Path>) -> Stats {
    let mut stats = Stats::default();
    let Some(base) = base_dir() else {
        return stats;
    };
    let repos: Vec<PathBuf> = match root {
        Some(root) => vec![base.join(repo_key(root))],
        None => std::fs::read_dir(&base)
            .map(|dir| dir.filter_map(Result::ok).map(|e| e.path()).collect())
            .unwrap_or_default(),
    };
    let mut tools: HashMap<String, (usize, u64)> = HashMap::new();
    for repo in repos.into_iter().filter(|r| r.is_dir()) {
        stats.repos += 1;
        let Ok(dir) = std::fs::read_dir(&repo) else {
            continue;
        };
        for item in dir.filter_map(Result::ok) {
            let path = item.path();
            let Some(tool) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".bin"))
                .filter(|n| !n.starts_with('.'))
            else {
                continue;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let count = decode(&bytes).map_or(0, |entries| entries.len());
            stats.files += 1;
            stats.entries += count;
            stats.bytes += bytes.len() as u64;
            let slot = tools.entry(tool.to_owned()).or_default();
            slot.0 += count;
            slot.1 += bytes.len() as u64;
        }
    }
    stats.tools = tools.into_iter().map(|(k, (n, b))| (k, n, b)).collect();
    stats.tools.sort();
    stats
}

pub(crate) fn clean(root: Option<&Path>) -> Result<Option<PathBuf>> {
    let Some(base) = base_dir() else {
        return Ok(None);
    };
    let target = root.map_or_else(|| base.clone(), |root| base.join(repo_key(root)));
    if !target.exists() {
        return Ok(None);
    }
    std::fs::remove_dir_all(&target).with_context(|| format!("cannot remove {}", target.display()))?;
    Ok(Some(target))
}

#[cfg(test)]
mod tests;
