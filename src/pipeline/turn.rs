use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::cache::Cache;
use super::exec;
use super::graph::Node;

const FOLDER: &str = "turns";

pub(super) enum Turn {
    Ours(Option<File>),
    Later(File),
}

pub(super) fn name(node: &Node) -> Option<String> {
    if node.spec.outputs.is_empty() || node.spec.serves.is_some() {
        return None;
    }
    let mut hasher = Sha256::new();
    hasher.update(node.dir.to_string_lossy().as_bytes());
    hasher.update([0]);
    hasher.update(node.id.as_bytes());
    Some(crate::output::hex(&hasher.finalize()))
}

fn is_ours_from_outside(name: &str) -> bool {
    std::env::var(exec::RUNNING).is_ok_and(|outer| outer.lines().any(|line| line == name))
}

pub(super) fn take(cache: &Cache, node: &Node, may_create: bool) -> Turn {
    let lock = name(node)
        .filter(|name| !is_ours_from_outside(name))
        .and_then(|name| opened(cache, &name, may_create));
    let Some(lock) = lock else {
        return Turn::Ours(None);
    };
    match lock.try_lock() {
        Ok(()) => Turn::Ours(Some(lock)),
        Err(TryLockError::WouldBlock) => Turn::Later(lock),
        Err(TryLockError::Error(_)) => Turn::Ours(None),
    }
}

fn opened(cache: &Cache, name: &str, may_create: bool) -> Option<File> {
    let folder = folder(&cache.dir);
    if may_create {
        cache.prepare().ok()?;
    } else if !cache.dir.is_dir() {
        return None;
    }
    std::fs::create_dir_all(&folder).ok()?;
    File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(folder.join(name))
        .ok()
}

pub(super) fn folder(cache: &Path) -> PathBuf {
    cache.join(FOLDER)
}

pub(super) fn are_taken(cache: &Path) -> bool {
    rasp_write::own_folder(&folder(cache)).iter().any(|entry| {
        File::open(entry.path())
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(TryLockError::WouldBlock)))
    })
}
