use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
#[cfg(unix)]
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

use super::config::Task;
use super::graph::Node;
use super::machine::Named;
use super::notes::{Notes, Part, digest_of_a_file};
use super::scene::{Look, Placed, look};
use super::{Hashed, Listing};
use crate::cache::{Mark, mark, removal};
use crate::diagnostic::Diagnostic;
use crate::output::hex;
use crate::workspaces::far;

pub(crate) const RECORDED: &str = "ci-recorded";
pub(crate) const DIR: &str = ".rasp/cache";

pub(crate) const LOCK: &str = "ci.lock";

const SALT: &str = "salt";
const NAMED: &str = concat!("names-", env!("CARGO_PKG_VERSION"));

pub(super) fn new_salt() -> String {
    let words = [(); 4].map(|()| crate::child::random().to_le_bytes());
    hex(words.as_flattened())
}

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
    pub(crate) links: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) empty_folders: Vec<String>,
    #[serde(default)]
    pub(crate) skipped: bool,
    pub(crate) folder: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) beyond: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SameAs {
    same_as: String,
}

pub(super) fn plain(pattern: &str) -> String {
    if cfg!(windows) {
        plain_with_slashes(&pattern.replace('\\', "/"), true)
    } else {
        plain_with_slashes(pattern, false)
    }
}

fn plain_with_slashes(pattern: &str, has_shares: bool) -> String {
    let is_share = has_shares && pattern.starts_with("//");
    let mut parts: Vec<&str> = Vec::new();
    for (at, part) in pattern.split('/').enumerate() {
        match part {
            "" if at == 0 && pattern.len() > 1 || at == 1 && is_share => parts.push(part),
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| !matches!(*last, "" | "..")) => {
                _ = parts.pop();
            }
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        "**".to_owned()
    } else {
        parts.join("/")
    }
}

fn with_brackets(pattern: &str) -> Option<String> {
    let may_name_a_file = pattern.contains('[') && !pattern.contains('\\');
    may_name_a_file.then(|| pattern.replace('[', "[[]"))
}

#[derive(Debug)]
struct Patterns {
    folders: Vec<String>,
    include: GlobSet,
    exclude: GlobSet,
}

fn whole_folder(pattern: &str) -> Option<&str> {
    let folder = pattern.strip_suffix("**")?;
    let mut parts = folder.strip_suffix('/')?.split('/');
    let is_plain = |sign: u8| sign.is_ascii_alphanumeric() || b"-_.".contains(&sign);
    parts
        .all(|part| !matches!(part, "" | "." | "..") && part.bytes().all(is_plain))
        .then_some(folder)
}

impl Patterns {
    fn new(patterns: &[String]) -> Result<Self> {
        let mut include = GlobSetBuilder::new();
        let mut exclude = GlobSetBuilder::new();
        let mut folders = Vec::new();
        for pattern in patterns {
            if let Some(folder) = whole_folder(pattern) {
                folders.push(folder.to_owned());
                continue;
            }
            let (target, raw) = pattern
                .strip_prefix('!')
                .map_or((&mut include, pattern.as_str()), |rest| {
                    (&mut exclude, rest)
                });
            let raw = plain(raw);
            drop(
                Glob::new(&raw)
                    .with_context(|| format!("bad glob `{pattern}` in task inputs or outputs"))?,
            );
            let mut spellings = vec![raw];
            spellings.extend(spellings.first().and_then(|raw| with_brackets(raw)));
            for raw in spellings {
                _ = target.add(Glob::new(&raw)?);
                if !raw.ends_with("**") {
                    _ = target.add(Glob::new(&format!("{raw}/**"))?);
                }
            }
        }
        Ok(Self {
            folders,
            include: include.build()?,
            exclude: exclude.build()?,
        })
    }

    fn matches(&self, relative: &str) -> bool {
        let mut folders = self.folders.iter();
        (folders.any(|folder| relative.starts_with(folder)) || self.include.is_match(relative))
            && !self.exclude.is_match(relative)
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
                let raw = plain(pattern);
                raw.find(['*', '?', '[', '{', '\\']).map_or_else(
                    || format!("{raw}/"),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    File,
    Link,
    Folder,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Entry {
    name: String,
    path: PathBuf,
    kind: Kind,
}

#[derive(Debug, Default)]
struct Walked {
    entries: Vec<Entry>,
    folders: Vec<(String, Mark)>,
}

#[derive(Debug, Default)]
pub(super) struct Found {
    pub(super) files: Vec<(String, PathBuf)>,
    folders: Vec<(String, Mark)>,
    apart: Vec<String>,
}

impl Found {
    fn take(&mut self, name: &str, below: Self) {
        let join = |rest: String| match rest.as_str() {
            "" => name.to_owned(),
            _ => format!("{name}/{rest}"),
        };
        let files = below.files.into_iter();
        self.files
            .extend(files.map(|(rest, path)| (join(rest), path)));
        let folders = below.folders.into_iter();
        self.folders
            .extend(folders.map(|(rest, mark)| (join(rest), mark)));
        self.apart.push(name.to_owned());
    }
}

impl From<Walked> for Found {
    fn from(walked: Walked) -> Self {
        Self {
            files: files_of(walked.entries),
            folders: walked.folders,
            apart: Vec::new(),
        }
    }
}

#[expect(
    clippy::filetype_is_file,
    reason = "a pipe or a socket must not be read; links are followed before"
)]
fn is_plain(kind: std::fs::FileType) -> bool {
    kind.is_file()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Tracked,
    Ignored,
    Outputs,
}

fn name_below(path: &Path, dir: &Path) -> Option<String> {
    let separator = std::path::MAIN_SEPARATOR;
    let plainly = path
        .to_str()
        .zip(dir.to_str())
        .filter(|(_, dir)| !dir.is_empty())
        .and_then(|(path, dir)| path.strip_prefix(dir)?.strip_prefix(separator))
        .filter(|name| name.starts_with(|first| first != '.' && !std::path::is_separator(first)));
    let name = plainly
        .map(Cow::Borrowed)
        .or_else(|| Some(path.strip_prefix(dir).ok()?.to_string_lossy()))?;
    Some(name.replace('\\', "/"))
}

fn walk(dir: &Path, wanted: Wanted) -> Result<Walked> {
    let mut walked = Walked::default();
    let honor_ignore = wanted == Wanted::Tracked;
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
        let Some((name, kind)) = name_below(entry.path(), dir).zip(entry.file_type()) else {
            continue;
        };
        let kind = if kind.is_symlink() {
            Kind::Link
        } else if is_plain(kind) {
            Kind::File
        } else if kind.is_dir() {
            Kind::Folder
        } else {
            continue;
        };
        if kind == Kind::Folder && wanted != Wanted::Outputs {
            walked.folders.push((name, mark(entry.path())));
            continue;
        }
        let path = entry.into_path();
        walked.entries.push(Entry { name, path, kind });
    }
    walked.entries.sort();
    Ok(walked)
}

pub(super) fn folders(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found: Vec<PathBuf> = walk(dir, Wanted::Tracked)?
        .folders
        .into_iter()
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, _)| dir.join(name))
        .collect();
    found.sort();
    Ok(found)
}

#[cfg(unix)]
fn leads_to(path: &Path) -> Option<String> {
    let target = std::fs::read_link(path).ok()?;
    target.to_str().map(str::to_owned)
}

#[cfg(not(unix))]
const fn leads_to(_path: &Path) -> Option<String> {
    None
}

#[cfg(unix)]
fn link(target: &str, path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => std::os::unix::fs::symlink(target, path),
    }
}

#[cfg(not(unix))]
fn link(_target: &str, _path: &Path) -> std::io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

fn files_of(entries: Vec<Entry>) -> Vec<(String, PathBuf)> {
    entries
        .into_iter()
        .filter(|entry| entry.kind != Kind::Folder)
        .map(|entry| (entry.name, entry.path))
        .collect()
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
                let found = crate::hooks::git::look(top, &args).map(|found| found.stdout);
                let mut paths = crate::hooks::git::listed(&found.unwrap_or_default());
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

fn fixed_start(pattern: &str) -> &str {
    let glob = pattern
        .find(['*', '?', '[', '{', '\\'])
        .unwrap_or(pattern.len());
    if glob == pattern.len() {
        return pattern;
    }
    let folder = pattern.get(..glob).and_then(|start| start.rfind('/'));
    folder.and_then(|end| pattern.get(..end)).unwrap_or("")
}

pub(super) fn leads_outside(pattern: &str) -> bool {
    is_outside(&plain(pattern.strip_prefix('!').unwrap_or(pattern)))
}

fn is_outside(path: &str) -> bool {
    path == ".." || path.starts_with("../") || Path::new(path).has_root()
}

pub(crate) fn why_never(task: &Task) -> Option<String> {
    let outside = task
        .outputs
        .iter()
        .find(|output| !output.starts_with('!') && is_outside(&plain(output)))
        .map(|output| {
            format!(
                "the output `{output}` is outside its folder and could not be brought back; set `cwd` to a folder that holds it"
            )
        });
    outside.or_else(|| {
        let pattern = task.pass_env.iter().find(|name| name.contains('*'))?;
        Some(format!(
            "`{pattern}` in `pass_env` is a pattern, not the name of a variable; list each variable"
        ))
    })
}

fn named_inputs(dir: &Path, inputs: &[String], known: &[(String, PathBuf)]) -> Result<Found> {
    let mut wanted = Found::default();
    for pattern in inputs.iter().filter(|input| !input.starts_with('!')) {
        let pattern = plain(pattern);
        let has_the_name = pattern.contains('[') && dir.join(&pattern).exists();
        let start = if has_the_name {
            pattern.as_str()
        } else {
            fixed_start(&pattern)
        };
        let is_whole = start == pattern;
        if !is_whole && !is_outside(start) {
            continue;
        }
        let path = dir.join(start);
        let meta = match path.metadata() {
            Ok(meta) => meta,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                return Err(error).with_context(|| format!("cannot read {}", path.display()));
            }
            Err(_) => continue,
        };
        if !meta.is_dir() {
            if meta.is_file() {
                wanted.files.push((start.to_owned(), path));
            }
            continue;
        }
        let below = format!("{start}/");
        if !is_outside(start) && known.iter().any(|(name, _)| name.starts_with(&below)) {
            continue;
        }
        let folder = dunce::canonicalize(&path).unwrap_or(path);
        let mut found = all_inputs(&folder)?;
        if found.files.is_empty() && is_whole {
            found = walk(&folder, Wanted::Ignored)?.into();
        }
        wanted.take(start, found);
    }
    Ok(wanted)
}

pub(super) fn files_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut walk = rasp_grep::ignore::WalkBuilder::new(folder);
    _ = walk.hidden(false).ignore(false).max_depth(Some(1));
    Ok(crate::skipped::every(&walk)?
        .into_iter()
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|path| path.is_file())
        .collect())
}

pub(super) fn every_file(folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    Ok(files_of(walk(folder, Wanted::Outputs)?.entries))
}

fn linked(entries: &[Entry]) -> impl Iterator<Item = (String, PathBuf)> {
    entries
        .iter()
        .filter(|entry| entry.kind == Kind::Link && entry.path.is_dir())
        .filter_map(|entry| Some((entry, dunce::canonicalize(&entry.path).ok()?)))
        .filter(|(entry, target)| !entry.path.starts_with(target))
        .map(|(entry, target)| (entry.name.clone(), target))
}

const MOST_BEHIND_LINKS: usize = 200;

fn below_links(dir: &Path, entries: &[Entry]) -> Result<Found> {
    let mut found = Found::default();
    let mut behind = 0;
    let mut left: VecDeque<(String, PathBuf, bool)> = linked(entries)
        .map(|(name, target)| (name, target, false))
        .collect();
    let mut seen: BTreeSet<PathBuf> = left.iter().map(|(_, target, _)| target.clone()).collect();
    while let Some((name, target, is_behind)) = left.pop_front() {
        if is_behind {
            let is_known = seen.iter().any(|known| target.starts_with(known));
            let is_installed = target
                .components()
                .any(|part| part.as_os_str() == "node_modules");
            if is_known || is_installed || target.starts_with(dir) || dir.starts_with(&target) {
                continue;
            }
            if behind == MOST_BEHIND_LINKS {
                let why = format!(
                    "more than {MOST_BEHIND_LINKS} folders lie behind links of linked folders"
                );
                return Err(std::io::Error::other(why).into());
            }
            behind += 1;
            _ = seen.insert(target.clone());
        }
        let walked = walk(&target, Wanted::Tracked)?;
        left.extend(
            linked(&walked.entries)
                .map(|(inner, target)| (format!("{name}/{inner}"), target, true)),
        );
        found.take(&name, walked.into());
    }
    Ok(found)
}

pub(super) const LOCKS: [(&str, &[&str]); 9] = [
    ("Cargo.toml", &["Cargo.lock"]),
    ("Gemfile", &["Gemfile.lock"]),
    ("Pipfile", &["Pipfile.lock"]),
    ("composer.json", &["composer.lock"]),
    ("deno.json", &["deno.lock"]),
    ("flake.nix", &["flake.lock"]),
    ("gems.rb", &["gems.locked"]),
    ("package.json", &LOCKS_OF_NODE),
    ("pyproject.toml", &["uv.lock", "poetry.lock", "pdm.lock"]),
];

const LOCKS_OF_NODE: [&str; 9] = [
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "node_modules/.package-lock.json",
    "node_modules/.pnpm/lock.yaml",
    "node_modules/.yarn-integrity",
];

fn ignored_locks(files: &[&(String, PathBuf)]) -> Vec<(String, PathBuf)> {
    let mut place = OsString::new();
    let beside = |(name, path): &&(String, PathBuf)| {
        let file = name.rsplit('/').next()?;
        let (_, locks) = LOCKS.iter().find(|(manifest, _)| *manifest == file)?;
        let folder = path.parent()?;
        let lock = locks.iter().find(|lock| {
            super::machine::set(&mut place, folder, lock);
            Path::new(&place).is_file()
        })?;
        let name = format!("{}{lock}", name.strip_suffix(file)?);
        Some((name, folder.join(lock)))
    };
    files.iter().filter_map(beside).collect()
}

fn own_inputs(dir: &Path, walked: Walked, mut more: Found) -> Found {
    more.files.extend(
        tracked_but_ignored(dir)
            .into_iter()
            .map(|relative| (relative.clone(), dir.join(relative)))
            .filter(|(_, path)| path.symlink_metadata().is_ok_and(|meta| !meta.is_dir())),
    );
    let mut found = Found::from(walked);
    if !more.files.is_empty() {
        found.files.extend(more.files);
        found.files.sort();
        found.files.dedup();
    }
    found.folders.extend(more.folders);
    found.apart.extend(more.apart);
    found
}

pub(super) fn all_inputs(dir: &Path) -> Result<Found> {
    let walked = walk(dir, Wanted::Tracked)?;
    let below = below_links(dir, &walked.entries)?;
    Ok(own_inputs(dir, walked, below))
}

#[cfg(unix)]
fn can_run(meta: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
const fn can_run(_meta: &Metadata) -> bool {
    false
}

type Stamp = [i64; 7];

#[cfg(unix)]
fn stamp(meta: &Metadata) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt as _;
    const SETTLED: i64 = 2;
    if !meta.is_file() {
        return None;
    }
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
const fn stamp(_meta: &Metadata) -> Option<Stamp> {
    None
}

#[derive(Debug)]
pub(super) struct Kept(Vec<u8>);

impl Kept {
    fn new(bytes: Vec<u8>) -> Option<Self> {
        const OF_ONE_FILE: usize = 64 * 1024;
        let size = bytes.len();
        let has_room = size <= OF_ONE_FILE
            && ROOM_TO_KEEP
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |room| {
                    room.checked_sub(size)
                })
                .is_ok();
        has_room.then(|| Self(bytes))
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        _ = ROOM_TO_KEEP.fetch_add(self.0.len(), Ordering::Relaxed);
    }
}

static ROOM_TO_KEEP: AtomicUsize = AtomicUsize::new(16 * 1024 * 1024);

pub(super) fn digest(path: &Path) -> std::io::Result<String> {
    digest_keeping(path, false).map(|(digest, _)| digest)
}

fn digest_keeping(path: &Path, keeps: bool) -> std::io::Result<(String, Option<Kept>)> {
    static KNOWN: Mutex<BTreeMap<OsString, (Stamp, String)>> = Mutex::new(BTreeMap::new());
    let meta = path.symlink_metadata()?;
    let stamp = stamp(&meta);
    if let Some(stamp) = stamp {
        let all = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, digest)) = all
            .get(path.as_os_str())
            .filter(|(known, _)| *known == stamp)
        {
            return Ok((digest.clone(), None));
        }
    }
    let target = meta.is_symlink().then(|| std::fs::read_link(path));
    let (bytes, can_run) = if let Some(Ok(target)) = target {
        let followed = std::fs::metadata(path).ok();
        let mut bytes = format!("symlink {}\0", target.to_string_lossy()).into_bytes();
        if followed.as_ref().is_some_and(Metadata::is_file) {
            bytes.extend(rasp_write::read(path)?);
        }
        (bytes, followed.as_ref().is_some_and(can_run))
    } else if meta.is_file() {
        (rasp_write::read(path)?, can_run(&meta))
    } else {
        (b"not a regular file\0".to_vec(), can_run(&meta))
    };
    let run = if can_run { "+x" } else { "" };
    let digest = hex(&Sha256::digest(&bytes)) + run;
    if let Some(stamp) = stamp {
        drop(
            KNOWN
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.into(), (stamp, digest.clone())),
        );
    }
    let kept = (keeps && meta.is_file()).then(|| Kept::new(bytes));
    Ok((digest, kept.flatten()))
}

#[derive(Debug, Default)]
pub(crate) struct Content {
    pub(super) hash: String,
    pub(super) files: Vec<String>,
    pub(super) digests: Vec<Option<u128>>,
    pub(super) beside: Vec<String>,
    pub(super) looks: Vec<Look>,
    pub(super) folders: Vec<(String, Mark)>,
    pub(super) choosers: Vec<(PathBuf, Look)>,
    pub(super) apart: Vec<String>,
    pub(super) kept: Mutex<Vec<Option<Kept>>>,
    pub(super) placed: OnceLock<Arc<Placed>>,
    pub(super) manifests: Vec<PathBuf>,
    pub(super) is_of_ignored: bool,
}

impl Content {
    pub(super) fn of_kinds(found: &Found, is_wanted: impl Fn(&str) -> bool) -> Self {
        let files = found.files.iter().filter(|(name, _)| is_wanted(name));
        let (files, looks) = files.map(|(name, path)| (name.clone(), look(path))).unzip();
        Self {
            files,
            looks,
            folders: found.folders.clone(),
            apart: found.apart.clone(),
            ..Self::default()
        }
    }

    pub(crate) fn unread(dir: &Path) -> Result<Self> {
        let walked = walk(dir, Wanted::Tracked)?;
        let Found { files, folders, .. } = own_inputs(dir, walked, Found::default());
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

#[cfg(test)]
pub(crate) fn hash_inputs(
    dir: &Path,
    inputs: &[String],
    outputs: &[String],
    keeps: bool,
) -> Result<Content> {
    let wanted = Hashed {
        dir: dir.to_path_buf(),
        inputs: inputs.to_vec(),
        outputs: outputs.to_vec(),
        listing: Listing::Own,
    };
    hash_folder(&wanted, &Listed::of(dir)?, keeps)
}

pub(super) fn hash_of_text(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

#[derive(Debug)]
pub(super) struct Listed {
    dir: PathBuf,
    found: Found,
    manifests: Vec<PathBuf>,
    choosers: Vec<usize>,
}

impl Listed {
    fn new(dir: &Path, found: Found) -> Self {
        let files = found.files.iter();
        let manifests = files.clone().filter(|(name, _)| far::is_manifest(name));
        let manifests = manifests.map(|(_, path)| path.clone()).collect();
        let choosers = files.enumerate().filter(|(_, file)| may_choose(file));
        Self {
            dir: dir.to_path_buf(),
            manifests,
            choosers: choosers.map(|(at, _)| at).collect(),
            found,
        }
    }

    pub(super) fn of(dir: &Path) -> Result<Self> {
        Ok(Self::new(dir, all_inputs(dir)?))
    }

    pub(super) fn is_of(&self, dir: &Path) -> bool {
        self.dir == dir
    }
}

fn may_choose((_, path): &(String, PathBuf)) -> bool {
    crate::tools::may_choose_sql_dialect(path)
}

pub(super) fn hash_folder(wanted: &Hashed, listed: &Listed, keeps: bool) -> Result<Content> {
    let (dir, inputs, outputs) = (wanted.dir.as_path(), &wanted.inputs, &wanted.outputs);
    let include = Patterns::new(inputs)?;
    let produced = Patterns::new(outputs)?;
    let ignored;
    let is_of_ignored = wanted.listing == Listing::OwnOrIgnored && listed.found.files.is_empty();
    let listed = if is_of_ignored {
        ignored = Listed::new(dir, walk(dir, Wanted::Ignored)?.into());
        &ignored
    } else {
        listed
    };
    let known = &listed.found.files;
    let in_full = named_inputs(dir, inputs, known)?;
    let choosers = listed.choosers.iter().filter_map(|at| known.get(*at));
    let mut choosers: Vec<_> = choosers.collect();
    let mut all: Vec<_> = known.iter().collect();
    if !in_full.files.is_empty() {
        all.extend(&in_full.files);
        choosers.extend(in_full.files.iter().filter(|file| may_choose(file)));
        for files in [&mut all, &mut choosers] {
            files.sort();
            files.dedup_by(|left, right| left.0 == right.0);
        }
    }
    let is_included = |file: &&(String, PathBuf)| include.matches(&file.0);
    let (mut files, others): (Vec<_>, Vec<_>) = all.into_iter().partition(is_included);
    let mut installed = ignored_locks(&files);
    if inputs.iter().any(|input| input.contains("lock")) {
        installed.extend(ignored_locks(&others));
    }
    installed.retain(|(relative, _)| include.matches(relative));
    if !installed.is_empty() {
        files.extend(&installed);
        files.sort();
        files.dedup();
    }
    let beside = others.iter().map(|(name, _)| name.clone()).collect();
    let choosers = choosers.into_iter().filter(|file| !is_included(file));
    let choosers = choosers
        .map(|(_, path)| (path.clone(), look(path)))
        .collect();
    files.retain(|(relative, _)| outputs.is_empty() || !produced.matches(relative));
    let looked = |(_, path): &&(String, PathBuf)| look(path);
    let looks = if rasp_write::has_workers() {
        files.par_iter().map(looked).collect()
    } else {
        files.iter().map(looked).collect()
    };
    let (hash, digests, kept) = hash_keeping(&files, keeps)?;
    let mut folders = listed.found.folders.clone();
    folders.extend(in_full.folders);
    let mut apart = listed.found.apart.clone();
    apart.extend(in_full.apart);
    Ok(Content {
        hash,
        digests,
        beside,
        files: files.into_iter().map(|(name, _)| name.clone()).collect(),
        looks,
        folders,
        choosers,
        apart,
        kept: Mutex::new(kept),
        placed: OnceLock::new(),
        manifests: listed.manifests.clone(),
        is_of_ignored,
    })
}

pub(crate) fn hash_files(files: &[(String, PathBuf)]) -> Result<String> {
    let files: Vec<_> = files.iter().collect();
    hash_keeping(&files, false).map(|(hash, ..)| hash)
}

pub(super) fn content_of(files: &[(String, PathBuf)]) -> Result<Content> {
    let named: Vec<_> = files.iter().collect();
    let (hash, digests, _) = hash_keeping(&named, false)?;
    Ok(Content {
        hash,
        files: files.iter().map(|(name, _)| name.clone()).collect(),
        digests,
        ..Content::default()
    })
}

type Digested = (String, Vec<Option<u128>>, Vec<Option<Kept>>);

fn hash_keeping(files: &[&(String, PathBuf)], keeps: bool) -> Result<Digested> {
    let digested = |(_, path): &&(String, PathBuf)| match digest_keeping(path, keeps) {
        Ok((digest, kept)) => Ok((Some(digest), kept)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok((None, None)),
        Err(error) => Err(anyhow::Error::new(error))
            .with_context(|| format!("cannot read {}", path.display())),
    };
    let read: Vec<(Option<String>, Option<Kept>)> = if rasp_write::has_workers() {
        files.par_iter().map(digested).collect::<Result<_>>()
    } else {
        files.iter().map(digested).collect()
    }?;
    let (digests, kept): (Vec<_>, Vec<_>) = read.into_iter().unzip();
    let mut hasher = Sha256::new();
    for ((relative, _), content) in files.iter().zip(&digests) {
        let Some(content) = content else { continue };
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(content.as_bytes());
        hasher.update([0]);
    }
    let digests = digests
        .iter()
        .map(|digest| digest.as_deref().map(digest_of_a_file));
    Ok((hex(&hasher.finalize()), digests.collect(), kept))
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

fn for_compilers() -> &'static [(String, String)] {
    static FOUND: OnceLock<Vec<(String, String)>> = OnceLock::new();
    FOUND.get_or_init(|| {
        std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .filter(|(name, _)| is_read_by_compilers(name))
            .collect()
    })
}

pub(super) fn is_read_by_compilers(name: &str) -> bool {
    TOOLCHAIN.contains(&name) || is_cargo_setting(name)
}

pub(super) fn note_variables(node: &Node, notes: &mut Notes) {
    if !notes.are_wanted() {
        return;
    }
    for name in &node.spec.pass_env {
        if let Some(value) = std::env::var_os(name) {
            notes.add(Part::PassedVariables, name, value.as_encoded_bytes());
        }
    }
    for (name, value) in for_compilers() {
        notes.add(Part::CompilerVariables, name, value.as_bytes());
    }
}

pub(crate) fn key(parts: &KeyParts<'_>) -> Result<String> {
    let mut hasher = Sha256::new();
    let spec = serde_json::to_string(&parts.node.spec)?;
    let mut env: BTreeMap<&str, String> = BTreeMap::new();
    for name in &parts.node.spec.pass_env {
        if let Some(value) = std::env::var_os(name) {
            drop(env.insert(name, hex(value.as_encoded_bytes())));
        }
    }
    for (name, value) in for_compilers() {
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

fn kept_as(folder: &Path, relative: &str) -> PathBuf {
    folder.join(format!("{relative}~"))
}

fn link_on_the_way(dir: &Path, relative: &Path) -> Option<PathBuf> {
    let mut way = PathBuf::new();
    relative.components().find_map(|part| {
        way.push(part);
        dir.join(&way).is_symlink().then(|| way.clone())
    })
}

fn link_in_the_way(node: &Node, record: &Record) -> Option<PathBuf> {
    let plain = record.outputs.iter().chain(&record.empty_folders);
    let around_links = record.links.keys().map(Path::new);
    let mut places = plain
        .map(Path::new)
        .chain(around_links.filter_map(Path::parent));
    places.find_map(|place| link_on_the_way(&node.dir, place))
}

impl Cache {
    pub(crate) fn new(root: &Path) -> Self {
        let dir = crate::cache::configured_dir(root).unwrap_or_else(|| root.join(DIR));
        Self { dir }
    }

    fn record_path(&self, key: &str) -> PathBuf {
        self.dir.join("runs").join(key)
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
        serde_json::from_str(&text).ok().or_else(|| {
            let other: SameAs = serde_json::from_str(&text).ok()?;
            let text = crate::cache::read_shared(&self.record_path(&other.same_as)).ok()?;
            serde_json::from_str(&text).ok()
        })
    }

    pub(super) fn point(&self, key: &str, same_as: &str) -> Result<()> {
        let same_as = same_as.to_owned();
        let text = serde_json::to_vec(&SameAs { same_as })?;
        let dir = self.dir.join("runs");
        crate::cache::write_shared(&dir, &self.record_path(key), &text).map(drop)
    }

    pub(super) fn fitting(&self, node: &Node, key: &str) -> Option<Record> {
        self.load(key)
            .filter(|record| super::beyond::hold(&node.dir, &record.beyond))
    }

    pub(super) fn named(&self, hash: &str) -> Option<Named> {
        let text = crate::cache::read_shared(&self.dir.join(NAMED).join(hash)).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub(super) fn keep_named(&self, hash: &str, named: &Named) -> bool {
        let dir = self.dir.join(NAMED);
        self.dir.join("runs").is_dir()
            && std::fs::create_dir_all(&dir).is_ok()
            && serde_json::to_vec(named)
                .is_ok_and(|text| crate::cache::write_shared(&dir, &dir.join(hash), &text).is_ok())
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

    pub(super) fn salt(&self) -> String {
        static SPARE: OnceLock<String> = OnceLock::new();
        std::fs::read_to_string(self.dir.join(SALT))
            .ok()
            .filter(|salt| !salt.is_empty())
            .unwrap_or_else(|| SPARE.get_or_init(new_salt).clone())
    }

    pub(super) fn make_salt(&self) -> Result<()> {
        let path = self.dir.join(SALT);
        if path.exists() {
            return Ok(());
        }
        self.prepare()?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(new_salt().as_bytes())?;
        match file.persist_noclobber(&path) {
            Err(error) if !path.exists() => Err(error.error.into()),
            _ => Ok(()),
        }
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
        for entry in walk(&dunce::canonicalize(&node.dir)?, Wanted::Outputs)?.entries {
            let (relative, path) = (entry.name, entry.path);
            if !produced.matches(&relative) || path.starts_with(&cache) {
                continue;
            }
            if entry.kind == Kind::Folder {
                let below = rasp_write::list(&path)
                    .with_context(|| format!("cannot read output {}", path.display()))?;
                if below.is_empty() {
                    record.empty_folders.push(relative);
                }
                continue;
            }
            if entry.kind == Kind::Link
                && let Some(leads_to) = leads_to(&path)
            {
                drop(record.links.insert(relative, leads_to));
                continue;
            }
            let destination = kept_as(target.path(), &relative);
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            _ = rasp_write::once_let_go(&path, || std::fs::copy(&path, &destination))
                .with_context(|| format!("cannot cache output {}", path.display()))?;
            record.outputs.push(relative);
        }
        let name = target.path().file_name().map(OsStr::to_string_lossy);
        record.folder = name.map(Cow::into_owned);
        Ok(Some(target))
    }

    pub(crate) fn store(&self, node: &Node, record: &mut Record, is_forced: bool) -> Result<()> {
        let replaced = self.load(&record.key);
        if let Some(kept) = replaced.as_ref().filter(|_| !is_forced)
            && link_in_the_way(node, kept).is_some()
        {
            record.outputs.clone_from(&kept.outputs);
            record.links.clone_from(&kept.links);
            return Ok(());
        }
        let replaced = replaced.and_then(|replaced| replaced.folder);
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
        if let Some(link) = link_in_the_way(node, record) {
            anyhow::bail!(
                "{} is a link now, so the stored result is not put back and the task runs",
                link.display()
            );
        }
        let source = self.outputs_dir(&record.key);
        let source = source.join(record.folder.as_deref().unwrap_or_default());
        let mut restored = 0;
        for relative in &record.outputs {
            let cached = kept_as(&source, relative);
            let destination = node.dir.join(relative);
            let bytes = rasp_write::read(&cached).with_context(|| {
                format!(
                    "cached output {} is missing; rerun with --force",
                    cached.display()
                )
            })?;
            let permissions = std::fs::metadata(&cached)?.permissions();
            if rasp_write::read(&destination).ok().as_deref() != Some(bytes.as_slice()) {
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::write::replace_this_name(&destination, &bytes)?;
            } else if std::fs::metadata(&destination)?.permissions() == permissions {
                continue;
            }
            std::fs::set_permissions(&destination, permissions)?;
            restored += 1;
        }
        for (relative, target) in &record.links {
            let destination = node.dir.join(relative);
            if leads_to(&destination).as_ref() != Some(target) {
                link(target, &destination)?;
                restored += 1;
            }
        }
        for relative in &record.empty_folders {
            std::fs::create_dir_all(node.dir.join(relative))?;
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

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::path::Path;

    use sha2::{Digest as _, Sha256};

    use super::{
        Kept, Patterns, digest, fixed_start, hash_inputs, name_below, plain_with_slashes,
        whole_folder,
    };

    #[test]
    fn only_small_files_are_kept_and_the_hash_stays_the_same() {
        assert!(Kept::new(vec![0; 64 * 1024 + 1]).is_none());
        let kept: Vec<Kept> = (0..300)
            .filter_map(|_| Kept::new(vec![0; 64 * 1024]))
            .collect();
        assert!(!kept.is_empty() && kept.len() <= 256, "{}", kept.len());
        drop(kept);
        let folder = tempfile::tempdir().unwrap();
        for (name, size) in [("a.ts", 9), ("b.ts", 70_000), ("c.ts", 0)] {
            std::fs::write(folder.path().join(name), "x".repeat(size)).unwrap();
        }
        let read = |keeps| hash_inputs(folder.path(), &["**".to_owned()], &[], keeps).unwrap();
        let (kept, not_kept) = (read(true), read(false));
        assert_eq!(kept.hash, not_kept.hash);
        assert_eq!(kept.files, ["a.ts", "b.ts", "c.ts"]);
        let kept = kept.kept.into_inner().unwrap();
        assert!(kept[1].is_none());
        assert_eq!(kept[0].as_ref().unwrap().bytes(), b"xxxxxxxxx");
        let not_kept = not_kept.kept.into_inner().unwrap();
        assert!(not_kept.iter().all(Option::is_none));
    }

    fn hashed(bytes: &str) -> String {
        crate::output::hex(&Sha256::digest(bytes))
    }

    #[test]
    fn a_plain_file_is_hashed_by_its_bytes_and_a_missing_one_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.txt");
        std::fs::write(&file, "tea").unwrap();
        for _ in 0..2 {
            assert_eq!(digest(&file).unwrap(), hashed("tea"));
        }
        let missing = digest(&folder.path().join("b.txt")).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
        let asked = folder.path().join("b.txt").symlink_metadata().unwrap_err();
        assert_eq!(missing.to_string(), asked.to_string());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_hashed_by_its_target_and_by_the_file_it_leads_to() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        std::fs::write(at("plain"), "tea").unwrap();
        std::fs::write(at("tool"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(at("tool"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(at("folder")).unwrap();
        for target in ["plain", "tool", "folder", "nothing"] {
            symlink(target, at(&format!("to-{target}"))).unwrap();
        }
        symlink("to-tool", at("to-to-tool")).unwrap();
        for (name, wanted) in [
            ("plain", hashed("tea")),
            ("tool", hashed("#!/bin/sh\n") + "+x"),
            ("folder", hashed("not a regular file\0") + "+x"),
            ("to-plain", hashed("symlink plain\0tea")),
            ("to-tool", hashed("symlink tool\0#!/bin/sh\n") + "+x"),
            ("to-folder", hashed("symlink folder\0") + "+x"),
            ("to-nothing", hashed("symlink nothing\0")),
            ("to-to-tool", hashed("symlink to-tool\0#!/bin/sh\n") + "+x"),
        ] {
            assert_eq!(digest(&at(name)).unwrap(), wanted, "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_is_hashed_by_its_target() {
        let folder = tempfile::tempdir().unwrap();
        let (real, link) = (folder.path().join("real"), folder.path().join("link"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("a.txt"), "tea").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&link, &real])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let target = std::fs::read_link(&link).unwrap();
        let wanted = format!("symlink {}\0", target.to_string_lossy());
        assert_eq!(digest(&link).unwrap(), hashed(&wanted));
        assert_eq!(digest(&link.join("a.txt")).unwrap(), hashed("tea"));
        assert_eq!(digest(&real).unwrap(), hashed("not a regular file\0"));
    }

    #[test]
    fn a_whole_folder_holds_what_its_glob_matches() {
        let plain = ["src/**", "a/b-c_d.e/**", ".github/**"];
        let others = [
            "**",
            "/**",
            "./a/**",
            "a//**",
            "a/../b/**",
            "a*/**",
            "a/b**",
            "!a/**",
        ];
        assert!(others.iter().all(|glob| whole_folder(glob).is_none()));
        let names = [
            "src",
            "src/a",
            "src/a/b.c",
            "srcs/a",
            "a/src/b",
            "a/b-c_d.e/f",
            "a/b-c_dxe/f",
            ".github/x/y",
            "github/x",
        ];
        for pattern in plain {
            assert!(whole_folder(pattern).is_some(), "{pattern}");
            let glob = globset::Glob::new(pattern).unwrap().compile_matcher();
            let patterns = Patterns::new(&[pattern.to_owned()]).unwrap();
            for name in names {
                assert_eq!(
                    patterns.matches(name),
                    glob.is_match(name),
                    "{pattern} {name}"
                );
            }
        }
        let without = ["src/**", "!src/b/**"].map(str::to_owned);
        let without = Patterns::new(&without).unwrap();
        assert!(without.matches("src/a") && !without.matches("src/b/c"));
    }

    #[test]
    fn the_name_below_a_folder_is_the_one_of_the_standard_library() {
        let folders = [
            "", ".", "./", "/", "/a", "/a/", "/a/b", "a", "a/b", "/a b/é",
        ];
        let ends = ["", "c", "c/d", "/c", ".c", "é/c d", "c\\d", "ab"];
        for folder in folders.map(Path::new) {
            for end in ends {
                let joined = folder.join(end);
                let glued = format!("{}{end}", folder.display());
                for path in [joined.as_path(), Path::new(&glued), Path::new(end)] {
                    let slow = path.strip_prefix(folder).ok();
                    let slow = slow.map(|name| name.to_string_lossy().replace('\\', "/"));
                    assert_eq!(name_below(path, folder), slow, "{path:?} below {folder:?}");
                }
            }
        }
    }

    #[test]
    fn a_pattern_keeps_the_place_where_its_folder_begins() {
        for (pattern, has_shares, shown, start) in [
            ("./src//a/", false, "src/a", "src/a"),
            ("src/x/../a/*.rs", false, "src/a/*.rs", "src/a"),
            ("../shared/**", false, "../shared/**", "../shared"),
            ("/srv/a", false, "/srv/a", "/srv/a"),
            ("//srv/a", false, "/srv/a", "/srv/a"),
            ("C:/work/./a", true, "C:/work/a", "C:/work/a"),
            ("C:/work/*/a", true, "C:/work/*/a", "C:/work"),
            (
                "//server/share/a",
                true,
                "//server/share/a",
                "//server/share/a",
            ),
            (".", false, "**", ""),
        ] {
            let found = plain_with_slashes(pattern, has_shares);
            assert_eq!(found, shown, "{pattern}");
            assert_eq!(fixed_start(&found), start, "{pattern}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_pattern_with_backslashes_names_the_same_files() {
        for (pattern, shown) in [
            (r"C:\work\a", "C:/work/a"),
            (r"..\shared\**", "../shared/**"),
            (r".\src\a", "src/a"),
            (r"\\server\share\a", "//server/share/a"),
        ] {
            assert_eq!(super::plain(pattern), shown);
        }
    }
}
