use std::collections::BTreeSet;
use std::fs::Metadata;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use sha2::{Digest as _, Sha256};

use crate::child::random;
use crate::hooks::git;
use crate::style::plural;

const COPIES: &str = "rasp-ci-work";
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const MOST_COPIES: usize = 10;
const MOST_NEW_FILES: usize = 2000;
const MOST_NAMED: usize = 10;
const MOST_REPOSITORIES: usize = 100;

#[derive(Debug)]
struct Kept {
    name: String,
    copied: Option<Hash>,
    is_a_file: bool,
    link: Option<PathBuf>,
    stamp: Option<Stamp>,
}

type Hash = [u8; 32];
type Stamp = (u64, SystemTime, u32);

#[derive(Debug)]
struct Work {
    top: PathBuf,
    folders: Vec<String>,
    unreadable: Vec<String>,
    heads: Vec<(String, String)>,
    folder: PathBuf,
    kept: Vec<Kept>,
    changed: BTreeSet<String>,
}

#[derive(Debug)]
pub(crate) struct Guard<'a> {
    root: &'a Path,
    is_asked: bool,
    work: Option<Work>,
}

impl<'a> Guard<'a> {
    pub(crate) const fn new(root: &'a Path) -> Self {
        Self {
            root,
            is_asked: false,
            work: None,
        }
    }

    pub(crate) fn before(&mut self, source: Option<&str>, out: &mut dyn Write) -> Result<()> {
        if source.is_some() && !self.is_asked {
            self.is_asked = true;
            self.work = Work::keep(self.root);
            match &self.work {
                Some(work) => work.name_what_is_not_kept(out)?,
                None => warn(out)?,
            }
        }
        Ok(())
    }

    pub(crate) fn compare(self, out: &mut dyn Write) -> Result<()> {
        self.work.map_or(Ok(()), |work| work.compare(out))
    }
}

fn warn(out: &mut dyn Write) -> Result<()> {
    Ok(writeln!(
        out,
        "note: rasp cannot keep copies of your files here (git finds no repository it can read, or its git folder cannot be written), so commit or save your work before imported tasks run"
    )?)
}

#[cfg(unix)]
fn mode(found: &Metadata) -> u32 {
    std::os::unix::fs::MetadataExt::mode(found)
}

#[cfg(not(unix))]
fn mode(found: &Metadata) -> u32 {
    u32::from(found.permissions().readonly())
}

fn stamp(path: &Path) -> Option<Stamp> {
    let found = path.symlink_metadata().ok()?;
    Some((found.len(), found.modified().ok()?, mode(&found)))
}

fn hash(path: &Path) -> Option<Hash> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    Some(Sha256::digest(rasp_write::read_disk(path).ok()?).into())
}

fn is_readable(top: &Path, folder: &str) -> bool {
    let inside = top.join(folder);
    git::paths_of_a_submodule(&inside, &["ls-files", "-z", "--stage"]).is_ok()
        && git::paths_of_a_submodule(&inside, &["rev-parse", "--show-prefix"])
            .is_ok_and(|prefix| prefix.concat().trim().is_empty())
}

fn head_of(top: &Path, folder: &str) -> Option<String> {
    let args = ["rev-parse", "-q", "--verify", "HEAD"];
    let found = listed_in(top, folder, &args).ok()?.concat();
    is_readable(top, folder).then(|| found.trim().to_owned())
}

fn repositories(top: &Path) -> (Vec<String>, Vec<String>) {
    let mut found = vec![String::new()];
    let mut unreadable = Vec::new();
    let mut next = 0;
    while let Some(folder) = found
        .get(next)
        .filter(|_| next < MOST_REPOSITORIES)
        .cloned()
    {
        next += 1;
        let entries = listed_in(top, &folder, &["ls-files", "-z", "--stage"]).unwrap_or_default();
        let paths: BTreeSet<&str> = entries
            .iter()
            .filter_map(|entry| Some(entry.strip_prefix("160000 ")?.split_once('\t')?.1))
            .collect();
        for path in paths {
            let inside = format!("{folder}{path}/");
            if !top.join(&inside).join(".git").exists() {
                continue;
            }
            if is_readable(top, &inside) {
                found.push(inside);
            } else {
                unreadable.push(inside);
            }
        }
    }
    (found, unreadable)
}

fn listed_in(top: &Path, folder: &str, args: &[&str]) -> Result<Vec<String>> {
    if folder.is_empty() {
        return git::paths(top, args);
    }
    let inside = top.join(folder);
    if !inside.join(".git").exists() {
        bail!("{folder} is no repository");
    }
    git::paths_of_a_submodule(&inside, args)
}

fn listed(top: &Path, folders: &[String], args: &[&str]) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for folder in folders {
        let inside = match listed_in(top, folder, args) {
            Ok(inside) => inside,
            Err(error) if folder.is_empty() => return Err(error),
            Err(_) => continue,
        };
        names.extend(inside.iter().map(|name| format!("{folder}{name}")));
    }
    Ok(names)
}

fn differing(top: &Path, folders: &[String]) -> Result<BTreeSet<String>> {
    let mut names = listed(top, folders, &["ls-files", "-z", "--modified", "--deleted"])?;
    names.extend(listed(
        top,
        folders,
        &["diff", "--cached", "--name-only", "-z", "--no-renames"],
    )?);
    Ok(names.into_iter().collect())
}

fn hidden_from_git(top: &Path, folders: &[String]) -> Vec<String> {
    let mut hidden = Vec::new();
    for folder in folders {
        let lines = listed_in(top, folder, &["ls-files", "-z", "-v"]).unwrap_or_default();
        let names = lines
            .iter()
            .filter(|line| line.starts_with(|tag: char| tag == 'S' || tag.is_ascii_lowercase()))
            .filter_map(|line| Some(format!("{folder}{}", line.get(2..)?)))
            .filter(|name| top.join(name).symlink_metadata().is_ok());
        hidden.extend(names);
    }
    hidden
}

fn own_settings(top: &Path, folders: &[String]) -> Vec<String> {
    let ignored = [
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
    ];
    let mut names = listed(top, folders, &ignored).unwrap_or_default();
    names.retain(|name| {
        let file = name.rsplit('/').next().unwrap_or_default();
        file.split('.').skip(1).any(|part| part == "local") || file.starts_with(".env")
    });
    names
}

fn prune(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut names: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    names.sort_unstable();
    let too_many = (names.len() + 1).saturating_sub(MOST_COPIES);
    for old in names.iter().take(too_many) {
        drop(std::fs::remove_dir_all(old));
    }
}

impl Kept {
    fn new(top: &Path, name: String) -> Option<Self> {
        let path = top.join(&name);
        let found = path.symlink_metadata().ok();
        if found.as_ref().is_some_and(Metadata::is_dir) {
            return None;
        }
        Some(Self {
            name,
            copied: None,
            is_a_file: found.is_some_and(|found| found.is_file()),
            link: path.read_link().ok(),
            stamp: stamp(&path),
        })
    }

    fn is_touched(&self, top: &Path) -> bool {
        let path = top.join(&self.name);
        let now = stamp(&path);
        let shape = |stamp: Option<Stamp>| stamp.map(|(size, _, mode)| (size, mode));
        now != self.stamp
            && !(shape(now) == shape(self.stamp)
                && self.copied.is_some()
                && hash(&path) == self.copied)
    }

    fn before(&self, folder: &Path) -> String {
        let copy = place_of(folder, &self.name);
        match (&self.copied, &self.link) {
            (Some(copied), _) if hash(&copy).as_ref() == Some(copied) => {
                format!("as it was before: {}", copy.display())
            }
            (Some(_), _) => "its copy is gone or changed, too".to_owned(),
            (None, Some(link)) => format!("it was a link to {}", link.display()),
            (None, None) if self.is_a_file => "no copy of it was kept".to_owned(),
            (None, None) => "it was deleted before".to_owned(),
        }
    }
}

fn place_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.kept"))
}

fn copy(top: &Path, folder: &Path, kept: &mut [Kept], changed: usize) {
    let size = |one: &Kept| one.stamp.map_or(0, |(size, ..)| size);
    let mut wanted: Vec<&mut Kept> = kept
        .iter_mut()
        .take(changed + MOST_NEW_FILES)
        .filter(|one| one.is_a_file)
        .collect();
    wanted.sort_by_key(|one| size(one));
    let mut left = MOST_BYTES;
    for one in wanted {
        if size(one) > left {
            return;
        }
        let (source, copy) = (top.join(&one.name), place_of(folder, &one.name));
        let is_written = copy
            .parent()
            .is_some_and(|parent| std::fs::create_dir_all(parent).is_ok())
            && rasp_write::once_let_go(&source, || std::fs::copy(&source, &copy)).is_ok();
        one.copied = is_written.then(|| hash(&copy)).flatten();
        left -= size(one);
    }
}

fn quoted(text: &str) -> String {
    let is_plain =
        |c: char| c.is_alphanumeric() || "/._-+@:".contains(c) || cfg!(windows) && c == '\\';
    if text.chars().all(is_plain) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn named(names: &[&str]) -> String {
    let shown = names.iter().take(MOST_NAMED).copied();
    let text = Vec::from_iter(shown).join(", ");
    let text = crate::style::visible(&text);
    match names.len().saturating_sub(MOST_NAMED) {
        0 => text.into_owned(),
        more => format!("{text} and {more} more"),
    }
}

impl Work {
    fn keep(root: &Path) -> Option<Self> {
        let top = git::toplevel(root).ok()?;
        let (folders, unreadable) = repositories(&top);
        let heads = folders
            .iter()
            .filter_map(|folder| Some((folder.clone(), head_of(&top, folder)?)))
            .collect();
        let changed = differing(&top, &folders).ok()?;
        let others = ["ls-files", "-z", "--others", "--exclude-standard"];
        let mut new = own_settings(&top, &folders);
        new.extend(listed(&top, &folders, &others).ok()?);
        let cache = git::git_path(&top, COPIES).ok()?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let folder = cache.join(format!("{:015}-{:016x}", now.as_millis(), random()));
        std::fs::create_dir_all(&cache).ok()?;
        prune(&cache);
        let is_new = |name: &String| !changed.contains(name);
        let hidden = hidden_from_git(&top, &folders);
        let new = hidden.into_iter().chain(new).filter(is_new);
        let mut kept: Vec<Kept> = changed
            .iter()
            .cloned()
            .chain(new)
            .filter_map(|name| Kept::new(&top, name))
            .collect();
        copy(&top, &folder, &mut kept, changed.len());
        Some(Self {
            top,
            folders,
            unreadable,
            heads,
            folder,
            kept,
            changed,
        })
    }

    fn name_what_is_not_kept(&self, out: &mut dyn Write) -> Result<()> {
        for folder in &self.unreadable {
            writeln!(
                out,
                "note: git cannot read {}, so rasp keeps no copies of your files there",
                crate::style::visible(folder)
            )?;
        }
        let is_missing = |one: &&Kept| one.is_a_file && one.copied.is_none();
        let missing: Vec<&str> = self
            .kept
            .iter()
            .filter(is_missing)
            .map(|one| one.name.as_str())
            .collect();
        if !missing.is_empty() {
            writeln!(
                out,
                "note: rasp keeps copies of up to 64 MB and {MOST_NEW_FILES} new files, and none of {}; commit or save them if a task may change them",
                named(&missing)
            )?;
        }
        Ok(())
    }

    fn way_back(&self, name: &str, here: &Path) -> String {
        let is_a_folder = self.top.join(name).is_dir();
        let verb = if is_a_folder {
            "submodule update"
        } else {
            "restore --staged --worktree"
        };
        let is_around = |folder: &&String| name.starts_with(folder.as_str());
        let around = self.folders.iter().filter(is_around);
        let folder = around
            .max_by_key(|one| one.len())
            .map_or("", String::as_str);
        let inside = name.strip_prefix(folder).unwrap_or(name);
        let inside = if inside.starts_with(['-', ':']) {
            quoted(&format!("./{inside}"))
        } else {
            quoted(inside)
        };
        let place = self.top.join(folder.trim_end_matches('/'));
        if git::real(&place) == here {
            format!("git {verb} {inside}")
        } else {
            format!(
                "git -C {} {verb} {inside}",
                quoted(&place.to_string_lossy())
            )
        }
    }

    fn compare(self, out: &mut dyn Write) -> Result<()> {
        let (mut touched, same): (Vec<&Kept>, Vec<&Kept>) =
            self.kept.iter().partition(|one| one.is_touched(&self.top));
        touched.sort_by_key(|one| one.copied.is_some());
        for kept in same.iter().filter(|kept| kept.copied.is_some()) {
            drop(std::fs::remove_file(place_of(&self.folder, &kept.name)));
        }
        let has_copies = touched.iter().any(|kept| kept.copied.is_some());
        if !has_copies {
            drop(std::fs::remove_dir_all(&self.folder));
        }
        let known: BTreeSet<&str> = self.kept.iter().map(|kept| kept.name.as_str()).collect();
        let committed: Vec<String> = differing(&self.top, &self.folders)
            .unwrap_or_default()
            .into_iter()
            .filter(|name| !self.changed.contains(name) && !known.contains(name.as_str()))
            .filter(|name| {
                let is_it = |folder: &str| folder.strip_suffix('/') == Some(name);
                !self.heads.iter().any(|(folder, _)| is_it(folder))
            })
            .collect();
        let moved: Vec<&(String, String)> = self
            .heads
            .iter()
            .filter(|(folder, head)| head_of(&self.top, folder).as_ref() != Some(head))
            .collect();
        let changed = touched.len() + committed.len() + moved.len();
        if changed == 0 {
            return Ok(());
        }
        writeln!(
            out,
            "note: {} of your project changed while the tasks ran",
            plural(changed, "file")
        )?;
        for (folder, head) in &moved {
            if folder.is_empty() {
                writeln!(out, "  the checked out commit (it was {head})")?;
            } else {
                writeln!(out, "  {folder} (a submodule that was at commit {head})")?;
            }
        }
        for kept in touched.iter().take(MOST_NAMED) {
            let before = kept.before(&self.folder);
            let line = format!("  {} ({before})", kept.name);
            writeln!(out, "{}", crate::style::visible(&line))?;
        }
        let here = std::env::current_dir().map_or_else(|_| self.top.clone(), |dir| git::real(&dir));
        for name in committed.iter().take(MOST_NAMED) {
            let back = self.way_back(name, &here);
            let line = format!("  {name} (it was as committed; `{back}` brings it back)");
            writeln!(out, "{}", crate::style::visible(&line))?;
        }
        let shown = touched.len().min(MOST_NAMED) + committed.len().min(MOST_NAMED);
        let more = touched.len() + committed.len() - shown;
        if more > 0 {
            writeln!(out, "  and {more} more")?;
        }
        Ok(())
    }
}
