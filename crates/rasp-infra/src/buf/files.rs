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

    fn elsewhere(&self, _import: &str) -> Option<String> {
        None
    }
}

type Visible = Arc<dyn Fn(&str, bool) -> bool + Send + Sync>;
type Elsewhere = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

#[derive(Clone)]
pub struct Disk {
    root: PathBuf,
    real: PathBuf,
    visible: Option<Visible>,
    elsewhere: Option<Elsewhere>,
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
}

impl Disk {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            real: fs::canonicalize(&root).unwrap_or_else(|_| root.clone()),
            root,
            visible: None,
            elsewhere: None,
        }
    }

    #[must_use]
    pub fn showing(self, visible: impl Fn(&str, bool) -> bool + Send + Sync + 'static) -> Self {
        Self {
            visible: Some(Arc::new(visible)),
            ..self
        }
    }

    #[must_use]
    pub fn borrowing(
        self,
        elsewhere: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            elsewhere: Some(Arc::new(elsewhere)),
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

    fn elsewhere(&self, import: &str) -> Option<String> {
        self.elsewhere.as_ref()?(import)
    }
}

impl Memory {
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<Vec<u8>>) {
        self.files.insert(path.into(), text.into());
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
        Ok(self.files.get(path).cloned())
    }

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>> {
        let prefix = if dir == ROOT {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut output = Vec::new();
        let mut from = Bound::Excluded(prefix.clone());
        loop {
            let after = (from.as_ref().map(String::as_str), Bound::Unbounded);
            let next = self.files.range::<str, _>(after).next();
            let Some(rest) = next.and_then(|(path, _)| path.strip_prefix(&prefix)) else {
                break;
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
            output.push(Entry {
                name: name.to_owned(),
                is_dir,
                is_link: false,
            });
        }
        output.sort();
        Ok(output)
    }
}
