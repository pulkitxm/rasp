use std::collections::BTreeMap;
#[cfg(unix)]
use std::fs::Metadata;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
#[cfg(unix)]
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::graph::Node;
use crate::diagnostic::Diagnostic;
use crate::output::hex;

pub(crate) const RECORDED: &str = "ci-recorded";
pub(crate) const DIR: &str = ".rasp/cache";

pub(crate) const LOCK: &str = "ci.lock";

#[derive(Debug, Clone)]
pub(crate) struct Cache {
    pub(crate) dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) key: String,
    pub(crate) id: String,
    pub(crate) duration_ms: u128,
    pub(crate) log: String,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) outputs: Vec<String>,
}

#[derive(Debug)]
struct Patterns {
    include: GlobSet,
    exclude: GlobSet,
}

impl Patterns {
    fn new(patterns: &[String]) -> Result<Self> {
        let mut include = GlobSetBuilder::new();
        let mut exclude = GlobSetBuilder::new();
        for pattern in patterns {
            let (target, raw) = pattern
                .strip_prefix('!')
                .map_or((&mut include, pattern.as_str()), |rest| {
                    (&mut exclude, rest)
                });
            let raw = raw.trim_start_matches("./");
            _ = target.add(
                Glob::new(raw)
                    .with_context(|| format!("bad glob `{pattern}` in task inputs or outputs"))?,
            );
            if !raw.contains('*') && !raw.ends_with('/') {
                _ = target.add(Glob::new(&format!("{raw}/**"))?);
            }
        }
        Ok(Self {
            include: include.build()?,
            exclude: exclude.build()?,
        })
    }

    fn matches(&self, relative: &str) -> bool {
        self.include.is_match(relative) && !self.exclude.is_match(relative)
    }
}

fn walk(dir: &Path, honor_ignore: bool) -> Vec<(String, PathBuf)> {
    let mut files: Vec<(String, PathBuf)> = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .standard_filters(honor_ignore)
        .ignore(false)
        .hidden(false)
        .filter_entry(|entry| {
            let name = entry.file_name();
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && (name == ".git" || name == ".rasp"))
        })
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|t| !t.is_dir()))
        .filter_map(|entry| {
            let relative = entry.path().strip_prefix(dir).ok()?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            Some((relative, entry.path().to_path_buf()))
        })
        .collect();
    files.sort();
    files
}

fn tracked_but_ignored(dir: &Path) -> Vec<String> {
    static KNOWN: Mutex<BTreeMap<PathBuf, Arc<[String]>>> = Mutex::new(BTreeMap::new());
    let Some(top) = dir.ancestors().find(|at| at.join(".git").exists()) else {
        return Vec::new();
    };
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
    ];
    let found = Arc::clone(
        KNOWN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(top.to_path_buf())
            .or_insert_with(|| {
                let mut paths = crate::hooks::git::paths(top, &args).unwrap_or_default();
                paths.sort_unstable();
                paths.into()
            }),
    );
    let below = dir.strip_prefix(top).map_or_else(
        |_| String::new(),
        |below| below.to_string_lossy().replace('\\', "/"),
    );
    if below.is_empty() {
        return found.to_vec();
    }
    let prefix = format!("{below}/");
    let start = found.partition_point(|path| *path < prefix);
    found
        .iter()
        .skip(start)
        .map_while(|path| path.strip_prefix(&prefix))
        .map(str::to_owned)
        .collect()
}

fn all_inputs(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut files = walk(dir, true);
    let hidden = tracked_but_ignored(dir);
    let found = files.len();
    files.extend(
        hidden
            .iter()
            .map(|relative| (relative.clone(), dir.join(relative)))
            .filter(|(_, path)| path.symlink_metadata().is_ok_and(|meta| !meta.is_dir())),
    );
    if files.len() > found {
        files.sort();
        files.dedup();
    }
    files
}

#[cfg(unix)]
fn can_run(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
const fn can_run(_path: &Path) -> bool {
    false
}

#[cfg(unix)]
type Stamp = [i64; 7];

#[cfg(unix)]
fn stamp(path: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt as _;
    const SETTLED: i64 = 2;
    let meta = path.symlink_metadata().ok().filter(Metadata::is_file)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let is_settled = meta.ctime().max(meta.mtime()) + SETTLED < i64::try_from(now).ok()?;
    is_settled.then_some([
        meta.dev().cast_signed(),
        meta.ino().cast_signed(),
        meta.size().cast_signed(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    ])
}

#[cfg(not(unix))]
type Stamp = ();

#[cfg(not(unix))]
const fn stamp(_path: &Path) -> Option<Stamp> {
    None
}

fn digest(path: &Path) -> std::io::Result<String> {
    static KNOWN: Mutex<BTreeMap<PathBuf, (Stamp, String)>> = Mutex::new(BTreeMap::new());
    let stamp = stamp(path);
    if let Some(stamp) = stamp {
        let all = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, digest)) = all.get(path).filter(|(known, _)| *known == stamp) {
            return Ok(digest.clone());
        }
    }
    let bytes = match std::fs::read_link(path) {
        Ok(target) => {
            let mut bytes = format!("symlink {}\0", target.to_string_lossy()).into_bytes();
            if std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
                bytes.extend(std::fs::read(path)?);
            }
            bytes
        }
        Err(_) => std::fs::read(path)?,
    };
    let run = if can_run(path) { "+x" } else { "" };
    let digest = hex(&Sha256::digest(&bytes)) + run;
    if let Some(stamp) = stamp {
        drop(
            KNOWN
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.to_path_buf(), (stamp, digest.clone())),
        );
    }
    Ok(digest)
}

pub(crate) fn hash_inputs(
    dir: &Path,
    inputs: &[String],
    outputs: &[String],
) -> Result<(String, usize)> {
    let include = Patterns::new(inputs)?;
    let produced = Patterns::new(outputs)?;
    let files: Vec<(String, PathBuf)> = all_inputs(dir)
        .into_iter()
        .filter(|(relative, _)| include.matches(relative))
        .filter(|(relative, _)| outputs.is_empty() || !produced.matches(relative))
        .collect();
    let digests: Vec<(String, String)> = files
        .par_iter()
        .filter_map(|(relative, path)| match digest(path) {
            Ok(digest) => Some(Ok((relative.clone(), digest))),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => Some(
                Err(anyhow::Error::new(error))
                    .with_context(|| format!("cannot read {}", path.display())),
            ),
        })
        .collect::<Result<_>>()?;
    let mut hasher = Sha256::new();
    let count = digests.len();
    for (relative, content) in digests {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    Ok((hex(&hasher.finalize()), count))
}

#[derive(Debug)]
pub(crate) struct KeyParts<'a> {
    pub(crate) node: &'a Node,
    pub(crate) dep_keys: Vec<String>,
    pub(crate) inputs: String,
    pub(crate) config: String,
    pub(crate) extra: Vec<String>,
}

pub(crate) fn key(parts: &KeyParts<'_>) -> Result<String> {
    let mut hasher = Sha256::new();
    let spec = serde_json::to_string(&parts.node.spec)?;
    let mut env: BTreeMap<&str, String> = BTreeMap::new();
    for name in &parts.node.spec.pass_env {
        drop(env.insert(name, std::env::var(name).unwrap_or_default()));
    }
    for item in [
        env!("CARGO_PKG_VERSION"),
        parts.node.id.as_str(),
        spec.as_str(),
        parts.inputs.as_str(),
        parts.config.as_str(),
        serde_json::to_string(&env)?.as_str(),
    ] {
        hasher.update(item.as_bytes());
        hasher.update([0]);
    }
    let mut deps = parts.dep_keys.clone();
    deps.sort();
    for item in deps.iter().chain(&parts.extra) {
        hasher.update(item.as_bytes());
        hasher.update([0]);
    }
    Ok(hex(&hasher.finalize()))
}

impl Cache {
    pub(crate) fn new(root: &Path) -> Self {
        let dir = crate::cache::configured_dir(root).unwrap_or_else(|| root.join(DIR));
        Self { dir }
    }

    fn record_path(&self, key: &str) -> PathBuf {
        self.dir.join("runs").join(format!("{key}.json"))
    }

    fn outputs_dir(&self, key: &str) -> PathBuf {
        self.dir.join("outputs").join(key)
    }

    pub(crate) fn load(&self, key: &str) -> Option<Record> {
        let text = std::fs::read_to_string(self.record_path(key)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub(crate) fn forget(&self, key: &str) {
        drop(std::fs::remove_file(self.record_path(key)));
        drop(std::fs::remove_dir_all(self.outputs_dir(key)));
    }

    pub(crate) fn prepare(&self) -> Result<()> {
        std::fs::create_dir_all(self.dir.join("runs"))
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let ignore = self.dir.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n")?;
        }
        Ok(())
    }

    pub(crate) fn store(&self, node: &Node, record: &mut Record) -> Result<()> {
        self.prepare()?;
        if !node.spec.outputs.is_empty() {
            let produced = Patterns::new(&node.spec.outputs)?;
            let target = self.outputs_dir(&record.key);
            if target.exists() {
                std::fs::remove_dir_all(&target)?;
            }
            for (relative, path) in walk(&node.dir, false) {
                if !produced.matches(&relative) {
                    continue;
                }
                let destination = target.join(&relative);
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                _ = std::fs::copy(&path, &destination)
                    .with_context(|| format!("cannot cache output {}", path.display()))?;
                record.outputs.push(relative);
            }
        }
        let path = self.record_path(&record.key);
        let staging = path.with_extension("json.tmp");
        std::fs::write(&staging, serde_json::to_vec(record)?)?;
        std::fs::rename(&staging, &path)?;
        Ok(())
    }

    pub(crate) fn restore(&self, node: &Node, record: &Record) -> Result<usize> {
        let source = self.outputs_dir(&record.key);
        let mut restored = 0;
        for relative in &record.outputs {
            let cached = source.join(relative);
            let destination = node.dir.join(relative);
            let bytes = std::fs::read(&cached).with_context(|| {
                format!(
                    "cached output {} is missing; rerun with --force",
                    cached.display()
                )
            })?;
            if std::fs::read(&destination).ok().as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::write::replace(&destination, &bytes)?;
            restored += 1;
        }
        Ok(restored)
    }

    pub(crate) fn clean(&self) -> Result<bool> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Ok(false);
        };
        let lock = std::fs::File::open(self.dir.join(LOCK));
        let is_busy = lock
            .as_ref()
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        let mut removed = false;
        let has_marks = self.dir.join(RECORDED).is_dir();
        for entry in entries {
            let path = entry?.path();
            if path.file_name().is_some_and(|name| {
                name == "results"
                    || has_marks && (name == RECORDED || name == ".gitignore")
                    || name == crate::cache::CARGO_TARGET
                    || is_busy && (name == LOCK || name == ".gitignore")
            }) {
                continue;
            }
            if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            }
            .with_context(|| format!("cannot remove {}", path.display()))?;
            removed = true;
        }
        drop(lock);
        drop(std::fs::remove_dir(&self.dir));
        Ok(removed)
    }
}
