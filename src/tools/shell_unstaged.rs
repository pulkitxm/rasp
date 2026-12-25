use std::path::Path;
use std::process::Output;

use anyhow::Result;

use super::shell_sources::Library;
use crate::child::Limits;

pub(super) struct Stage(std::convert::Infallible);

impl Stage {
    pub(super) const fn new(_project: &Path, _library: &Library) -> Option<Self> {
        None
    }

    pub(super) const fn run(&self, _args: &[String], _limits: Limits) -> Result<Output> {
        match self.0 {}
    }

    pub(super) const fn original(&self, _copy: &str) -> Option<String> {
        match self.0 {}
    }
}
