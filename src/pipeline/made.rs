use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use sha2::{Digest as _, Sha256};

use super::cache::{self, Cache, Reads, Record};
use super::graph::Graph;
use super::graph::Node;

const DIR: &str = "made";

#[derive(Debug, Default)]
struct Made {
    key: String,
    names: BTreeSet<String>,
}

type Time = Option<SystemTime>;

fn time(path: &Path) -> Time {
    path.symlink_metadata().ok()?.modified().ok()
}

#[derive(Debug)]
pub(super) struct Present(BTreeMap<String, Time>);

impl Present {
    pub(super) fn of(node: &Node) -> Option<Self> {
        let mut found = BTreeMap::new();
        let outputs = node.spec.outputs.iter();
        for output in outputs.filter(|output| !output.starts_with('!')) {
            let pattern = cache::plain(output);
            let start = cache::fixed_start(&pattern);
            let top = node.dir.join(start);
            let Ok(meta) = top.symlink_metadata() else {
                continue;
            };
            if !meta.is_dir() {
                _ = found.insert(start.to_owned(), meta.modified().ok());
                continue;
            }
            for (_, path) in cache::every_file(&top).ok()? {
                if let Some(name) = cache::exact_name(&path, &node.dir) {
                    _ = found.insert(name, time(&path));
                }
            }
        }
        Some(Self(found))
    }
}

struct Others(Vec<(PathBuf, Reads)>);

impl Others {
    fn of(graph: &Graph, index: usize) -> Self {
        let Some(own) = graph.nodes.get(index) else {
            return Self(Vec::new());
        };
        let others = graph.nodes.iter().enumerate().filter(|(other, node)| {
            *other != index
                && !node.spec.outputs.is_empty()
                && (node.dir.starts_with(&own.dir) || own.dir.starts_with(&node.dir))
        });
        let writes = |node: &Node| {
            let reads = Reads::new(&node.spec.outputs, &[], false).ok()?;
            Some((node.dir.clone(), reads))
        };
        Self(others.filter_map(|(_, node)| writes(node)).collect())
    }

    fn write(&self, path: &Path) -> bool {
        let names = self
            .0
            .iter()
            .filter_map(|(dir, reads)| Some((cache::exact_name(path, dir)?, reads)));
        names.into_iter().any(|(name, reads)| reads.file(&name))
    }
}

fn place(cache: &Cache, node: &Node) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(node.dir.as_os_str().as_encoded_bytes());
    hasher.update([0]);
    hasher.update(node.id.as_bytes());
    cache
        .dir
        .join(DIR)
        .join(crate::output::hex(&hasher.finalize()))
}

enum Last {
    Same,
    Other(Made),
}

fn last(cache: &Cache, node: &Node, key: &str) -> Last {
    let text = crate::cache::read_shared(&place(cache, node)).unwrap_or_default();
    let (last, names) = text.split_once('\n').unwrap_or_default();
    if last == key {
        return Last::Same;
    }
    Last::Other(serde_json::from_str(names).map_or_else(
        |_| Made::default(),
        |names| Made {
            key: last.to_owned(),
            names,
        },
    ))
}

fn keep(cache: &Cache, node: &Node, made: &Made) -> Result<()> {
    let dir = cache.dir.join(DIR);
    std::fs::create_dir_all(&dir)?;
    let text = format!("{}\n{}", made.key, serde_json::to_string(&made.names)?);
    crate::cache::write_shared(&dir, &place(cache, node), text.as_bytes()).map(drop)
}

fn names(record: &Record) -> impl Iterator<Item = &String> {
    record.outputs.iter().chain(record.links.keys())
}

pub(super) fn remember(
    cache: &Cache,
    (graph, index): (&Graph, usize),
    record: &Record,
    before: &Present,
) -> Result<()> {
    let Some(node) = graph.nodes.get(index) else {
        return Ok(());
    };
    let others = Others::of(graph, index);
    let is_new = |name: &&String| {
        let path = node.dir.join(name);
        before.0.get(*name).is_none_or(|then| *then != time(&path)) && !others.write(&path)
    };
    let made = Made {
        key: record.key.clone(),
        names: names(record).filter(is_new).cloned().collect(),
    };
    keep(cache, node, &made)
}

fn is_as_written(cache: &Cache, old: &Record, name: &str, path: &Path) -> bool {
    if let Some(target) = old.links.get(name) {
        return cache::leads_to(path).as_ref() == Some(target);
    }
    let stored = cache.stored(old, name);
    let size = |path: &Path| Some(path.symlink_metadata().ok()?.len());
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
        && size(path) == size(&stored)
        && rasp_write::read(path)
            .ok()
            .zip(rasp_write::read(&stored).ok())
            .is_some_and(|(now, then)| now == then)
}

fn is_below(dir: &Path, name: &str, path: &Path) -> bool {
    let is_plain = |part: Component<'_>| matches!(part, Component::Normal(_));
    Path::new(name).components().all(is_plain)
        && path
            .parent()
            .and_then(|folder| dunce::canonicalize(folder).ok())
            .zip(dunce::canonicalize(dir).ok())
            .is_some_and(|(folder, dir)| folder.starts_with(dir))
}

fn remove_left(cache: &Cache, node: &Node, record: &Record, last: &Made, others: &Others) -> usize {
    let Some(old) = cache.load(&last.key) else {
        return 0;
    };
    let Ok(own) = Reads::new(&node.spec.outputs, &[], false) else {
        return 0;
    };
    let wanted: BTreeSet<&String> = names(record).collect();
    let mut removed = 0;
    for name in last.names.iter().filter(|name| !wanted.contains(name)) {
        let path = node.dir.join(name);
        let is_left = own.file(name)
            && is_below(&node.dir, name, &path)
            && !others.write(&path)
            && is_as_written(cache, &old, name, &path);
        if !is_left || std::fs::remove_file(&path).is_err() {
            continue;
        }
        removed += 1;
        let mut folder = name.as_str();
        while let Some((above, _)) = folder.rsplit_once('/') {
            folder = above;
            let is_wanted = record.empty_folders.iter().any(|empty| empty == folder);
            if is_wanted || !own.file(folder) || std::fs::remove_dir(node.dir.join(folder)).is_err()
            {
                break;
            }
        }
    }
    removed
}

pub(super) fn restore(
    cache: &Cache,
    (graph, index): (&Graph, usize),
    record: &Record,
) -> Result<usize> {
    let Some(node) = graph.nodes.get(index) else {
        return Ok(0);
    };
    if node.spec.outputs.is_empty() {
        return cache.restore(node, record);
    }
    let Last::Other(last) = last(cache, node, &record.key) else {
        return cache.restore(node, record);
    };
    let others = Others::of(graph, index);
    let removed = remove_left(cache, node, record, &last, &others);
    let is_ours = |name: &&String| {
        let path = node.dir.join(name);
        last.names.contains(*name) || path.symlink_metadata().is_err() && !others.write(&path)
    };
    let made = Made {
        key: record.key.clone(),
        names: names(record).filter(is_ours).cloned().collect(),
    };
    let restored = cache.restore(node, record)?;
    drop(keep(cache, node, &made));
    Ok(removed + restored)
}
