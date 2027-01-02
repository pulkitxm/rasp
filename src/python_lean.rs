use std::collections::BTreeSet;
use std::ffi::OsString;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};

use crate::config::Config;
use crate::engine::Walked;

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
    pub(crate) only_shows: bool,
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

    pub(crate) const fn left_in(&self, _: &Path, _: &str) -> Option<String> {
        None
    }

    pub(crate) fn format(
        &self,
        _: &Path,
        _: &str,
        _: impl FnOnce(&str, &dyn Fn(&str) -> bool) -> Vec<Range<usize>>,
    ) -> Result<Option<String>> {
        Ok(None)
    }

    pub(crate) const fn problem(&self, _: &str) -> Option<&str> {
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

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct BlockKeys;

impl Blocks {
    pub(crate) const fn known(_: BlockKeys, _: &[OsString], _: &[String]) -> Self {
        Self
    }

    pub(crate) const fn keys(&self) -> BlockKeys {
        BlockKeys
    }
}

pub(crate) const fn blocks_for(_: &Path, _: &[OsString], _: &[String]) -> Blocks {
    Blocks
}

#[derive(Debug, Default)]
pub(crate) struct Reach {
    pub(crate) ignores_like_git: bool,
    pub(crate) enters_git: bool,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) modules: BTreeSet<PathBuf>,
    pub(crate) links: BTreeSet<PathBuf>,
    pub(crate) sources: BTreeSet<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Linted {
    pub(crate) code: u8,
    pub(crate) found: Option<crate::engine::Found>,
    pub(crate) reach: Option<Reach>,
}

impl Linted {
    pub(crate) fn add(&mut self, more: Self) {
        self.code = self.code.max(more.code);
        self.found = self.found.take().or(more.found);
        self.reach = self.reach.take().or(more.reach);
    }
}

pub(crate) trait Listing: std::fmt::Debug + Send + Sync {
    fn top(&self) -> Option<&Path>;
    fn top_at_any_age(&self) -> Option<&Path>;
    fn folders(&self) -> Vec<&Path>;
    fn paths(&self) -> Vec<&Path>;
    fn unentered(&self) -> Vec<&Path>;
}

pub(crate) const fn warm_up(_: &Path) {}

pub(crate) const fn expect_files(_: usize) {}

pub(crate) const fn walkers(_: usize) -> usize {
    0
}

pub(crate) const fn repeatable_warnings() -> Option<Vec<String>> {
    None
}

pub(crate) fn is_reached(config: &Unreadable, _: &[OsString], _: &[String]) -> bool {
    match config.never {}
}

pub(crate) fn is_linted(config: &Unreadable, _: &[OsString], _: &[String]) -> bool {
    match config.never {}
}

pub(crate) const fn blocks_of_each(
    _: &anyhow::Error,
    _: &[PathBuf],
    _: &[OsString],
    _: &[String],
) -> Blocks {
    Blocks
}

pub(crate) const fn blocks(_: &[OsString], _: &[String]) -> Result<Blocks> {
    Ok(Blocks)
}

pub(crate) struct Session;

pub(crate) struct PythonFiles<'a>(std::marker::PhantomData<&'a Session>);

#[derive(Default)]
pub(crate) struct Formatted {
    pub(crate) code: u8,
    pub(crate) attempted: usize,
    pub(crate) failed: usize,
    pub(crate) too_deep: Vec<PathBuf>,
    pub(crate) summary: Vec<u8>,
    pub(crate) repeatable: bool,
}

impl Session {
    pub(crate) fn start(_: Invocation) -> Result<Self> {
        Ok(Self)
    }

    pub(crate) const fn find(&self) -> Result<PythonFiles<'_>> {
        Ok(PythonFiles(std::marker::PhantomData))
    }
}

impl PythonFiles<'_> {
    pub(crate) const fn blocks(&self) -> Blocks {
        Blocks
    }

    pub(crate) fn reach(&self) -> Reach {
        Reach::default()
    }

    pub(crate) const fn sources(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    pub(crate) fn markdown_named_as_python(&self) -> std::collections::HashSet<PathBuf> {
        std::collections::HashSet::new()
    }

    pub(crate) const fn leave_out(&mut self, _: &std::collections::HashSet<PathBuf>) {}

    pub(crate) fn format(self, _: &mut (dyn std::io::Write + Send)) -> Result<Formatted> {
        Ok(Formatted::default())
    }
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

pub(crate) const fn sets_excludes(_: &Config) -> bool {
    false
}

pub(crate) const fn cache_dir(_: &Config, _: &Path) -> Option<String> {
    None
}

pub(crate) fn overrides(
    _: &crate::config::Tree,
    _: &crate::config::Home,
    _: &[PathBuf],
    _: &[OsString],
    _: &crate::survey::Surveys,
) -> Result<(Vec<String>, Vec<Unreadable>, Option<Walked>)> {
    Ok((Vec::new(), Vec::new(), None))
}

pub(crate) fn byte_range(start: usize, end: usize) -> OsString {
    format!("--range={start}-{end}").into()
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
        only_shows: false,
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

pub(crate) fn give_standard_input(_: Vec<u8>) {}

pub(crate) fn run(invocation: Invocation) -> Result<u8> {
    if invocation.stdin {
        bail!("this build of rasp has no Python, so it cannot read Python from stdin");
    }
    Ok(0)
}

pub(crate) const fn has_unread() -> bool {
    false
}

pub(crate) const fn unread() -> Vec<(PathBuf, String)> {
    Vec::new()
}

pub(crate) fn lint(_: Invocation, _: &Path) -> Result<Linted> {
    Ok(Linted::default())
}

pub(crate) const fn places_read() -> [Vec<PathBuf>; 2] {
    [Vec::new(), Vec::new()]
}

pub(crate) const fn linted_files() -> usize {
    0
}

pub(crate) fn run_here(_: Invocation) -> Result<u8> {
    Ok(0)
}

pub(crate) fn rehearse(_: Vec<Invocation>) {}

impl Invocation {
    pub(crate) const fn relays(&self) -> bool {
        false
    }

    pub(crate) const fn may_write(&self) -> bool {
        false
    }

    pub(crate) const fn maps(&self, _: &Path) -> Result<bool> {
        Ok(false)
    }

    pub(crate) fn use_listing(&self, _: Option<std::sync::Arc<dyn Listing>>) {}

    pub(crate) fn with_args(&self, user_args: &[OsString]) -> Result<Self, clap::Error> {
        Ok(Self {
            user_args: user_args.to_vec(),
            overrides: self.overrides.clone(),
            files: self.files.clone(),
            stdin: self.stdin,
            stdin_name: self.stdin_name.clone(),
            range: self.range.clone(),
            standalone: self.standalone,
            only_shows: self.only_shows,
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

pub(crate) const fn is_ruff_key(_: &str) -> bool {
    false
}

pub(crate) type Chosen = ();

pub(crate) const fn is_rule(_: &str) -> bool {
    true
}

pub(crate) const fn rules() -> Vec<String> {
    Vec::new()
}

pub(crate) const fn chosen(_: &[(&str, crate::diagnostic::Severity)]) -> Option<Chosen> {
    None
}

pub(crate) fn ruff_code(code: &str) -> Option<RuffCode> {
    Some(RuffCode {
        code: code.to_owned(),
        stable: 1,
        all: 1,
    })
}

pub(crate) fn is_left_out(
    _: Mode,
    _: &Path,
    _: &Path,
    _: &Config,
    _: impl FnOnce() -> bool,
) -> bool {
    false
}

pub(crate) const fn is_named(_: &Path, _: Mode) -> bool {
    false
}
