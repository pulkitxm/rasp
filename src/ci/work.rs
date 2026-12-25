use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};

use crate::hooks::git;
use crate::pipeline;
use crate::style::plural;

const FOLDER: &str = "ci-work";
const MOST_BYTES: u64 = 64 * 1024 * 1024;
const MOST_COPIES: usize = 10;
const MOST_NEW_FILES: usize = 2000;
const MOST_NAMED: usize = 10;
const MOST_REPOSITORIES: usize = 100;

#[derive(Debug)]
struct Kept {
    name: String,
    is_copied: bool,
    link: Option<PathBuf>,
    stamp: Option<(u64, SystemTime)>,
}

#[derive(Debug)]
struct Work {
    top: PathBuf,
    folders: Vec<String>,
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
                Some(work) => work.name_the_unreadable(out)?,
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
        "note: rasp cannot keep copies of your files here (git finds no repository it can read, or the cache folder cannot be written), so commit or save your work before imported tasks run"
    )?)
}

fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let found = path.symlink_metadata().ok()?;
    Some((found.len(), found.modified().ok()?))
}

fn repositories(top: &Path) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut next = 0;
    while let Some(folder) = found
        .get(next)
        .filter(|_| next < MOST_REPOSITORIES)
        .cloned()
    {
        next += 1;
        let entries = listed_in(top, &folder, &["ls-files", "-z", "--stage"]);
        for entry in entries.unwrap_or_default() {
            let path = entry
                .strip_prefix("160000 ")
                .and_then(|entry| entry.split_once('\t'));
            let inside = path.map(|(_, path)| format!("{folder}{path}/"));
            found.extend(inside.filter(|inside| top.join(inside).join(".git").exists()));
        }
    }
    found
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

fn is_same(one: &Path, other: &Path) -> bool {
    match (one.read_link(), other.read_link()) {
        (Ok(one), Ok(other)) => one == other,
        (Err(_), Err(_)) => {
            matches!((std::fs::read(one), std::fs::read(other)), (Ok(one), Ok(other)) if one == other)
        }
        _ => false,
    }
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

impl Work {
    fn keep(root: &Path) -> Option<Self> {
        let top = git::toplevel(root).ok()?;
        let folders = repositories(&top);
        let changed = differing(&top, &folders).ok()?;
        let others = ["ls-files", "-z", "--others", "--exclude-standard"];
        let new = listed(&top, &folders, &others).ok()?;
        let cache = pipeline::prepared_cache(root).ok()?.join(FOLDER);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let folder = cache.join(format!("{:015}-{}", now.as_millis(), std::process::id()));
        std::fs::create_dir_all(&cache).ok()?;
        prune(&cache);
        let is_new = |name: &String| !changed.contains(name);
        let hidden = hidden_from_git(&top, &folders);
        let new = hidden.into_iter().chain(new).filter(is_new);
        let mut left = MOST_BYTES;
        let kept = changed
            .iter()
            .cloned()
            .chain(new)
            .enumerate()
            .filter_map(|(position, name)| {
                let path = top.join(&name);
                let found = path.symlink_metadata().ok()?;
                if found.is_dir() {
                    return None;
                }
                let stamp = stamp(&path);
                let is_wanted = position < changed.len() + MOST_NEW_FILES;
                let is_copied = is_wanted && found.is_file() && found.len() <= left && {
                    let copy = folder.join(&name);
                    copy.parent()
                        .is_some_and(|parent| std::fs::create_dir_all(parent).is_ok())
                        && std::fs::copy(&path, &copy).is_ok()
                };
                if is_copied {
                    left = left.saturating_sub(found.len());
                }
                Some(Kept {
                    name,
                    is_copied,
                    link: path.read_link().ok(),
                    stamp,
                })
            })
            .collect();
        Some(Self {
            top,
            folders,
            folder,
            kept,
            changed,
        })
    }

    fn name_the_unreadable(&self, out: &mut dyn Write) -> Result<()> {
        let is_readable =
            |folder: &String| listed_in(&self.top, folder, &["rev-parse", "HEAD"]).is_ok();
        for folder in self
            .folders
            .iter()
            .skip(1)
            .filter(|name| !is_readable(name))
        {
            writeln!(
                out,
                "note: git cannot read {folder}, so rasp keeps no copies of your files there"
            )?;
        }
        Ok(())
    }

    fn compare(self, out: &mut dyn Write) -> Result<()> {
        let is_other = |kept: &&Kept| {
            let path = self.top.join(&kept.name);
            if kept.is_copied {
                stamp(&path) != kept.stamp && !is_same(&path, &self.folder.join(&kept.name))
            } else {
                stamp(&path) != kept.stamp
            }
        };
        let (touched, same): (Vec<&Kept>, Vec<&Kept>) = self.kept.iter().partition(is_other);
        for kept in same.iter().filter(|kept| kept.is_copied) {
            drop(std::fs::remove_file(self.folder.join(&kept.name)));
        }
        let has_copies = touched.iter().any(|kept| kept.is_copied);
        if !has_copies {
            drop(std::fs::remove_dir_all(&self.folder));
        }
        let known: BTreeSet<&str> = self.kept.iter().map(|kept| kept.name.as_str()).collect();
        let committed: Vec<String> = differing(&self.top, &self.folders)
            .unwrap_or_default()
            .into_iter()
            .filter(|name| !self.changed.contains(name) && !known.contains(name.as_str()))
            .collect();
        if touched.is_empty() && committed.is_empty() {
            return Ok(());
        }
        writeln!(
            out,
            "note: {} of your project changed while the tasks ran",
            plural(touched.len() + committed.len(), "file")
        )?;
        for kept in touched.iter().take(MOST_NAMED) {
            let before = if kept.is_copied {
                format!(
                    "as it was before: {}",
                    self.folder.join(&kept.name).display()
                )
            } else if let Some(link) = &kept.link {
                format!("it was a link to {}", link.display())
            } else {
                "no copy of it was kept".to_owned()
            };
            writeln!(out, "  {} ({before})", kept.name)?;
        }
        for name in committed.iter().take(MOST_NAMED) {
            let is_a_submodule = self
                .folders
                .iter()
                .any(|folder| folder.strip_suffix('/') == Some(name));
            let back = if is_a_submodule {
                "git submodule update"
            } else {
                "git restore --staged --worktree"
            };
            writeln!(
                out,
                "  {name} (it was as committed; `{back}` brings it back)"
            )?;
        }
        let shown = touched.len().min(MOST_NAMED) + committed.len().min(MOST_NAMED);
        let more = touched.len() + committed.len() - shown;
        if more > 0 {
            writeln!(out, "  and {more} more")?;
        }
        Ok(())
    }
}
