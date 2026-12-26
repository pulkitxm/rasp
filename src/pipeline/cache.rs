use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsStr;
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
use tempfile::TempDir;

use super::graph::Node;
use super::scene::{Look, look};
use crate::cache::{Mark, mark, removal};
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
    #[serde(default)]
    pub(crate) skipped: bool,
    pub(crate) folder: Option<String>,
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

#[derive(Debug)]
pub(super) struct Reads {
    include: Patterns,
    produced: Patterns,
    starts: Vec<String>,
    chooses_sql: bool,
}

impl Reads {
    pub(super) fn new(inputs: &[String], outputs: &[String], chooses_sql: bool) -> Result<Self> {
        let starts = inputs
            .iter()
            .filter(|pattern| !pattern.starts_with('!'))
            .map(|pattern| {
                let raw = pattern.trim_start_matches("./");
                raw.find(['*', '?', '[', '{', '\\']).map_or_else(
                    || format!("{}/", raw.trim_end_matches('/')),
                    |special| raw.get(..special).unwrap_or_default().to_owned(),
                )
            })
            .collect();
        Ok(Self {
            include: Patterns::new(inputs)?,
            produced: Patterns::new(outputs)?,
            starts,
            chooses_sql,
        })
    }

    pub(super) fn file(&self, relative: &str) -> bool {
        self.include.matches(relative) && !self.produced.matches(relative)
            || self.chooses_sql && crate::tools::may_choose_sql_dialect(Path::new(relative))
    }

    pub(super) fn may_be_below(&self, folder: &str) -> bool {
        if folder.is_empty() || self.chooses_sql {
            return true;
        }
        let folder = format!("{folder}/");
        let probe = format!("{folder}_");
        !self.include.exclude.is_match(&probe)
            && !self.produced.matches(&probe)
            && self
                .starts
                .iter()
                .any(|start| start.starts_with(&folder) || folder.starts_with(start.as_str()))
    }
}

#[derive(Debug, Default)]
struct Walked {
    files: Vec<(String, PathBuf)>,
    folders: Vec<(String, Mark)>,
}

fn walk(dir: &Path, honor_ignore: bool) -> Result<Walked> {
    let mut walked = Walked::default();
    let mut every = rasp_grep::ignore::WalkBuilder::new(dir);
    _ = every
        .hidden(false)
        .standard_filters(honor_ignore)
        .ignore(false)
        .hidden(false)
        .filter_entry(|entry| {
            let name = entry.file_name();
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && (name == ".git" || name == ".rasp"))
        });
    for entry in crate::skipped::every(&every)? {
        let Some((relative, kind)) = entry.path().strip_prefix(dir).ok().zip(entry.file_type())
        else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        if !kind.is_dir() {
            walked.files.push((relative, entry.into_path()));
        } else if honor_ignore {
            walked.folders.push((relative, mark(entry.path())));
        }
    }
    walked.files.sort();
    Ok(walked)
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

fn all_inputs(dir: &Path) -> Result<Walked> {
    let Walked { mut files, folders } = walk(dir, true)?;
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
    Ok(Walked { files, folders })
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
                bytes.extend(rasp_write::read(path)?);
            }
            bytes
        }
        Err(_) => rasp_write::read(path)?,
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

#[derive(Debug, Default)]
pub(crate) struct Content {
    pub(super) hash: String,
    pub(super) files: Vec<String>,
    pub(super) looks: Vec<Look>,
    pub(super) folders: Vec<(String, Mark)>,
    pub(super) choosers: Vec<(PathBuf, Look)>,
}

impl Content {
    pub(crate) fn unread(dir: &Path) -> Result<Self> {
        let Walked { files, folders } = all_inputs(dir)?;
        let seen = |(_, path): &(String, PathBuf)| look(path);
        let looks = crate::fmt::on_large_stacks(|| files.par_iter().map(seen).collect());
        Ok(Self {
            looks: looks.unwrap_or_else(|_| files.iter().map(seen).collect()),
            files: files.into_iter().map(|(relative, _)| relative).collect(),
            folders,
            ..Self::default()
        })
    }
}

pub(crate) fn hash_inputs(dir: &Path, inputs: &[String], outputs: &[String]) -> Result<Content> {
    let include = Patterns::new(inputs)?;
    let produced = Patterns::new(outputs)?;
    let Walked { files, folders } = all_inputs(dir)?;
    let choosers = files
        .iter()
        .filter(|(relative, path)| {
            !include.matches(relative) && crate::tools::may_choose_sql_dialect(path)
        })
        .map(|(_, path)| (path.clone(), look(path)))
        .collect();
    let files: Vec<(String, PathBuf)> = files
        .into_iter()
        .filter(|(relative, _)| include.matches(relative))
        .filter(|(relative, _)| outputs.is_empty() || !produced.matches(relative))
        .collect();
    let digested = |(relative, path): &(String, PathBuf)| match digest(path) {
        Ok(digest) => Some(Ok((relative.clone(), digest))),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => Some(
            Err(anyhow::Error::new(error))
                .with_context(|| format!("cannot read {}", path.display())),
        ),
    };
    let looked = |(_, path): &(String, PathBuf)| look(path);
    let has_workers = rasp_write::has_workers();
    let looks = if has_workers {
        files.par_iter().map(looked).collect()
    } else {
        files.iter().map(looked).collect()
    };
    let digests: Vec<(String, String)> = if has_workers {
        files.par_iter().filter_map(digested).collect::<Result<_>>()
    } else {
        files.iter().filter_map(digested).collect()
    }?;
    let mut hasher = Sha256::new();
    for (relative, content) in digests {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    Ok(Content {
        hash: hex(&hasher.finalize()),
        files: files.into_iter().map(|(relative, _)| relative).collect(),
        looks,
        folders,
        choosers,
    })
}

#[derive(Debug)]
pub(crate) struct KeyParts<'a> {
    pub(crate) node: &'a Node,
    pub(crate) dep_keys: Vec<String>,
    pub(crate) inputs: String,
    pub(crate) config: String,
    pub(crate) extra: Vec<String>,
}

const TOOLCHAIN: [&str; 20] = [
    "CARGO_ENCODED_RUSTFLAGS",
    "CGO_ENABLED",
    "CLIPPY_CONF_DIR",
    "GO111MODULE",
    "GOAMD64",
    "GOARCH",
    "GOARM",
    "GOARM64",
    "GOENV",
    "GOEXPERIMENT",
    "GOFLAGS",
    "GOOS",
    "GOTOOLCHAIN",
    "GOWORK",
    "RUSTC",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_WRAPPER",
    "RUSTFLAGS",
    "RUSTUP_TOOLCHAIN",
    crate::strict::VARIABLE,
];

fn is_cargo_setting(name: &str) -> bool {
    const WITHOUT_EFFECT: [&str; 3] = [
        "CARGO_BUILD_JOBS",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_TARGET_DIR",
    ];
    ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_"]
        .iter()
        .any(|start| name.starts_with(start))
        && !WITHOUT_EFFECT.contains(&name)
}

pub(crate) fn key(parts: &KeyParts<'_>) -> Result<String> {
    let mut hasher = Sha256::new();
    let spec = serde_json::to_string(&parts.node.spec)?;
    let mut env: BTreeMap<&str, String> = BTreeMap::new();
    for name in &parts.node.spec.pass_env {
        drop(env.insert(name, std::env::var(name).unwrap_or_default()));
    }
    for name in TOOLCHAIN {
        if let Ok(value) = std::env::var(name) {
            drop(env.insert(name, value));
        }
    }
    let settings: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .filter(|(name, _)| is_cargo_setting(name))
        .collect();
    for (name, value) in &settings {
        drop(env.insert(name, value.clone()));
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

    fn remove_replaced(&self, record: &Record, replaced: Option<&str>) {
        let Ok(entries) = std::fs::read_dir(self.outputs_dir(&record.key)) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let (name, path) = (entry.file_name(), entry.path());
            let used = record.folder.as_deref().is_some_and(|used| name == used);
            let old = replaced.is_some_and(|replaced| name == replaced)
                || crate::cache::older_than(&path, crate::cache::KEEP_UNFINISHED);
            if old && !used {
                drop(std::fs::remove_dir_all(path));
            }
        }
    }

    pub(crate) fn load(&self, key: &str) -> Option<Record> {
        let text = crate::cache::read_shared(&self.record_path(key)).ok()?;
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

    fn copy_outputs(&self, node: &Node, record: &mut Record) -> Result<Option<TempDir>> {
        if node.spec.outputs.is_empty() {
            return Ok(None);
        }
        let produced = Patterns::new(&node.spec.outputs)?;
        let all = self.outputs_dir(&record.key);
        std::fs::create_dir_all(&all)?;
        let target = crate::cache::readable_by_all(0o777).tempdir_in(&all)?;
        let cache = dunce::canonicalize(&self.dir)?;
        for (relative, path) in walk(&dunce::canonicalize(&node.dir)?, false)?.files {
            if !produced.matches(&relative) || path.starts_with(&cache) {
                continue;
            }
            let destination = target.path().join(&relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            _ = std::fs::copy(&path, &destination)
                .with_context(|| format!("cannot cache output {}", path.display()))?;
            record.outputs.push(relative);
        }
        let name = target.path().file_name().map(OsStr::to_string_lossy);
        record.folder = name.map(Cow::into_owned);
        Ok(Some(target))
    }

    pub(crate) fn store(&self, node: &Node, record: &mut Record) -> Result<()> {
        let replaced = self.load(&record.key).and_then(|replaced| replaced.folder);
        let stored = self.store_new(node, record, replaced.as_deref());
        let changed = stored.as_ref().map_or_else(
            |_| std::fs::remove_file(self.record_path(&record.key)).is_ok(),
            |changed| *changed,
        );
        if changed {
            self.remove_replaced(record, replaced.as_deref());
        }
        stored.map(drop)
    }

    fn store_new(&self, node: &Node, record: &mut Record, replaced: Option<&str>) -> Result<bool> {
        self.prepare()?;
        let folder = self.copy_outputs(node, record)?;
        let path = self.record_path(&record.key);
        let dir = self.dir.join("runs");
        let changed = crate::cache::write_shared(&dir, &path, &serde_json::to_vec(record)?)?;
        if changed {
            drop(folder.map(TempDir::keep));
        } else if folder.is_some() {
            let kept = self.load(&record.key).and_then(|kept| kept.folder);
            anyhow::ensure!(
                kept.as_deref() != replaced,
                "cannot replace {}",
                path.display()
            );
        }
        Ok(changed)
    }

    pub(crate) fn restore(&self, node: &Node, record: &Record) -> Result<usize> {
        let source = self.outputs_dir(&record.key);
        let source = source.join(record.folder.as_deref().unwrap_or_default());
        let mut restored = 0;
        for relative in &record.outputs {
            let cached = source.join(relative);
            let destination = node.dir.join(relative);
            let bytes = rasp_write::read(&cached).with_context(|| {
                format!(
                    "cached output {} is missing; rerun with --force",
                    cached.display()
                )
            })?;
            if rasp_write::read(&destination).ok().as_deref() == Some(bytes.as_slice()) {
                continue;
            }
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::write::replace_this_name(&destination, &bytes)?;
            restored += 1;
        }
        Ok(restored)
    }

    pub(crate) fn clean(&self) -> Result<bool> {
        let lock = std::fs::File::open(self.dir.join(LOCK));
        let is_busy = lock
            .as_ref()
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        let has_marks = self.dir.join(RECORDED).is_dir();
        let mut kept = vec![
            crate::cache::RESULTS,
            crate::cache::CARGO_TARGET,
            crate::cache::RUFF_CACHE,
        ];
        if has_marks {
            kept.push(RECORDED);
        }
        if is_busy {
            kept.push(LOCK);
        }
        if has_marks || is_busy {
            kept.push(".gitignore");
        }
        let removed = removal::contents(&self.dir, |path| {
            kept.iter().any(|kept| path.ends_with(kept))
        });
        drop(lock);
        drop(std::fs::remove_dir(&self.dir));
        removed
    }
}
