use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::details::{self, Recorded};

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    clap::ValueEnum,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Check,
    Lint,
    Spell,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum State {
    #[default]
    Done,
    Outside,
    Missing,
    External,
    NotExternal,
    Unsaved,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Source {
    #[default]
    Buffer,
    Disk,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Job {
    pub(crate) folder: PathBuf,
    pub(crate) file: PathBuf,
    pub(crate) text: String,
    pub(crate) source: Source,
    pub(crate) fix: Vec<Kind>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Trailer {
    pub(crate) state: State,
    pub(crate) refused: Option<String>,
    pub(crate) recorded: Vec<Recorded>,
    pub(crate) text: Option<String>,
}

pub(super) fn run(kind: Kind) -> Result<ExitCode> {
    rayon::join(|| (), crate::cli::warm);
    let mut input = Vec::new();
    _ = std::io::stdin().lock().read_to_end(&mut input)?;
    if input.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let job: Job = serde_json::from_slice(&input).context("cannot read the job")?;
    drop(input);
    std::env::set_current_dir(&job.folder)
        .with_context(|| format!("cannot open {}", job.folder.display()))?;
    let trailer = perform(kind, job);
    let mut out = std::io::stdout().lock();
    writeln!(out)?;
    serde_json::to_writer(&mut out, &trailer)?;
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

fn state(kind: Kind, job: &Job) -> State {
    if !job.file.is_file() {
        return State::Missing;
    }
    if is_outside(&job.folder, &job.file) {
        return State::Outside;
    }
    let external = kind == Kind::Lint && is_external(&job.file);
    match job.source {
        Source::Buffer if external && job.fix.is_empty() => State::External,
        Source::Buffer => State::Done,
        Source::Disk if !external => State::NotExternal,
        Source::Disk if is_saved(job) => State::Done,
        Source::Disk => State::Unsaved,
    }
}

fn is_external(file: &Path) -> bool {
    crate::tools::linter(file).is_some_and(|linter| !linter.runs_in_process())
}

fn is_saved(job: &Job) -> bool {
    std::fs::read(&job.file).is_ok_and(|saved| {
        let mark: &[u8] = "\u{feff}".as_bytes();
        saved.strip_prefix(mark).unwrap_or(&saved) == job.text.as_bytes()
    })
}

fn perform(kind: Kind, job: Job) -> Trailer {
    let state = state(kind, &job);
    if state != State::Done {
        return Trailer {
            state,
            ..Trailer::default()
        };
    }
    if job.source == Source::Buffer {
        let real = dunce::canonicalize(&job.file).unwrap_or_else(|_| job.file.clone());
        rasp_write::hold(vec![job.file.clone(), real], job.text.into_bytes());
    }
    if job.fix.is_empty() {
        details::want();
        let refused = command(kind, &job.file, false);
        return Trailer {
            refused,
            recorded: details::take(),
            ..Trailer::default()
        };
    }
    let refused = job
        .fix
        .iter()
        .filter(|kind| **kind != Kind::Lint || !is_external(&job.file))
        .find_map(|kind| command(*kind, &job.file, true));
    Trailer {
        refused,
        text: rasp_write::held(&job.file).and_then(|text| String::from_utf8(text).ok()),
        ..Trailer::default()
    }
}

fn command(kind: Kind, file: &Path, fix: bool) -> Option<String> {
    let name = match kind {
        Kind::Check => "check",
        Kind::Lint => "lint",
        Kind::Spell => "spell",
    };
    let args = ["rasp", name, "--format", "json"]
        .into_iter()
        .chain(fix.then_some("--fix"))
        .map(std::ffi::OsString::from)
        .chain([file.as_os_str().to_owned()]);
    match crate::cli::run_with(args) {
        Ok(code) if code == ExitCode::SUCCESS || code == ExitCode::from(1) => None,
        Ok(_) => Some(String::new()),
        Err(error) => Some(format!("{error:#}")),
    }
}

fn is_outside(folder: &Path, file: &Path) -> bool {
    let vendored =
        crate::config::load(folder, None).is_ok_and(|loaded| loaded.config.files.vendored);
    let top = file
        .ancestors()
        .skip(1)
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(folder);
    crate::engine::may_be_ignored(top, file, vendored)
}
