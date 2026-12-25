/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::sync::OnceLock;

use super::compile::import_key;
use super::files::Files;
use super::guess::{Elsewhere, Guess};
use super::lines::{Lines, Range};
use super::unit::Unit;
use super::wkt;
use super::workspace::{Hidden, Workspace, is_searched, read_hidden};
use crate::limit;
use crate::proto::Span;
use crate::proto::tree::File;

const DESCRIPTOR: &str = "google/protobuf/descriptor.proto";

pub(super) struct Slot {
    pub(super) path: String,
    pub(super) external: String,
    pub(super) is_hidden: bool,
    pub(super) is_borrowed: bool,
    real: String,
    is_target: bool,
    known: Option<&'static str>,
    text: OnceLock<String>,
}

impl Slot {
    fn parse(&self, files: &impl Files) -> Result<Parsed<'_>, String> {
        let mut broken = None;
        let text = self.known.unwrap_or_else(|| {
            self.text.get_or_init(|| {
                decoded(files.read(&self.external)).unwrap_or_else(|error| {
                    broken = Some(error);
                    String::new()
                })
            })
        });
        let file = match crate::proto::parse(text) {
            Ok(file) => file,
            Err(error) => {
                let range = Range {
                    start_line: error.line,
                    start_column: error.column,
                    end_line: error.line,
                    end_column: error.column,
                };
                broken = Some((range, error.message));
                crate::proto::parse("").map_err(|error| error.to_string())?
            }
        };
        Ok(Parsed {
            slot: self,
            file,
            broken,
        })
    }
}

#[derive(Default)]
pub(super) struct Extra {
    slot: OnceCell<Slot>,
    next: OnceCell<Box<Self>>,
}

impl Drop for Extra {
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(mut extra) = next {
            next = extra.next.take();
        }
    }
}

pub(super) struct Parsed<'s> {
    pub(super) slot: &'s Slot,
    pub(super) file: File<'s>,
    pub(super) broken: Option<(Range, String)>,
}

pub(super) struct Loader<'s, F> {
    files: &'s F,
    workspace: &'s Workspace,
    index: HashMap<String, &'s Slot>,
    reals: HashMap<&'s str, &'s Slot>,
    extra: &'s Extra,
    missing: HashSet<String>,
    guess: Option<&'s Guess<'s>>,
    pub(super) borrowed: BTreeMap<String, String>,
    pub(super) several: BTreeMap<String, Vec<String>>,
    pub(super) known: HashMap<String, usize>,
    pub(super) parsed: Vec<Parsed<'s>>,
}

pub(super) fn slots(workspace: &Workspace) -> Vec<Slot> {
    let mut slots: Vec<Slot> = workspace
        .files
        .iter()
        .map(|(path, found)| Slot {
            path: path.clone(),
            external: found.external.clone(),
            is_hidden: false,
            is_borrowed: false,
            real: found.real.clone(),
            is_target: workspace.targets.contains(&found.module),
            known: None,
            text: OnceLock::new(),
        })
        .collect();
    for (path, text) in wkt::FILES {
        if !workspace.files.contains_key(*path) {
            slots.push(Slot {
                path: (*path).to_owned(),
                external: (*path).to_owned(),
                is_hidden: true,
                is_borrowed: false,
                real: String::new(),
                is_target: false,
                known: Some(text),
                text: OnceLock::new(),
            });
        }
    }
    slots
}

fn decoded(bytes: io::Result<Option<Vec<u8>>>) -> Result<String, (Range, String)> {
    let bytes = match bytes {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Err((Range::FILE, "the file is not there any more".to_owned())),
        Err(error) => return Err((Range::FILE, format!("the file cannot be read: {error}"))),
    };
    String::from_utf8(bytes).map_err(|error| {
        let end = error.utf8_error().valid_up_to();
        let text = error.as_bytes().get(..end).unwrap_or_default();
        let text = String::from_utf8_lossy(text);
        let range = Lines::new(&text).byte_range(Span::at(end));
        let message = "input appears to be encoded with UTF-8, but found invalid byte";
        (range, message.to_owned())
    })
}

impl<'s, F: Files> Loader<'s, F> {
    pub(super) fn new(
        files: &'s F,
        workspace: &'s Workspace,
        slots: &'s [Slot],
        extra: &'s Extra,
        guess: Option<&'s Guess<'s>>,
    ) -> Self {
        let named = |slot: &'s Slot| (slot.path.clone(), slot);
        let real = |slot: &'s Slot| (slot.real.as_str(), slot);
        Self {
            files,
            workspace,
            index: slots.iter().map(named).collect(),
            reals: slots
                .iter()
                .filter(|slot| slot.known.is_none())
                .map(real)
                .collect(),
            extra,
            missing: HashSet::new(),
            guess,
            borrowed: BTreeMap::new(),
            several: BTreeMap::new(),
            known: HashMap::new(),
            parsed: Vec::new(),
        }
    }

    fn find(&mut self, path: &str) -> Option<&'s Slot> {
        if let Some(slot) = self.index.get(path) {
            return Some(slot);
        }
        if self.missing.contains(path) {
            return None;
        }
        let hidden = self.workspace.hidden(self.files, path);
        let Some(hidden) = hidden.or_else(|| self.elsewhere(path)) else {
            self.missing.insert(path.to_owned());
            return None;
        };
        let slot = match self.reals.get(hidden.real.as_str()) {
            Some(slot) => *slot,
            None => self.add(path, hidden),
        };
        self.index.insert(path.to_owned(), slot);
        Some(slot)
    }

    fn elsewhere(&mut self, path: &str) -> Option<Hidden> {
        let guess = self.guess.filter(|_| is_searched(path))?;
        match guess.find(self.files, path) {
            Elsewhere::One(external) => {
                let hidden = read_hidden(self.files, external.clone())?;
                self.borrowed.insert(path.to_owned(), external);
                Some(hidden)
            }
            Elsewhere::Several(found) => {
                self.several.insert(path.to_owned(), found);
                None
            }
            Elsewhere::Nowhere => None,
        }
    }

    fn add(&mut self, path: &str, hidden: Hidden) -> &'s Slot {
        let Hidden {
            external,
            real,
            bytes,
        } = hidden;
        let text = OnceLock::new();
        if let Ok(decoded) = decoded(bytes.map(Some)) {
            text.get_or_init(|| decoded);
        }
        let slot = self.extra.slot.get_or_init(|| Slot {
            path: path.to_owned(),
            external,
            is_hidden: true,
            is_borrowed: self.borrowed.contains_key(path),
            real,
            is_target: false,
            known: None,
            text,
        });
        self.extra = self.extra.next.get_or_init(Box::default);
        self.reals.insert(&slot.real, slot);
        slot
    }

    fn wanted(&mut self, path: &str, waiting: &mut Vec<&'s Slot>) {
        if self.known.contains_key(path) || limit::look() {
            return;
        }
        let Some(slot) = self.find(path) else {
            return;
        };
        let next = self.parsed.len() + waiting.len();
        let at = *self.known.entry(slot.path.clone()).or_insert(next);
        if at == next {
            waiting.push(slot);
        }
        self.known.insert(path.to_owned(), at);
    }

    fn load(&mut self, waiting: &[&'s Slot]) -> Result<(), String> {
        let files = self.files;
        let parsed = limit::spread(
            waiting.len().saturating_mul(limit::BYTES_PER_FILE),
            waiting,
            |slot| &slot.external,
            |_, slot| slot.parse(files),
        );
        for parsed in parsed {
            self.parsed.push(parsed?);
        }
        Ok(())
    }

    pub(super) fn all(&mut self, slots: &'s [Slot]) -> Result<(), String> {
        let mut waiting = Vec::new();
        for slot in slots.iter().filter(|slot| slot.is_target) {
            self.wanted(&slot.path, &mut waiting);
        }
        self.wanted(DESCRIPTOR, &mut waiting);
        let mut next = 0;
        while !waiting.is_empty() {
            self.load(&waiting)?;
            waiting.clear();
            while let Some(parsed) = self.parsed.get(next) {
                next += 1;
                for path in Unit::import_paths(&parsed.file) {
                    self.wanted(&import_key(&path), &mut waiting);
                }
            }
        }
        Ok(())
    }
}
