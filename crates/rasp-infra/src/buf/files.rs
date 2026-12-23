/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::ops::Bound;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::path::{ROOT, join};

const AFTER_SLASH: &str = "0";
const MAX_LINKS: usize = 40;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub is_link: bool,
}

pub trait Files: Sync {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>>;

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>>;

    fn real(&self, path: &str) -> io::Result<String> {
        Ok(path.to_owned())
    }

    fn is_visible(&self, _path: &str, _is_dir: bool) -> bool {
        true
    }
}

type Visible = Arc<dyn Fn(&str, bool) -> bool + Send + Sync>;

#[derive(Clone)]
pub struct Disk {
    root: PathBuf,
    real: PathBuf,
    visible: Option<Visible>,
}

impl fmt::Debug for Disk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut output = formatter.debug_struct("Disk");
        output.field("root", &self.root).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Memory {
    files: BTreeMap<String, Vec<u8>>,
    links: BTreeMap<String, String>,
}

impl Disk {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            real: fs::canonicalize(&root).unwrap_or_else(|_| root.clone()),
            root,
            visible: None,
        }
    }

    #[must_use]
    pub fn showing(self, visible: impl Fn(&str, bool) -> bool + Send + Sync + 'static) -> Self {
        Self {
            visible: Some(Arc::new(visible)),
            ..self
        }
    }

    fn name(&self, real: &Path) -> String {
        let Ok(inside) = real.strip_prefix(&self.real) else {
            return real.to_string_lossy().into_owned();
        };
        let parts = inside.components().filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        });
        let name = parts.collect::<Vec<_>>().join("/");
        if name.is_empty() {
            ROOT.to_owned()
        } else {
            name
        }
    }
}

fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::IsADirectory
    )
}

impl Files for Disk {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        let path = self.root.join(path);
        let found = match fs::metadata(&path) {
            Ok(found) => found,
            Err(error) if is_absent(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        if !found.is_file() {
            return Ok(None);
        }
        if found.len() > MAX_FILE_BYTES {
            return Err(io::Error::new(
                ErrorKind::FileTooLarge,
                "the file is too large",
            ));
        }
        fs::read(path).map(Some)
    }

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>> {
        let entries = match fs::read_dir(self.root.join(dir)) {
            Ok(entries) => entries,
            Err(error) if is_absent(&error) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut output = Vec::new();
        for entry in entries {
            let entry = entry?;
            let mut kind = entry.file_type()?;
            let is_link = kind.is_symlink();
            if is_link {
                let Ok(found) = fs::metadata(entry.path()) else {
                    continue;
                };
                kind = found.file_type();
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if kind.is_dir() || kind.is_file() {
                output.push(Entry {
                    name,
                    is_dir: kind.is_dir(),
                    is_link,
                });
            }
        }
        output.sort();
        Ok(output)
    }

    fn real(&self, path: &str) -> io::Result<String> {
        let real = fs::canonicalize(self.root.join(path))?;
        if self.real.starts_with(&real) && self.real != real {
            return Err(io::Error::other(
                "the link leads to a folder around the root",
            ));
        }
        Ok(self.name(&real))
    }

    fn is_visible(&self, path: &str, is_dir: bool) -> bool {
        path == ROOT
            || self
                .visible
                .as_ref()
                .is_none_or(|visible| visible(path, is_dir))
    }
}

impl Memory {
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<Vec<u8>>) {
        self.files.insert(path.into(), text.into());
    }

    pub fn link(&mut self, path: impl Into<String>, target: impl Into<String>) {
        self.links.insert(path.into(), target.into());
    }

    fn resolve(&self, path: &str) -> Option<String> {
        if self.links.is_empty() {
            return Some(path.to_owned());
        }
        let mut waiting: Vec<&str> = path.split('/').rev().collect();
        let (mut real, mut followed) = (String::new(), 0);
        while let Some(part) = waiting.pop() {
            match part {
                "" | "." => continue,
                ".." => {
                    let end = real.rfind('/').unwrap_or_default();
                    if real.is_empty() {
                        return None;
                    }
                    real.truncate(end);
                    continue;
                }
                _ => {}
            }
            let above = real.len();
            if above > 0 {
                real.push('/');
            }
            real.push_str(part);
            if let Some(target) = self.links.get(&real) {
                followed += 1;
                if followed > MAX_LINKS || target.starts_with('/') {
                    return None;
                }
                real.truncate(above);
                waiting.extend(target.split('/').rev());
            }
        }
        Some(if real.is_empty() {
            ROOT.to_owned()
        } else {
            real
        })
    }

    fn is_dir(&self, path: &str) -> bool {
        let first = format!("{path}/");
        let below = |found: &String| found.starts_with(&first);
        let files = self.files.range(first.clone()..).next();
        let links = self.links.range(first.clone()..).next();
        path == ROOT
            || files.is_some_and(|(path, _)| below(path))
            || links.is_some_and(|(path, _)| below(path))
    }

    fn entry(&self, dir: &str, name: &str, is_dir: bool) -> Option<Entry> {
        let path = join(dir, name);
        let is_link = !is_dir && self.links.contains_key(&path);
        let is_dir = if is_link {
            let real = self.resolve(&path)?;
            let is_dir = self.is_dir(&real);
            (is_dir || self.files.contains_key(&real)).then_some(is_dir)?
        } else {
            is_dir
        };
        Some(Entry {
            name: name.to_owned(),
            is_dir,
            is_link,
        })
    }
}

fn children<T>(all: &BTreeMap<String, T>, dir: &str) -> BTreeMap<String, bool> {
    let prefix = if dir == ROOT {
        String::new()
    } else {
        format!("{dir}/")
    };
    let mut output = BTreeMap::new();
    let mut from = Bound::Excluded(prefix.clone());
    loop {
        let after = (from.as_ref().map(String::as_str), Bound::Unbounded);
        let next = all.range::<str, _>(after).next();
        let Some(rest) = next.and_then(|(path, _)| path.strip_prefix(&prefix)) else {
            return output;
        };
        let (name, is_dir) = match rest.split_once('/') {
            Some((name, _)) => (name, true),
            None => (rest, false),
        };
        let path = join(dir, name);
        from = if is_dir {
            Bound::Included(path + AFTER_SLASH)
        } else {
            Bound::Excluded(path)
        };
        output.insert(name.to_owned(), is_dir);
    }
}

impl<P: Into<String>, T: Into<Vec<u8>>> FromIterator<(P, T)> for Memory {
    fn from_iter<I: IntoIterator<Item = (P, T)>>(files: I) -> Self {
        let mut memory = Self::default();
        for (path, text) in files {
            memory.add(path, text);
        }
        memory
    }
}

impl Files for Memory {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        let real = self.resolve(path);
        Ok(real.and_then(|real| self.files.get(&real).cloned()))
    }

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>> {
        let Some(dir) = self.resolve(dir) else {
            return Ok(Vec::new());
        };
        let mut names = children(&self.links, &dir);
        names.append(&mut children(&self.files, &dir));
        let entries = names.into_iter();
        Ok(entries
            .filter_map(|(name, is_dir)| self.entry(&dir, &name, is_dir))
            .collect())
    }

    fn real(&self, path: &str) -> io::Result<String> {
        self.resolve(path)
            .ok_or_else(|| io::Error::from(ErrorKind::NotFound))
    }
}
