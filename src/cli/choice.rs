use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;

use super::{Prepared, WebFlags};
use crate::engine::Request;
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
) -> Result<T> {
    let (shown, record) = beside(remember, show);
    let shown = shown?;
    if let Some(record) = record.flatten() {
        record.keep();
    }
    Ok(shown)
}

pub(super) type Chosen = Result<(fmt::Resolver, Vec<PathBuf>)>;

pub(super) struct Choice<'a> {
    root: &'a Path,
    tree: &'a Arc<config::Tree>,
    paths: &'a [PathBuf],
    only: Option<&'a HashSet<PathBuf>>,
    flags: &'a WebFlags,
}

impl<'a> Choice<'a> {
    pub(super) fn of(prepared: &'a Prepared, flags: &'a WebFlags) -> Self {
        Self {
            root: &prepared.root,
            tree: &prepared.tree,
            paths: &prepared.paths,
            only: prepared.only.as_ref(),
            flags,
        }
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
    }

    pub(super) fn request(&self) -> Request<'a> {
        Request {
            root: self.root,
            tree: self.tree,
            paths: self.paths.to_vec(),
            only: self.only.cloned(),
            fix: false,
            rule_filter: Vec::new(),
        }
    }

    pub(super) fn make(&self) -> Chosen {
        let resolver = self.resolver()?;
        let selected = fmt::select(&self.request(), &resolver)?;
        Ok((resolver, selected))
    }
}
