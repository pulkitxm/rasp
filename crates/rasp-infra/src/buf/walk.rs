/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::{BTreeMap, HashSet};

use super::Notice;
use super::files::{Entry, Files};
use super::path::{ROOT, extension, join, parent, relative};
use crate::limit;

const MAX_DIRS: usize = 200_000;
const SKIPPED: [&str; 2] = [".git", "node_modules"];

struct Folder {
    path: String,
    real: String,
    linked: bool,
}

pub(super) struct Found {
    pub(super) path: String,
    pub(super) real: String,
    pub(super) linked: bool,
    pub(super) entry: Entry,
}

pub(super) struct Walk<'f, F> {
    files: &'f F,
    base: String,
    seen: HashSet<String>,
    waiting: Vec<Folder>,
    links: BTreeMap<String, Folder>,
    left: usize,
    pub(super) partial: bool,
    pub(super) notices: Vec<Notice>,
}

fn with_parents(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| {
        (parent(path) != ROOT).then(|| parent(path))
    })
}

fn is_hidden(files: &impl Files, path: &str, is_dir: bool) -> bool {
    path != ROOT
        && !path.starts_with('/')
        && with_parents(path)
            .enumerate()
            .any(|(up, path)| !files.is_visible(path, is_dir || up > 0))
}

impl<'f, F: Files> Walk<'f, F> {
    pub(super) fn new(files: &'f F) -> Self {
        Self {
            files,
            base: ROOT.to_owned(),
            seen: HashSet::new(),
            waiting: Vec::new(),
            links: BTreeMap::new(),
            left: MAX_DIRS,
            partial: false,
            notices: Vec::new(),
        }
    }

    fn tell(&mut self, path: &str, message: String) {
        self.partial = true;
        self.notices.push(Notice {
            path: path.to_owned(),
            message,
        });
    }

    pub(super) fn start(&mut self, path: &str) {
        if is_hidden(self.files, path, true) {
            self.partial = true;
            return;
        }
        let real = self.files.real(path).unwrap_or_else(|_| path.to_owned());
        self.base.clone_from(&real);
        self.waiting.push(Folder {
            path: path.to_owned(),
            real,
            linked: false,
        });
    }

    fn follow(&self, path: &str, is_dir: bool) -> Option<String> {
        let real = self.files.real(path).ok()?;
        let inside = relative(&self.base, &real).unwrap_or(&real);
        let skipped = inside.split('/').any(|part| SKIPPED.contains(&part));
        let is_other = !is_dir && extension(&real) != ".proto";
        (!skipped && (is_other || !is_hidden(self.files, &real, is_dir))).then_some(real)
    }

    pub(super) fn enter(&mut self, found: Found) {
        let Found {
            path,
            real,
            linked,
            entry,
        } = found;
        if SKIPPED.contains(&entry.name.as_str()) {
            return;
        }
        let folder = Folder { path, real, linked };
        if entry.is_link {
            self.links.insert(folder.path.clone(), folder);
        } else {
            self.waiting.push(folder);
        }
    }

    pub(super) fn next(&mut self) -> Option<(String, Vec<Found>)> {
        loop {
            let next = self.waiting.pop();
            let folder = next.or_else(|| self.links.pop_first().map(|(_, folder)| folder))?;
            if limit::look() {
                return None;
            }
            if !self.seen.insert(folder.real.clone()) {
                continue;
            }
            if self.left == 0 {
                let message = "The other folders were not searched, because there are too many.";
                self.tell(&folder.path, message.to_owned());
                return None;
            }
            self.left -= 1;
            match self.files.list(&folder.path) {
                Ok(entries) => {
                    let found = self.entries(&folder, entries);
                    return Some((folder.path, found));
                }
                Err(error) => {
                    self.tell(
                        &folder.path,
                        format!("This folder was not searched: {error}."),
                    );
                }
            }
        }
    }

    fn entries(&mut self, folder: &Folder, entries: Vec<Entry>) -> Vec<Found> {
        let mut output = Vec::with_capacity(entries.len());
        for entry in entries {
            let path = join(&folder.path, &entry.name);
            let real = if !self.files.is_visible(&path, entry.is_dir) {
                None
            } else if entry.is_link {
                self.follow(&path, entry.is_dir)
            } else {
                Some(join(&folder.real, &entry.name))
            };
            let Some(real) = real else {
                self.partial = true;
                continue;
            };
            output.push(Found {
                path,
                real,
                linked: folder.linked || entry.is_link,
                entry,
            });
        }
        output
    }
}
