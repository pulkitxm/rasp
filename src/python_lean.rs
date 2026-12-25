use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};

use crate::config::Config;
use crate::engine::WalkEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Check,
    Format,
}

#[derive(Debug)]
pub(crate) struct Invocation {
    pub(crate) user_args: Vec<OsString>,
    pub(crate) overrides: Vec<String>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) stdin: bool,
    pub(crate) stdin_name: Option<PathBuf>,
    pub(crate) range: Option<String>,
    pub(crate) standalone: bool,
    pub(crate) one_config: bool,
}

pub(crate) struct Formattable {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) too_deep: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Blocks;

impl Blocks {
    pub(crate) const fn skip(&mut self, _: &Path, _: &[Unreadable]) {}

    pub(crate) const fn check(&self, _: &Path, _: &str) -> Result<()> {
        Ok(())
    }

    pub(crate) fn format(
        &self,
        _: &Path,
        _: &str,
        _: impl FnOnce(&str, fn(&str) -> bool) -> Vec<Range<usize>>,
    ) -> Option<String> {
        None
    }

    pub(crate) fn key(&self, _: &Path) -> String {
        String::new()
    }

    pub(crate) const fn files(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    pub(crate) const fn extend(&mut self, _: Self) {}
}

#[derive(Debug, Default)]
pub(crate) struct Discovered {
    pub(crate) blocks: Blocks,
    pub(crate) others: Option<Others>,
}

impl Discovered {
    pub(crate) fn each(_: &anyhow::Error, _: &[PathBuf], _: &[OsString], _: &[String]) -> Self {
        Self::default()
    }
}

#[derive(Debug)]
pub(crate) struct Others;

pub(crate) const fn discovered(_: &[OsString], _: &[String]) -> Result<Discovered> {
    Ok(Discovered {
        blocks: Blocks,
        others: None,
    })
}

pub(crate) fn is_reached(config: &Unreadable, _: &[OsString], _: &[String]) -> bool {
    match config.never {}
}

pub(crate) const fn without_markdown(
    invocation: Invocation,
    _: &[String],
) -> Result<Invocation, clap::Error> {
    Ok(invocation)
}

pub(crate) const fn formattable(
    _: &Path,
    _: &[OsString],
    _: &[String],
    _: Option<Others>,
) -> Result<Formattable> {
    Ok(Formattable {
        files: Vec::new(),
        too_deep: Vec::new(),
    })
}

pub(crate) const fn flag_takes_value(_: &str) -> Option<bool> {
    None
}

pub(crate) fn is_python(_: &Path) -> bool {
    false
}

#[derive(Debug, Clone)]
pub(crate) struct Unreadable {
    pub(crate) holds_python: bool,
    never: std::convert::Infallible,
}

impl Unreadable {
    pub(crate) fn message(&self, _: &Path, _: &str) -> String {
        match self.never {}
    }

    pub(crate) fn covers(&self, _: &Path) -> bool {
        match self.never {}
    }
}

pub(crate) const fn settings(_: &Config) -> Vec<String> {
    Vec::new()
}

pub(crate) const fn forces_excludes(_: &Invocation) -> bool {
    false
}

pub(crate) const fn may_list_ignored(_: &Path, _: &Config, _: &[OsString]) -> bool {
    false
}

pub(crate) const fn forget_found_files() {}

pub(crate) const fn sets_excludes(_: &Config) -> bool {
    false
}

pub(crate) const fn cache_dir(_: &Config, _: &Path) -> Option<String> {
    None
}

pub(crate) fn overrides(
    _: &Config,
    _: &Path,
    _: &[PathBuf],
    _: &[OsString],
) -> Result<(Vec<String>, Vec<Unreadable>, Vec<WalkEntry>)> {
    Ok((Vec::new(), Vec::new(), Vec::new()))
}

pub(crate) fn parse(
    _: Mode,
    user_args: &[OsString],
    _: &[String],
) -> Result<Invocation, clap::Error> {
    let stdin_name = stdin_name(user_args);
    let stdin = stdin_name.is_some() || user_args.iter().any(|arg| arg == "-");
    Ok(Invocation {
        user_args: user_args.to_vec(),
        overrides: Vec::new(),
        files: user_args
            .iter()
            .filter(|arg| !stdin && !arg.to_string_lossy().starts_with('-'))
            .map(PathBuf::from)
            .collect(),
        stdin,
        stdin_name,
        range: None,
        standalone: false,
        one_config: false,
    })
}

fn stdin_name(user_args: &[OsString]) -> Option<PathBuf> {
    let mut args = user_args.iter().filter_map(|arg| arg.to_str());
    while let Some(arg) = args.next() {
        if arg == "--stdin-filename" {
            return args.next().map(PathBuf::from);
        }
        if let Some(name) = arg.strip_prefix("--stdin-filename=") {
            return Some(PathBuf::from(name));
        }
    }
    None
}

pub(crate) fn without_files(_: Mode, invocation: &Invocation) -> Vec<OsString> {
    invocation.user_args.clone()
}

pub(crate) fn resolved(_: Mode, _: &Invocation) -> Result<Vec<PathBuf>> {
    Ok(Vec::new())
}

pub(crate) fn run(invocation: Invocation) -> Result<u8> {
    if invocation.stdin {
        bail!("this build of rasp has no Python, so it cannot read Python from stdin");
    }
    Ok(0)
}

pub(crate) fn run_here(_: Invocation) -> Result<u8> {
    Ok(0)
}

impl Invocation {
    pub(crate) const fn maps(&self, _: &Path) -> Result<bool> {
        Ok(false)
    }

    pub(crate) fn with_args(&self, user_args: &[OsString]) -> Result<Self, clap::Error> {
        Ok(Self {
            user_args: user_args.to_vec(),
            overrides: self.overrides.clone(),
            files: self.files.clone(),
            stdin: self.stdin,
            stdin_name: self.stdin_name.clone(),
            range: self.range.clone(),
            standalone: self.standalone,
            one_config: self.one_config,
        })
    }
}

pub(crate) fn explain(_: &str, _: &[OsString]) -> Result<ExitCode> {
    bail!("this build has no Python support")
}

#[derive(Debug)]
pub(crate) struct RuffCode {
    pub(crate) code: String,
    pub(crate) stable: usize,
    pub(crate) all: usize,
}

pub(crate) fn ruff_code(code: &str) -> Option<RuffCode> {
    Some(RuffCode {
        code: code.to_owned(),
        stable: 1,
        all: 1,
    })
}

pub(crate) const fn is_named(_: &Path, _: Mode) -> bool {
    false
}
