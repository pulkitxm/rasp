use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use super::around::digest_in_pieces;
use super::cache::Content;
use super::config::Step;
use super::graph::Node;
use super::up_to_repository;
use crate::cache::changed_since;

pub(super) type Digests = BTreeMap<String, String>;

const LEFT_TO_OTHERS: [&str; 7] = [
    ".git",
    ".hg",
    ".jj",
    ".rasp",
    ".ruff_cache",
    ".venv",
    "node_modules",
];
const CONFIGS_OF_RUFF: [&str; 3] = [".ruff.toml", "pyproject.toml", "ruff.toml"];

pub(super) fn counts(node: &Node) -> bool {
    let is_counted = |step| matches!(step, Step::Check | Step::Fmt | Step::Lint | Step::Schema);
    node.spec.run.is_none() && node.spec.inputs.is_none() && node.spec.step.is_some_and(is_counted)
}

fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = plain.pop(),
            part => plain.push(part),
        }
    }
    plain
}

fn extended(config: &Path) -> Option<PathBuf> {
    let text = rasp_write::own_text(config)?;
    let table: toml::Table = text.parse().ok()?;
    let ruff = if config.ends_with("pyproject.toml") {
        table.get("tool")?.get("ruff")?.as_table()?
    } else {
        &table
    };
    Some(config.parent()?.join(ruff.get("extend")?.as_str()?))
}

fn with_extended(reads: &mut Vec<PathBuf>, dir: &Path, content: &Content) {
    let is_config = |path: &Path| CONFIGS_OF_RUFF.iter().any(|name| path.ends_with(name));
    let inside = content.files.iter().map(|name| dir.join(name));
    let mut left: Vec<PathBuf> = inside.filter(|path| is_config(path)).collect();
    let mut known = HashSet::new();
    while let Some(config) = left.pop() {
        if known.insert(config.clone())
            && let Some(next) = extended(&config)
        {
            reads.push(next.clone());
            left.push(next);
        }
    }
}

struct Place {
    dir: PathBuf,
    top: PathBuf,
}

impl Place {
    fn of(dir: &Path) -> Option<Self> {
        let dir = dunce::canonicalize(dir).ok()?;
        let top = up_to_repository(&dir).last().unwrap_or(&dir);
        let has_repository = top.join(".git").exists();
        let top = if has_repository { top } else { &dir }.to_path_buf();
        Some(Self { dir, top })
    }

    fn name(&self, path: &Path) -> Option<String> {
        let path = plain(path);
        let real = || dunce::canonicalize(&path).ok();
        let below = match path.strip_prefix(&self.top) {
            Ok(below) => below.to_path_buf(),
            Err(_) => real()?.strip_prefix(&self.top).ok()?.to_path_buf(),
        };
        let is_left = |part: Component<'_>| {
            let name = part.as_os_str().to_string_lossy();
            LEFT_TO_OTHERS.contains(&&*name) || name.starts_with(".env")
        };
        if below.components().any(is_left) {
            return None;
        }
        let own = self.dir.strip_prefix(&self.top).ok()?;
        let shared = own
            .components()
            .zip(below.components())
            .take_while(|(own, other)| own == other)
            .count();
        let up = own.components().skip(shared).map(|_| "..".to_owned());
        let down = below.components().skip(shared);
        let down = down.map(|part| part.as_os_str().to_string_lossy().into_owned());
        Some(up.chain(down).collect::<Vec<_>>().join("/"))
    }
}

pub(super) fn of(
    node: &Node,
    content: &Content,
    mut reads: Vec<PathBuf>,
    since: SystemTime,
) -> Result<Digests, PathBuf> {
    if !counts(node) {
        return Ok(Digests::new());
    }
    with_extended(&mut reads, &node.dir, content);
    let Some(place) = Place::of(&node.dir) else {
        return Ok(Digests::new());
    };
    let inputs: HashSet<&str> = content.files.iter().map(String::as_str).collect();
    let kept = crate::cache::configured_dir(&place.top);
    let kept = kept.map(|dir| dunce::canonicalize(&dir).unwrap_or(dir));
    let mut found = Digests::new();
    for path in reads {
        if kept.as_ref().is_some_and(|kept| path.starts_with(kept)) {
            continue;
        }
        let Some(name) = place.name(&path) else {
            continue;
        };
        if inputs.contains(name.as_str()) || found.contains_key(&name) {
            continue;
        }
        if !rasp_write::is_file(&path) {
            continue;
        }
        if changed_since(&path, since) {
            return Err(path);
        }
        if let Ok(digest) = digest_in_pieces(&path) {
            drop(found.insert(name, digest));
        }
    }
    Ok(found)
}

pub(super) fn changed(dir: &Path, digests: &Digests) -> impl Iterator<Item = String> {
    let is_same = |name: &str, digest: &String| {
        digest_in_pieces(&dir.join(name)).is_ok_and(|now| now == *digest)
    };
    let changed = digests
        .iter()
        .filter(move |(name, digest)| !is_same(name, digest));
    changed.map(|(name, _)| name.clone())
}

pub(super) fn hold(dir: &Path, digests: &Digests) -> bool {
    changed(dir, digests).next().is_none()
}
