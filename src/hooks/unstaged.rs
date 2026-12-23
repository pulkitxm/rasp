use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use super::git;

const ROUNDS: usize = 16;

type Known = BTreeMap<String, Vec<u8>>;

#[derive(Debug)]
struct Kept {
    file: String,
    at: Option<PathBuf>,
    staged: Option<Vec<u8>>,
}

#[derive(Debug)]
pub(crate) struct Unstaged {
    top: PathBuf,
    dir: PathBuf,
    kept: Vec<Kept>,
}

#[derive(Debug, Default)]
pub(crate) struct Back {
    pub(crate) apart: Vec<String>,
    pub(crate) others: Vec<String>,
}

pub(crate) fn dir(top: &Path) -> Result<PathBuf> {
    git::git_path(top, "rasp-unstaged")
}

pub(crate) fn set_aside(top: &Path, files: &[String]) -> Result<Unstaged> {
    let mut unstaged = Unstaged {
        top: top.to_owned(),
        dir: dir(top)?,
        kept: Vec::new(),
    };
    if let Err(error) = unstaged.swap(files) {
        let known = unstaged.known()?;
        let others = unstaged.move_back(&known)?;
        return Err(if others.is_empty() {
            error
        } else {
            error.context(format!("the other text of {}", others.join(", ")))
        });
    }
    Ok(unstaged)
}

impl Unstaged {
    fn swap(&mut self, files: &[String]) -> Result<()> {
        for file in files {
            let from = self.top.join(file);
            let at = self.dir.join(file);
            let there = from.symlink_metadata().is_ok();
            if there {
                move_file(&from, &at)?;
            }
            self.kept.push(Kept {
                file: file.clone(),
                at: there.then_some(at),
                staged: None,
            });
        }
        let mut args = vec!["checkout-index", "--"];
        args.extend(files.iter().map(String::as_str));
        drop(git::output(&self.top, &args)?);
        for kept in &mut self.kept {
            let path = self.top.join(&kept.file);
            if !path.is_symlink() {
                kept.staged = Some(read(&path)?);
            }
        }
        Ok(())
    }

    fn known(&self) -> Result<Known> {
        let mut known: Known = self
            .kept
            .iter()
            .filter_map(|kept| {
                let text = fs::read(self.top.join(&kept.file)).ok()?;
                Some((kept.file.clone(), text))
            })
            .collect();
        for file in git::paths(&self.top, &["diff", "--name-only", "-z"])? {
            drop(known.remove(&file));
        }
        Ok(known)
    }

    fn move_back(&self, known: &Known) -> Result<Vec<String>> {
        let mut others = Vec::new();
        for kept in &self.kept {
            let to = self.top.join(&kept.file);
            let mut is_back = false;
            for _ in 0..ROUNDS {
                if let Some(other) = kept.make_room(&self.top, known)? {
                    others.push(format!("{} is in {}", kept.file, other.display()));
                }
                is_back = kept.at.as_ref().map_or(Ok(true), |at| place(at, &to))?;
                if is_back {
                    break;
                }
            }
            if let Some(at) = kept.at.as_ref().filter(|_| !is_back) {
                bail!(
                    "{} is saved again and again, so your unstaged edits stay in {}; move them back and delete the folder",
                    kept.file,
                    at.display()
                );
            }
        }
        remove(fs::remove_dir_all(&self.dir), &self.dir)?;
        Ok(others)
    }

    pub(crate) fn put_back(mut self) -> Result<Back> {
        let top = self.top.clone();
        let known = if self.kept.iter().all(|kept| kept.untouched(&top)) {
            Known::new()
        } else {
            self.known()?
        };
        self.kept
            .retain(|kept| kept.untouched(&top) || kept.join(&top).is_err());
        let apart = self
            .kept
            .iter()
            .filter(|kept| !kept.untouched(&top))
            .map(|kept| kept.file.clone())
            .collect();
        let others = self.move_back(&known)?;
        Ok(Back { apart, others })
    }
}

impl Kept {
    fn untouched(&self, top: &Path) -> bool {
        let (Some(at), Some(staged)) = (&self.at, &self.staged) else {
            return true;
        };
        at.is_symlink() || fs::read(top.join(&self.file)).is_ok_and(|now| now == *staged)
    }

    fn make_room(&self, top: &Path, known: &Known) -> Result<Option<PathBuf>> {
        let to = top.join(&self.file);
        let folder = git::git_path(top, "rasp-kept")?;
        let mut number = 1;
        let other = loop {
            let other = folder.join(number.to_string()).join(&self.file);
            if other.symlink_metadata().is_err() {
                break other;
            }
            number += 1;
        };
        if to.symlink_metadata().is_err() {
            return Ok(None);
        }
        move_file(&to, &other)?;
        let is_known = other.is_symlink()
            || fs::read(&other).is_ok_and(|now| {
                [self.staged.as_ref(), known.get(&self.file)].contains(&Some(&now))
            });
        if !is_known {
            return Ok(Some(other));
        }
        remove(fs::remove_file(&other), &other)?;
        for parent in other.ancestors().skip(1) {
            if !parent.starts_with(&folder) || fs::remove_dir(parent).is_err() {
                break;
            }
        }
        Ok(None)
    }

    fn join(&self, top: &Path) -> Result<()> {
        let (Some(at), Some(staged)) = (&self.at, &self.staged) else {
            return Ok(());
        };
        let now = top.join(&self.file);
        let read = read(&now)?;
        let mut base = tempfile::NamedTempFile::new()?;
        base.write_all(staged)?;
        let merged = git::merge(top, [&now, base.path(), at])?;
        crate::write::update(&now, read, merged)?;
        fs::set_permissions(&now, at.metadata()?.permissions())?;
        Ok(())
    }
}

fn place(at: &Path, to: &Path) -> Result<bool> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    let mut from = tempfile::TempPath::try_from_path(at)?;
    from.disable_cleanup(true);
    match from.persist_noclobber(to) {
        Ok(()) => Ok(true),
        Err(refused) => {
            let mut from = refused.path;
            from.disable_cleanup(true);
            if refused.error.kind() == ErrorKind::AlreadyExists {
                return Ok(false);
            }
            move_file(at, to).map(|()| true)
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("cannot read {}", path.display()))
}

fn remove(removed: std::io::Result<()>, path: &Path) -> Result<()> {
    match removed {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot delete {}", path.display()))
        }
        _ => Ok(()),
    }
}

fn move_file(from: &Path, to: &Path) -> Result<()> {
    let moved = to
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| match fs::rename(from, to) {
            Err(error) if error.kind() == ErrorKind::CrossesDevices && !from.is_symlink() => {
                fs::copy(from, to).and_then(|_| fs::remove_file(from))
            }
            renamed => renamed,
        });
    if let Err(error) = moved {
        bail!(
            "cannot move {} to {}: {error}",
            from.display(),
            to.display()
        );
    }
    Ok(())
}
