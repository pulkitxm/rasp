use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::tree::{self, Tree};
use crate::output::hex;
use crate::pipeline::{self, Graph, Loaded, cache::Cache};

const TRUSTED_FOR: Duration = Duration::from_hours(24);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Receipt {
    pub(super) tree: String,
    pub(super) digest: String,
    pub(super) version: String,
    pub(super) finished: u64,
    pub(super) took_ms: u64,
    pub(super) tasks: usize,
}

#[derive(Debug)]
pub(super) struct Slot {
    dir: PathBuf,
    path: PathBuf,
    tree: String,
    digest: String,
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub(super) fn digest(graph: &Graph, loaded: &Loaded, tree: &Tree) -> Result<String> {
    let folder = loaded
        .root
        .strip_prefix(tree.top.canonicalize().as_deref().unwrap_or(&tree.top))
        .unwrap_or(&loaded.root)
        .to_string_lossy()
        .replace('\\', "/");
    pipeline::digest(graph, loaded, &folder)
}

impl Slot {
    pub(super) fn new(graph: &Graph, loaded: &Loaded, tree: &Tree) -> Result<Self> {
        let digest = digest(graph, loaded, tree)?;
        let mut hasher = Sha256::new();
        let base = graph.affected.as_ref().map_or_default(|scope| {
            tree::commit(&tree.top, &scope.base).unwrap_or_else(|| scope.base.clone())
        });
        let mut parts = vec![
            env!("CARGO_PKG_VERSION").to_owned(),
            tree.id.clone(),
            digest.clone(),
            base,
        ];
        for name in graph.nodes.iter().flat_map(|node| &node.spec.pass_env) {
            parts.push(format!(
                "{name}={}",
                std::env::var(name).unwrap_or_default()
            ));
        }
        for part in &parts {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        let dir = Cache::new(&loaded.root).dir;
        Ok(Self {
            path: dir
                .join("ci")
                .join(format!("{}.json", hex(&hasher.finalize()))),
            dir,
            tree: tree.id.clone(),
            digest,
        })
    }

    pub(super) fn load(&self) -> Option<Receipt> {
        let receipt: Receipt = serde_json::from_slice(&std::fs::read(&self.path).ok()?).ok()?;
        let age = now().checked_sub(receipt.finished)?;
        (receipt.tree == self.tree
            && receipt.digest == self.digest
            && receipt.version == env!("CARGO_PKG_VERSION")
            && age < TRUSTED_FOR.as_secs())
        .then_some(receipt)
    }

    pub(super) fn store(&self, tasks: usize, took: Duration) -> Result<()> {
        Cache {
            dir: self.dir.clone(),
        }
        .prepare()?;
        let folder = self.dir.join("ci");
        std::fs::create_dir_all(&folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
        forget_old(&folder);
        let receipt = Receipt {
            tree: self.tree.clone(),
            digest: self.digest.clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            finished: now(),
            took_ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
            tasks,
        };
        crate::write::replace(&self.path, serde_json::to_vec(&receipt)?)?;
        Ok(())
    }
}

pub(super) fn forget(root: &Path, tree: &Tree) {
    let folder = Cache::new(root).dir.join("ci");
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_of_this_tree = std::fs::read(entry.path())
            .ok()
            .and_then(|text| serde_json::from_slice::<Receipt>(&text).ok())
            .is_some_and(|receipt| receipt.tree == tree.id);
        if is_of_this_tree {
            drop(std::fs::remove_file(entry.path()));
        }
    }
}

fn forget_old(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_old = entry
            .metadata()
            .and_then(|found| found.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > TRUSTED_FOR));
        if is_old {
            drop(std::fs::remove_file(entry.path()));
        }
    }
}
