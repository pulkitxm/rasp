use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs::Metadata;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use sha2::{Digest as _, Sha256};
use twox_hash::XxHash3_128;

use super::cache::{Cache, Reads, Record, leads_to, plain};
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

#[derive(Debug, Default)]
pub(super) struct Named {
    reads: Option<Reads>,
    files: Vec<String>,
}

impl Named {
    pub(super) fn new(inputs: &[String], mut covered: Vec<String>) -> Self {
        let reads = Reads::new(inputs, &[], false).ok();
        covered.retain(|name| reads.as_ref().is_some_and(|reads| reads.file(name)));
        Self {
            reads,
            files: covered,
        }
    }

    fn holds(&self, name: &str) -> bool {
        self.reads.as_ref().is_some_and(|reads| reads.file(name))
    }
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

fn states(record: &Record) -> BTreeMap<&str, String> {
    let files = record.outputs.iter().zip(&record.digests);
    let files = files.map(|(name, digest)| (name.as_str(), digest.clone()));
    let links = record.links.iter();
    let links = links.map(|(name, target)| (name.as_str(), of_link(target)));
    files.chain(links).collect()
}

pub(super) fn others(record: &Record) -> BTreeMap<String, String> {
    if record.others.is_empty() {
        return BTreeMap::new();
    }
    let known = states(record);
    let others = record.others.iter().filter_map(|name| {
        let state = known.get(name.as_str())?;
        Some((name.clone(), state.clone()))
    });
    others.collect()
}

pub(super) fn passed_on(key: String, others: &BTreeMap<String, String>) -> String {
    if others.is_empty() {
        return key;
    }
    let mut hasher = Sha256::new();
    hasher.update(key);
    for (name, state) in others {
        hasher.update(format!("\0{name}\0{state}"));
    }
    hex(&hasher.finalize())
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

    pub(super) fn not_made(
        &self,
        node: &Node,
        record: Option<&Record>,
        named: &Named,
    ) -> Vec<String> {
        if named.files.is_empty() {
            return Vec::new();
        }
        let known = record.map_or_default(states);
        let is_made = |name: &String| {
            known.get(name.as_str()).map_or_else(
                || self.is_made(node, name, &state(&node.dir.join(name))),
                |state| self.is_made(node, name, state),
            )
        };
        let unknown = named.files.iter().filter(|name| !is_made(name));
        unknown.cloned().collect()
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

    pub(super) fn judge(
        &self,
        node: &Node,
        record: &mut Record,
        last: Option<&Record>,
        before: &Before,
    ) -> Vec<u128> {
        let were_others = last.map_or_default(|last| last.others.clone());
        let last = last.filter(|_| !before.unknown.is_empty());
        let last = last.map_or_default(states);
        let mut entries = Vec::new();
        let mut others = Vec::new();
        for (name, state) in states(record) {
            let entry = |state: &str| self.entry(node, name, state);
            if were_others.iter().any(|other| other == name) {
                others.push(name.to_owned());
            }
            let Some((was, time)) = before.unknown.get(name) else {
                entries.push(entry(&state));
                continue;
            };
            let is_written_again =
                *was == state && look(&node.dir.join(name)).0.modified() != *time;
            let is_made_again = *was != state && last.get(name) == Some(&state);
            if is_written_again || is_made_again {
                entries.extend([entry(&state), entry(was)]);
            } else if others.last().is_none_or(|other| other != name) {
                others.push(name.to_owned());
            }
        }
        record.others = others;
        entries
    }

    pub(super) fn others_now(&self, node: &Node, covered: &[String]) -> BTreeMap<String, String> {
        let states = covered
            .iter()
            .map(|name| (name.clone(), state(&node.dir.join(name))));
        states
            .filter(|(name, state)| !self.is_made(node, name, state))
            .collect()
    }

    pub(super) fn add_made(&self, mut entries: Vec<u128>) -> Result<()> {
        self.made.with(self, |known| {
            entries.retain(|entry| known.insert(*entry));
        });
        if entries.is_empty() {
            return Ok(());
        }
        let path = self.dir.join(FILE);
        let mut text = String::new();
        for entry in entries {
            writeln!(text, "{entry:032x}")?;
        }
        let size = std::fs::metadata(&path).map_or(0, |meta| meta.len());
        if usize::try_from(size).is_ok_and(|size| size > LARGEST) {
            let all = crate::cache::read_shared(&path)?;
            let all: Vec<&str> = all.lines().collect();
            let newest = all
                .get(all.len().div_ceil(2)..)
                .unwrap_or_default()
                .join("\n");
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

    fn new_file<'n>(&self, node: &Node, record: &Record, named: &'n Named) -> Option<&'n String> {
        if named.files.is_empty() {
            return None;
        }
        let known = states(record);
        named.files.iter().find(|name| {
            !known.contains_key(name.as_str())
                && !self.is_made(node, name, &state(&node.dir.join(name)))
        })
    }

    pub(super) fn todo<'a>(
        &self,
        node: &Node,
        record: &'a Record,
        named: &Named,
    ) -> Result<Vec<Todo<'a>>> {
        if let Some(name) = self.new_file(node, record, named) {
            return Err(is_an_input(name, "is new"));
        }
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
                Found::Missing => {
                    if named.holds(name) && !is_made(digest) {
                        return Err(is_an_input(name, "is gone"));
                    }
                    todo.push(Todo::File(at));
                }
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

fn is_an_input(name: &str, what: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "{name} {what} and `inputs` names it, so the stored result is not put back and the task runs; leave files that the task does not write out of `outputs`"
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
