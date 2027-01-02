use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Result;

#[derive(Debug)]
pub(crate) struct Invocation {
    paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Finished {
    Linted(u8),
    #[expect(
        dead_code,
        reason = "matches the variants of the oxlint-enabled module"
    )]
    Broken,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rejected;

impl Rejected {
    pub(crate) fn report(self) -> ExitCode {
        ExitCode::from(2)
    }
}

pub(crate) const fn can_read_types(_: &Path) -> bool {
    false
}

pub(crate) const fn read_html() {}

pub(crate) fn invocation(_: &[OsString]) -> Result<Invocation, Rejected> {
    Err(Rejected)
}

impl Invocation {
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(crate) fn inside(mut self, root: &Path) -> Self {
        for path in &mut self.paths {
            *path = crate::canonical::inside(root, std::mem::take(path));
        }
        self
    }

    pub(crate) const fn standalone(&self) -> bool {
        false
    }

    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "matches the signature of the oxlint-enabled method"
    )]
    pub(crate) const fn start_threads(&self) -> Result<()> {
        Ok(())
    }

    pub(crate) fn replace_paths(&mut self, paths: Vec<PathBuf>) {
        self.paths = paths;
    }

    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "matches the signature of the oxlint-enabled method"
    )]
    pub(crate) const fn accept_no_files(&mut self) {}

    pub(crate) fn as_json(&self, _: &[OsString]) -> Result<Self> {
        Ok(Self {
            paths: self.paths.clone(),
        })
    }

    pub(crate) const fn args(&self) -> &[OsString] {
        &[]
    }
}

pub(crate) const fn leave_out(_: bool) {}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the oxlint-enabled function"
)]
pub(crate) const fn flag_takes_value(_: &str) -> Option<bool> {
    None
}

pub(crate) const fn is_name(_: &str) -> bool {
    false
}

pub(crate) fn is_lintable(_: &Path) -> bool {
    false
}

pub(crate) const fn register_barrier_before_threads() {}

pub(crate) fn run(_: Invocation) -> Result<Finished> {
    Ok(Finished::Linted(0))
}

pub(crate) struct Ran {
    pub(crate) code: u8,
    pub(crate) incomplete: Option<String>,
}

pub(crate) fn run_into(_: Invocation, _: &mut Vec<u8>) -> Result<Ran> {
    Ok(Ran {
        code: 0,
        incomplete: None,
    })
}

pub(crate) const VERSION: &str = "1.98.0";

pub(crate) fn plugin(_: &str) -> Option<&'static str> {
    None
}

pub(crate) fn page_of_rule(_: &str, _: &str) -> String {
    String::new()
}

pub(crate) type Chosen = ();

pub(crate) fn printed(name: &str) -> Option<String> {
    Some(name.to_owned())
}

pub(crate) const fn rules() -> Vec<String> {
    Vec::new()
}

pub(crate) const fn chosen(_: &[(&str, crate::diagnostic::Severity)]) -> Option<Chosen> {
    None
}

pub(crate) fn rule(name: &str) -> Option<(String, Option<&'static str>)> {
    Some((name.to_owned(), None))
}

pub(crate) const fn takes(_: &str, _: &[serde_json::Value]) -> Result<(), String> {
    Ok(())
}

pub(crate) fn validate(_: &serde_json::Value) -> Result<()> {
    Ok(())
}

pub(crate) fn capture(_: &Path, _: &[OsString]) -> Result<Vec<u8>> {
    anyhow::bail!("this rasp build has no JS support, so oxlint cannot run")
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the oxlint-enabled check"
)]
pub(crate) fn check_own<'n>(
    _: &serde_json::Value,
    _: impl Iterator<Item = &'n String>,
) -> Result<()> {
    Ok(())
}
