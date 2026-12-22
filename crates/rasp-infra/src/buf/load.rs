/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cell::OnceCell;
use std::collections::HashMap;

use super::compile::import_key;
use super::files::Files;
use super::unit::Unit;
use super::workspace::Workspace;
use super::{Notice, wkt};
use crate::proto::tree::File;

const DESCRIPTOR: &str = "google/protobuf/descriptor.proto";

pub(super) struct Slot {
    pub(super) path: String,
    pub(super) external: String,
    is_target: bool,
    known: Option<&'static str>,
    text: OnceCell<String>,
}

pub(super) struct Parsed<'s> {
    pub(super) slot: &'s Slot,
    pub(super) file: File<'s>,
    pub(super) broken: bool,
}

pub(super) struct Loader<'s, F> {
    files: &'s F,
    slots: &'s [Slot],
    index: HashMap<&'s str, usize>,
    pub(super) known: HashMap<String, usize>,
    pub(super) parsed: Vec<Parsed<'s>>,
    pub(super) notices: Vec<Notice>,
}

pub(super) fn slots(workspace: &Workspace) -> Vec<Slot> {
    let mut slots: Vec<Slot> = workspace
        .files
        .iter()
        .map(|(path, found)| Slot {
            path: path.clone(),
            external: found.external.clone(),
            is_target: workspace.targets.contains(&found.module),
            known: None,
            text: OnceCell::new(),
        })
        .collect();
    for (path, text) in wkt::FILES {
        if !workspace.files.contains_key(*path) {
            slots.push(Slot {
                path: (*path).to_owned(),
                external: (*path).to_owned(),
                is_target: false,
                known: Some(text),
                text: OnceCell::new(),
            });
        }
    }
    slots
}

impl<'s, F: Files> Loader<'s, F> {
    pub(super) fn new(files: &'s F, slots: &'s [Slot], notices: Vec<Notice>) -> Self {
        let index = slots
            .iter()
            .enumerate()
            .map(|(at, slot)| (slot.path.as_str(), at))
            .collect();
        Self {
            files,
            slots,
            index,
            known: HashMap::new(),
            parsed: Vec::new(),
            notices,
        }
    }

    fn read(&self, slot: &Slot) -> Result<String, String> {
        match self.files.read(&slot.external) {
            Ok(Some(bytes)) => {
                String::from_utf8(bytes).map_err(|_| "it is not valid UTF-8".to_owned())
            }
            Ok(None) => Err("it is not there any more".to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn refuse(&mut self, slot: &Slot, reason: &str) {
        self.notices.push(Notice {
            path: slot.external.clone(),
            message: format!("This file was not checked: {reason}."),
        });
    }

    fn load(&mut self, path: &str) -> Result<(), String> {
        let found = self.index.get(path).and_then(|at| self.slots.get(*at));
        let Some(slot) = found.filter(|_| !self.known.contains_key(path)) else {
            return Ok(());
        };
        let mut broken = false;
        let text = if let Some(text) = slot.known {
            text
        } else {
            let text = self.read(slot).unwrap_or_else(|error| {
                broken = true;
                self.refuse(slot, &error);
                String::new()
            });
            slot.text.get_or_init(|| text)
        };
        let file = match crate::proto::parse(text) {
            Ok(file) => file,
            Err(error) => {
                broken = true;
                self.refuse(slot, &error.to_string());
                crate::proto::parse("").map_err(|error| error.to_string())?
            }
        };
        self.known.insert(slot.path.clone(), self.parsed.len());
        self.parsed.push(Parsed { slot, file, broken });
        Ok(())
    }

    pub(super) fn all(&mut self) -> Result<(), String> {
        for slot in self.slots {
            if slot.is_target {
                self.load(&slot.path)?;
            }
        }
        self.load(DESCRIPTOR)?;
        let mut next = 0;
        while let Some(parsed) = self.parsed.get(next) {
            next += 1;
            for path in Unit::import_paths(&parsed.file) {
                self.load(&import_key(&path))?;
            }
        }
        Ok(())
    }
}
