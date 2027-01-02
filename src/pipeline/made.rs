use std::collections::{BTreeMap, HashSet};
use std::fs::Metadata;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use sha2::{Digest as _, Sha256};
use twox_hash::XxHash3_128;

use super::cache::{Cache, Record, leads_to, plain};
use super::graph::Node;
use super::scene::look;
use crate::output::hex;

const FILE: &str = "made";
const LARGEST: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub(super) struct Made {
    known: Arc<Mutex<Option<HashSet<u128>>>>,
}

#[derive(Debug, Default)]
pub(super) struct Before {
    unknown: BTreeMap<String, (String, Option<SystemTime>)>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Todo<'a> {
    File(usize),
    Mode(usize),
    Link(&'a str, &'a str),
    Folder(&'a str),
}

#[derive(Debug)]
enum Found {
    Same,
    Missing,
    Mode { is_program: bool, was_program: bool },
    Other(String),
    Link,
    Blocked,
}

#[cfg(unix)]
pub(super) fn mode(meta: &Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
pub(super) fn mode(meta: &Metadata) -> u32 {
    if meta.permissions().readonly() {
        0o444
    } else {
        0o666
    }
}

fn of_link(target: &str) -> String {
    format!("link {target}")
}

fn state(path: &Path) -> String {
    let is_link = path.is_symlink();
    if is_link && let Some(target) = leads_to(path) {
        return of_link(&target);
    }
    let read = rasp_write::read(path);
    read.map_or_else(
        |_| "unreadable".to_owned(),
        |bytes| hex(&Sha256::digest(bytes)),
    )
}

fn lines(text: &str) -> impl Iterator<Item = u128> {
    text.lines()
        .filter(|line| line.len() == 32)
        .filter_map(|line| u128::from_str_radix(line, 16).ok())
}

fn compare(path: &Path, digest: &str, mode_of_result: Option<u32>) -> Found {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(error) if error.kind() == ErrorKind::NotFound => return Found::Missing,
        Err(_) => return Found::Blocked,
    };
    if meta.is_dir() {
        return Found::Blocked;
    }
    let found = rasp_write::read(path).map(|bytes| hex(&Sha256::digest(bytes)));
    match found {
        Ok(found) if found == digest => {
            let (now, then) = (mode(&meta), mode_of_result);
            if meta.is_symlink() || then.is_none_or(|then| then == now) {
                return Found::Same;
            }
            Found::Mode {
                is_program: now & 0o111 != 0,
                was_program: then.is_some_and(|then| then & 0o111 != 0),
            }
        }
        _ if meta.is_symlink() => Found::Link,
        found => Found::Other(found.unwrap_or_default()),
    }
}

fn link_on_the_way(dir: &Path, places: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let mut seen = HashSet::new();
    for place in places {
        for folder in place.ancestors() {
            if folder.as_os_str().is_empty() || !seen.insert(folder.to_path_buf()) {
                break;
            }
            if dir.join(folder).is_symlink() {
                let all = folder.ancestors().filter(|at| !at.as_os_str().is_empty());
                let first = all.filter(|at| dir.join(at).is_symlink()).last();
                return first.map(Path::to_path_buf);
            }
        }
    }
    None
}

fn is_ignored(dir: &Path, names: &[&str]) -> Vec<bool> {
    let top = dunce::canonicalize(dir);
    let real = |name: &&str| {
        let path = dunce::canonicalize(dir.join(name)).ok()?;
        let name = path.strip_prefix(top.as_ref().ok()?).ok()?.to_str()?;
        Some(format!("./{}", name.replace('\\', "/")))
    };
    let real: Vec<Option<String>> = names.iter().map(real).collect();
    let asked: Vec<&str> = real.iter().flatten().map(String::as_str).collect();
    let ignored = if asked.is_empty() {
        HashSet::new()
    } else {
        let found = crate::hooks::git::ignored(dir, &asked);
        found.unwrap_or_default().into_iter().collect()
    };
    real.iter()
        .map(|name| name.as_ref().is_some_and(|name| ignored.contains(name)))
        .collect()
}

pub(super) fn names(all: &[&str]) -> String {
    match all {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, rest @ ..] => format!("{one} and {} more", rest.len()),
    }
}

impl Made {
    fn with<T>(&self, cache: &Cache, ask: impl FnOnce(&mut HashSet<u128>) -> T) -> T {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        ask(known.get_or_insert_with(|| {
            let text = crate::cache::read_shared(&cache.dir.join(FILE)).unwrap_or_default();
            lines(&text).collect()
        }))
    }
}

impl Cache {
    fn entry(&self, node: &Node, relative: &str, state: &str) -> u128 {
        let folder = crate::engine::relative(&self.root, &node.dir);
        let name = plain(&format!("{folder}/{relative}"));
        XxHash3_128::oneshot(format!("{name}\0{state}").as_bytes())
    }

    fn is_made(&self, node: &Node, relative: &str, state: &str) -> bool {
        let entry = self.entry(node, relative, state);
        self.made.with(self, |known| known.contains(&entry))
    }

    pub(super) fn not_made(&self, node: &Node, names: Vec<String>) -> Vec<String> {
        let mut names = names;
        names.retain(|name| !self.is_made(node, name, &state(&node.dir.join(name))));
        names
    }

    pub(super) fn before(&self, node: &Node, covered: &[String]) -> Before {
        let seen = |name: &String| {
            let path = node.dir.join(name);
            (name.clone(), (state(&path), look(&path).0.modified()))
        };
        let seen: Vec<_> = if rasp_write::has_workers() {
            covered.par_iter().map(seen).collect()
        } else {
            covered.iter().map(seen).collect()
        };
        let unknown = seen
            .into_iter()
            .filter(|(name, (state, _))| !self.is_made(node, name, state));
        Before {
            unknown: unknown.collect(),
        }
    }

    pub(super) fn note_made(
        &self,
        node: &Node,
        record: &Record,
        last: Option<&Record>,
        before: &Before,
    ) -> Result<()> {
        let states = |record: &Record| -> BTreeMap<String, String> {
            let files = record.outputs.iter().cloned().zip(record.digests.clone());
            let links = record.links.iter();
            let links = links.map(|(name, target)| (name.clone(), of_link(target)));
            files.chain(links).collect()
        };
        let last = if before.unknown.is_empty() {
            BTreeMap::new()
        } else {
            last.map(states).unwrap_or_default()
        };
        let mut entries = Vec::new();
        for (name, state) in states(record) {
            let entry = |state: &str| self.entry(node, &name, state);
            match before.unknown.get(&name) {
                None => entries.push(entry(&state)),
                Some((was, time)) if *was == state => {
                    if look(&node.dir.join(&name)).0.modified() != *time {
                        entries.push(entry(&state));
                    }
                }
                Some((was, _)) => {
                    if last.get(&name) == Some(&state) {
                        entries.extend([entry(&state), entry(was)]);
                    }
                }
            }
        }
        self.add_made(entries)
    }

    fn add_made(&self, mut entries: Vec<u128>) -> Result<()> {
        self.made.with(self, |known| {
            entries.retain(|entry| known.insert(*entry));
        });
        if entries.is_empty() {
            return Ok(());
        }
        let path = self.dir.join(FILE);
        let mut text = String::new();
        for entry in entries {
            text.push_str(&format!("{entry:032x}\n"));
        }
        let size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        if usize::try_from(size).is_ok_and(|size| size > LARGEST) {
            let all = crate::cache::read_shared(&path)?;
            let all: Vec<&str> = all.lines().collect();
            let newest = all.get(all.len() / 2..).unwrap_or_default().join("\n");
            let newest = format!("{newest}\n{text}");
            _ = crate::cache::write_shared(&self.dir, &path, newest.as_bytes())?;
            return Ok(());
        }
        let mut file = std::fs::File::options()
            .append(true)
            .create(true)
            .open(&path)
            .with_context(|| format!("cannot open {}", path.display()))?;
        Ok(file.write_all(text.as_bytes())?)
    }

    pub(super) fn todo<'a>(&self, node: &Node, record: &'a Record) -> Result<Vec<Todo<'a>>> {
        let wanted: Vec<(&String, &String, Option<u32>)> = record
            .outputs
            .iter()
            .zip(&record.digests)
            .enumerate()
            .map(|(at, (name, digest))| (name, digest, record.modes.get(at).copied()))
            .collect();
        let found = |(name, digest, mode): &(&String, &String, Option<u32>)| {
            compare(&node.dir.join(name), digest, *mode)
        };
        let found: Vec<Found> = if rasp_write::has_workers() {
            wanted.par_iter().map(found).collect()
        } else {
            wanted.iter().map(found).collect()
        };
        let mut todo = Vec::new();
        let mut unsure: Vec<&str> = Vec::new();
        for (at, (found, (name, digest, _))) in found.iter().zip(&wanted).enumerate() {
            let is_made = |state: &str| self.is_made(node, name, state);
            match found {
                Found::Same => {}
                Found::Missing => todo.push(Todo::File(at)),
                Found::Mode {
                    is_program,
                    was_program,
                } => {
                    let is_made = is_made(digest);
                    if is_program == was_program && !is_made {
                        continue;
                    }
                    if *is_program && !was_program || !is_made {
                        unsure.push(name);
                    }
                    todo.push(Todo::Mode(at));
                }
                Found::Other(state) => {
                    if !is_made(state) {
                        unsure.push(name);
                    }
                    todo.push(Todo::File(at));
                }
                Found::Link => return Err(is_a_link(Path::new(name))),
                Found::Blocked => return Err(is_in_the_way(name)),
            }
        }
        for (name, target) in &record.links {
            let path = node.dir.join(name);
            match path.symlink_metadata() {
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Ok(meta) if !meta.is_dir() => {
                    if leads_to(&path).as_ref() == Some(target) {
                        continue;
                    }
                    if !self.is_made(node, name, &state(&path)) {
                        return Err(is_not_ours(&[name]));
                    }
                }
                _ => return Err(is_in_the_way(name)),
            }
            todo.push(Todo::Link(name, target));
        }
        for name in &record.empty_folders {
            match node.dir.join(name).symlink_metadata() {
                Ok(meta) if meta.is_dir() => {}
                Ok(meta) if meta.is_symlink() => return Err(is_a_link(Path::new(name))),
                Err(error) if error.kind() == ErrorKind::NotFound => todo.push(Todo::Folder(name)),
                _ => return Err(is_in_the_way(name)),
            }
        }
        let places = todo.iter().filter_map(|todo| {
            let name = match todo {
                Todo::File(at) | Todo::Mode(at) => record.outputs.get(*at)?.as_str(),
                Todo::Link(name, _) | Todo::Folder(name) => name,
            };
            Path::new(name).parent().map(Path::to_path_buf)
        });
        if let Some(link) = link_on_the_way(&node.dir, places) {
            return Err(is_a_link(&link));
        }
        if !unsure.is_empty() {
            let ignored = is_ignored(&node.dir, &unsure);
            let mut is_ignored = ignored.iter();
            unsure.retain(|_| !is_ignored.next().copied().unwrap_or(false));
        }
        if unsure.is_empty() {
            Ok(todo)
        } else {
            Err(is_not_ours(&unsure))
        }
    }
}

fn is_a_link(link: &Path) -> anyhow::Error {
    anyhow::anyhow!(
        "{} is a link now, so the stored result is not put back and the task runs",
        link.display()
    )
}

fn is_in_the_way(name: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "{name} is in the way, so the stored result is not put back and the task runs; move it away or leave it out of `outputs`"
    )
}

fn is_not_ours(all: &[&str]) -> anyhow::Error {
    let (have, them) = if all.len() > 1 {
        ("have", "them")
    } else {
        ("has", "it")
    };
    anyhow::anyhow!(
        "{} {have} changed and git does not ignore {them}, so the stored result is not put back and the task runs; leave files that the task does not write out of `outputs`",
        names(all)
    )
}
