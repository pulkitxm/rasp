use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::details::{self, Recorded, Unchecked};
use super::text::MARK;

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

impl Kind {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Lint => "lint",
            Self::Spell => "spell",
        }
    }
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
    pub(crate) inside: bool,
    pub(crate) file: PathBuf,
    pub(crate) text: String,
    pub(crate) source: Source,
    pub(crate) marked: bool,
    pub(crate) fix: Vec<Kind>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Trailer {
    pub(crate) state: State,
    pub(crate) marked: bool,
    pub(crate) refused: Option<String>,
    pub(crate) recorded: Vec<Recorded>,
    pub(crate) unchecked: Vec<Unchecked>,
    pub(crate) text: Option<String>,
}

impl Job {
    fn in_real_folder(mut self) -> Self {
        let place = std::env::current_dir().ok().and_then(|folder| {
            let inside = self.file.strip_prefix(&self.folder).ok()?;
            Some((folder.join(inside), folder))
        });
        if let Some((file, folder)) = place {
            self.file = file;
            self.folder = folder;
        }
        self
    }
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
    crate::child::stop_whole_projects_with_rasp();
    let trailer = perform(kind, &job.in_real_folder());
    let mut out = std::io::stdout().lock();
    writeln!(out)?;
    serde_json::to_writer(&mut out, &trailer)?;
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

pub(super) const ASIDE: &str = "note: ";

pub(super) fn format(job: Job, rest: Vec<OsString>) -> Result<ExitCode> {
    let job = job.in_real_folder();
    if is_unformatted(&job) {
        _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::stdout().lock())?;
        writeln!(
            std::io::stderr().lock(),
            "{ASIDE}{} is not formatted, because runs on the whole project skip it",
            job.file.display()
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let has_blocks = job.file.extension().is_some_and(|ext| ext == "md");
    let args = ["rasp", "fmt", "--stdin-filepath"]
        .into_iter()
        .map(OsString::from)
        .chain([job.file.as_os_str().to_owned()])
        .chain(only_python(&job.file).or_else(|| has_blocks.then(|| "--force-exclude".into())))
        .chain(rest);
    crate::cli::run_with(args)
}

fn only_python(file: &Path) -> Option<OsString> {
    crate::cli::formats_as_python(file).then(|| "--force-exclude".into())
}

fn is_unformatted(job: &Job) -> bool {
    if !crate::cli::formats_as_python(&job.file) {
        return is_outside(Kind::Check, job);
    }
    is_outside(Kind::Lint, job)
        || crate::config::load(&job.folder, None).is_ok_and(|loaded| {
            crate::engine::is_excluded(&loaded.root, &job.file, &loaded.config)
                || crate::engine::is_left_out(base(job), &job.file, |builder| {
                    _ = builder
                        .standard_filters(false)
                        .parents(true)
                        .add_custom_ignore_filename(".raspignore");
                })
        })
}

fn base(job: &Job) -> &Path {
    let mut above = job.file.ancestors().skip(1);
    let top = above.find(|dir| !job.inside && dir.join(".git").exists());
    top.unwrap_or(&job.folder)
}

fn state(kind: Kind, job: &Job, was_external: bool) -> State {
    if !job.file.is_file() {
        return State::Missing;
    }
    let kinds = if job.fix.is_empty() {
        &[kind]
    } else {
        job.fix.as_slice()
    };
    if kinds.iter().all(|kind| is_outside(*kind, job)) {
        return State::Outside;
    }
    let external = kind == Kind::Lint && (was_external || is_external(&job.file));
    match job.source {
        Source::Buffer if external && job.fix.is_empty() => State::External,
        Source::Disk if !external => State::NotExternal,
        Source::Buffer | Source::Disk => State::Done,
    }
}

fn is_external(file: &Path) -> bool {
    crate::tools::linter(file).is_some_and(|linter| !linter.runs_in_process())
}

pub(super) const MARK_BYTES: &[u8] = "\u{feff}".as_bytes();

fn is_marked(file: &Path) -> bool {
    let mut start = Vec::new();
    std::fs::File::open(file)
        .and_then(|file| file.take(3).read_to_end(&mut start))
        .is_ok()
        && start == MARK_BYTES
}

fn is_utf8(file: &Path) -> bool {
    std::fs::read(file).is_ok_and(|bytes| std::str::from_utf8(&bytes).is_ok())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    Same,
    Alike,
    Differs,
    Foreign,
}

fn compare(saved: &[u8], text: &str) -> Saved {
    let saved = saved.strip_prefix(MARK_BYTES).unwrap_or(saved);
    if saved == text.as_bytes() {
        return Saved::Same;
    }
    let alike = |saved: &str| {
        let ends = ['\r', '\n'];
        saved
            .trim_end_matches(ends)
            .lines()
            .eq(text.trim_end_matches(ends).lines())
    };
    match std::str::from_utf8(saved) {
        Ok(saved) if alike(saved) => Saved::Alike,
        Ok(_) => Saved::Differs,
        Err(_) if alike(&saved.iter().copied().map(char::from).collect::<String>()) => Saved::Alike,
        Err(_) => Saved::Foreign,
    }
}

fn perform(kind: Kind, job: &Job) -> Trailer {
    let marked = job.marked || is_marked(&job.file);
    let was_external = is_external(&job.file);
    if job.source == Source::Buffer {
        let mark = if marked { MARK_BYTES } else { &[] };
        let text = [mark, job.text.as_bytes()].concat();
        rasp_write::hold(rasp_write::names_of(&job.file), text);
    }
    let state = state(kind, job, was_external);
    if state != State::Done {
        return Trailer {
            state,
            ..Trailer::default()
        };
    }
    let mut is_foreign = false;
    let saved = match job.source {
        Source::Buffer => {
            is_foreign = kind == Kind::Check && !is_utf8(&job.file);
            Saved::Same
        }
        Source::Disk => {
            std::fs::read(&job.file).map_or(Saved::Differs, |saved| compare(&saved, &job.text))
        }
    };
    match saved {
        Saved::Same | Saved::Alike => {}
        Saved::Differs => {
            return Trailer {
                state: State::Unsaved,
                ..Trailer::default()
            };
        }
        Saved::Foreign => {
            return Trailer {
                refused: Some(
                    "the file on disk is not valid UTF-8 and is not the text in the editor"
                        .to_owned(),
                ),
                ..Trailer::default()
            };
        }
    }
    if job.fix.is_empty() {
        details::want();
        if is_foreign {
            let reason =
                "on disk it is not valid UTF-8, so the command line may find something else";
            details::unchecked(reason.to_owned(), false);
        }
        let refused = command(kind, &job.file, false);
        let recorded = details::take();
        return Trailer {
            refused,
            recorded: if saved == Saved::Alike {
                Vec::new()
            } else {
                recorded
            },
            unchecked: details::take_unchecked(),
            marked,
            ..Trailer::default()
        };
    }
    let before = rasp_write::held(&job.file);
    let refused = job
        .fix
        .iter()
        .filter(|kind| **kind != Kind::Lint || !is_external(&job.file))
        .filter(|kind| !is_outside(**kind, job))
        .filter_map(|kind| command(*kind, &job.file, true))
        .fold(None, |first: Option<String>, next| first.or(Some(next)));
    let after = rasp_write::held(&job.file);
    Trailer {
        refused: refused.filter(|_| after == before),
        text: after
            .and_then(|text| String::from_utf8(text).ok())
            .map(|text| text.strip_prefix(MARK).map(str::to_owned).unwrap_or(text)),
        ..Trailer::default()
    }
}

fn command(kind: Kind, file: &Path, fix: bool) -> Option<String> {
    let args = ["rasp", kind.name(), "--format", "json"]
        .into_iter()
        .chain(fix.then_some("--fix"))
        .map(OsString::from)
        .chain(only_python(file).filter(|_| kind == Kind::Lint))
        .chain([file.as_os_str().to_owned()]);
    match crate::cli::run_with(args) {
        Ok(code) if code == ExitCode::SUCCESS || code == ExitCode::from(1) => None,
        Ok(_) => Some(String::new()),
        Err(error) => Some(format!("{error:#}")),
    }
}

fn is_outside(kind: Kind, job: &Job) -> bool {
    let folder = job.folder.as_path();
    let file = job.file.as_path();
    let Ok(loaded) = crate::config::load(folder, None) else {
        return false;
    };
    let vendored = loaded.config.files.vendored;
    let base = base(job);
    if kind != Kind::Lint {
        return crate::engine::is_in_pruned_dir(base, file, vendored)
            || crate::engine::is_excluded(&loaded.root, file, &loaded.config)
            || crate::engine::is_left_out(base, file, |builder| {
                _ = builder
                    .standard_filters(false)
                    .ignore(true)
                    .parents(true)
                    .add_custom_ignore_filename(".raspignore");
            });
    }
    if is_vendored(base, file, vendored) {
        return true;
    }
    let by_git = crate::engine::is_in_pruned_dir(base, file, vendored);
    if crate::oxlint::is_lintable(file) {
        let is_in_repository = base
            .ancestors()
            .any(|dir| dir.join(".git").exists() || dir.join(".jj").exists());
        return crate::engine::is_left_out(base, file, |builder| {
            _ = builder
                .standard_filters(false)
                .parents(true)
                .git_ignore(by_git)
                .git_exclude(by_git)
                .require_git(is_in_repository)
                .add_custom_ignore_filename(".eslintignore");
        });
    }
    crate::engine::is_left_out(base, file, |builder| {
        _ = builder
            .hidden(false)
            .git_ignore(by_git)
            .git_exclude(by_git)
            .git_global(by_git);
    }) && (!crate::cli::formats_as_python(file) || crate::python::reads_ignore_files(file))
}

fn is_vendored(base: &Path, file: &Path, vendored: bool) -> bool {
    !vendored
        && file
            .ancestors()
            .skip(1)
            .take_while(|dir| *dir != base)
            .any(crate::engine::is_vendored)
}

#[cfg(test)]
mod tests {
    use super::{Saved, compare};

    #[test]
    fn a_saved_file_is_known_by_its_lines() {
        assert_eq!(compare(b"a\nb\n", "a\nb\n"), Saved::Same);
        assert_eq!(compare(b"\xef\xbb\xbfa\n", "a\n"), Saved::Same);
        assert_eq!(compare(b"a\r\nb\r\n", "a\nb\n"), Saved::Alike);
        assert_eq!(compare(b"a\nb", "a\nb\n"), Saved::Alike);
        assert_eq!(compare(b"ol\xe9\n", "ol\u{e9}\n"), Saved::Alike);
        assert_eq!(compare(b"ol\xe9\n", "coffee\n"), Saved::Foreign);
        assert_eq!(compare(b"a\nb\n", "a\nc\n"), Saved::Differs);
        assert_eq!(compare(b"a\nb\n", "a\n\nb\n"), Saved::Differs);
    }
}
