use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Result;

use super::{Prepared, WebFlags};
use crate::config::Group;
use crate::engine::{self, Request};
use crate::memory::Record;
use crate::{config, fmt};

pub(super) fn beside<A: Send, B>(
    other: Option<impl FnOnce() -> A + Send>,
    own: impl FnOnce() -> B,
) -> (B, Option<A>) {
    let Some(other) = other else {
        return (own(), None);
    };
    std::thread::scope(|scope| {
        let other = std::thread::Builder::new().spawn_scoped(scope, other).ok();
        let result = own();
        (result, other.and_then(|other| other.join().ok()))
    })
}

pub(super) fn remembering<T>(
    remember: Option<impl FnOnce() -> Option<Record> + Send>,
    show: impl FnOnce() -> Result<T>,
    finish: impl FnOnce(Record) -> Option<Record>,
) -> Result<T> {
    let (shown, record) = beside(remember, show);
    let shown = shown?;
    if let Some(record) = record.flatten().and_then(finish) {
        record.keep();
    }
    Ok(shown)
}

pub(super) type Chosen = Result<(fmt::Resolver, Vec<Group>, Vec<PathBuf>)>;

pub(super) struct Choice<'a> {
    root: &'a Path,
    tree: &'a Arc<config::Tree>,
    paths: &'a [PathBuf],
    only: Option<&'a HashSet<PathBuf>>,
    walked: Option<&'a engine::Walked>,
    flags: &'a WebFlags,
    taken: Option<&'a HashSet<PathBuf>>,
    strict: bool,
}

impl<'a> Choice<'a> {
    pub(super) fn of(prepared: &'a Prepared, flags: &'a WebFlags) -> Self {
        Self {
            root: &prepared.root,
            tree: &prepared.tree,
            paths: &prepared.paths,
            only: prepared.only.as_ref(),
            walked: prepared.walked.as_deref(),
            flags,
            taken: None,
            strict: flags.strict || prepared.home.config.fmt.strict,
        }
    }

    pub(super) fn without(mut self, taken: &'a HashSet<PathBuf>) -> Self {
        self.taken = Some(taken).filter(|taken| !taken.is_empty());
        self
    }

    pub(super) fn resolver(&self) -> Result<fmt::Resolver> {
        let discovery = if self.flags.no_config {
            fmt::Discovery::Off
        } else if let Some(path) = &self.flags.formatter_config {
            fmt::Discovery::Fixed(fmt::Resolver::explicit(&crate::canonical::named(path)?)?)
        } else {
            fmt::Discovery::Auto
        };
        fmt::Resolver::new(
            self.root,
            Arc::clone(self.tree),
            discovery,
            &self.flags.ignore_path,
        )
        .map(|resolver| resolver.with_strict(self.strict))
    }

    pub(super) fn request(&self) -> Request<'a> {
        Request {
            root: self.root,
            tree: self.tree,
            paths: self.paths.to_vec(),
            only: self.only.cloned(),
            fix: false,
            rule_filter: Vec::new(),
            walked: self.walked,
        }
    }

    pub(super) fn make(&self) -> Chosen {
        let resolver = self.resolver()?;
        let (selected, passed_by) = self.select(&resolver)?;
        Ok((resolver, selected, passed_by))
    }

    pub(super) fn select(&self, resolver: &fmt::Resolver) -> Result<(Vec<Group>, Vec<PathBuf>)> {
        let passed_by = Mutex::new(Vec::new());
        let mut selected = engine::select_groups_past(&self.request(), &|folder| {
            let passes = resolver.is_listed(folder, true);
            if passes {
                let mut passed_by = passed_by.lock().unwrap_or_else(PoisonError::into_inner);
                passed_by.push(folder.to_path_buf());
            }
            passes
        })?;
        if let Some(taken) = self.taken {
            for group in &mut selected {
                group.files.retain(|path| {
                    let real = path.canonicalize();
                    !real.is_ok_and(|real| taken.contains(&real))
                });
            }
        }
        let passed_by = passed_by
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        Ok((selected, passed_by))
    }
}
