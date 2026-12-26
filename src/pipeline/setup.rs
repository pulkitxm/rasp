use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::cache::Cache;
use super::graph::Node;
use crate::output::hex;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Made {
    path: String,
    len: u64,
    modified: u128,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    key: String,
    made: Vec<Made>,
}

fn stamp(node: &Node, key: &str) -> Option<Stamp> {
    if node.spec.creates.is_empty() || node.spec.inputs.is_none() {
        return None;
    }
    let made = node
        .spec
        .creates
        .iter()
        .map(|path| made(&node.dir, path))
        .collect::<Option<Vec<_>>>()?;
    Some(Stamp {
        key: key.to_owned(),
        made,
    })
}

fn made(dir: &Path, path: &str) -> Option<Made> {
    let found = std::fs::metadata(dir.join(path)).ok()?;
    let modified = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Made {
        path: path.to_owned(),
        len: if found.is_dir() { 0 } else { found.len() },
        modified: modified.as_nanos(),
    })
}

fn file(cache: &Cache, node: &Node) -> PathBuf {
    let name = hex(&Sha256::digest(node.id.as_bytes()));
    cache.dir.join("setup").join(format!("{name}.json"))
}

pub(super) fn is_current(cache: &Cache, node: &Node, key: &str) -> bool {
    std::fs::read_to_string(file(cache, node))
        .ok()
        .and_then(|text| serde_json::from_str::<Stamp>(&text).ok())
        .is_some_and(|known| stamp(node, key).as_ref() == Some(&known))
}

pub(super) fn forget(cache: &Cache, node: &Node) {
    drop(std::fs::remove_file(file(cache, node)));
}

pub(super) fn remember(cache: &Cache, node: &Node, key: &str) -> anyhow::Result<()> {
    let Some(stamp) = stamp(node, key) else {
        return Ok(());
    };
    cache.prepare()?;
    let path = file(cache, node);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::write::replace(&path, serde_json::to_vec(&stamp)?)?;
    Ok(())
}
