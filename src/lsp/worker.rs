use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use super::details::{self, Recorded, Unchecked};
use super::text::MARK;
use crate::config::{Home, Tree};
use crate::python::Mode;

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

#[cfg(unix)]
mod bytes {
    use std::ffi::OsString;
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    use std::path::{Path, PathBuf};

    use serde::{Deserialize as _, Deserializer, Serialize as _, Serializer};

    pub(super) fn serialize<S: Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
        path.as_os_str().as_bytes().serialize(to)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<PathBuf, D::Error> {
        Ok(OsString::from_vec(Vec::deserialize(from)?).into())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Job {
    #[cfg_attr(unix, serde(with = "bytes"))]
    pub(crate) folder: PathBuf,
    pub(crate) inside: bool,
    #[cfg_attr(unix, serde(with = "bytes"))]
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

pub(super) fn run(kind: Kind) -> Result<ExitCode> {
    rasp_write::start_workers(None)?;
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
    let trailer = perform(kind, &job);
    let mut out = std::io::stdout().lock();
    writeln!(out)?;
    serde_json::to_writer(&mut out, &trailer)?;
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

pub(super) const ASIDE: &str = "note: ";

pub(super) fn format(job: &Job, rest: Vec<OsString>) -> Result<ExitCode> {
    let folder = real(&job.folder);
    let file = dunce::canonicalize(&job.file).unwrap_or_else(|_| Place::real(job).file);
    let leads_out = job.inside && !file.starts_with(&folder);
    let place = Place::of(folder, file, job.inside);
    std::env::set_current_dir(&place.folder)
        .with_context(|| format!("cannot open {}", place.folder.display()))?;
    if leads_out || place.is_unformatted() {
        _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::stdout().lock())?;
        writeln!(
            std::io::stderr().lock(),
            "{ASIDE}{} is not formatted, because runs on the whole project skip it",
            job.file.display()
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let leaves_blocks = place.file.extension().is_some_and(|ext| ext == "md")
        && place.has_blocks_excluded_by_ruff();
    let args = ["rasp", "fmt", "--stdin-filepath"]
        .into_iter()
        .map(OsString::from)
        .chain([place.file.into_os_string()])
        .chain(leaves_blocks.then(|| "--force-exclude".into()))
        .chain(rest);
    crate::cli::run_with(args)
}

fn state(kind: Kind, job: &Job, was_external: bool) -> State {
    if !rasp_write::is_there(&job.file) {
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
    let external = kind == Kind::Lint && (was_external || is_external(job));
    match job.source {
        Source::Buffer if external && job.fix.is_empty() => State::External,
        Source::Disk if !external => State::NotExternal,
        Source::Buffer | Source::Disk => State::Done,
    }
}

fn is_external(job: &Job) -> bool {
    crate::tools::lints_with_a_program(&crate::config::root_of(&job.folder), &job.file)
}

pub(super) const MARK_BYTES: &[u8] = "\u{feff}".as_bytes();

fn differs_on_disk(disk: &std::io::Result<Vec<u8>>) -> Option<String> {
    let reason = match disk {
        Ok(bytes) if std::str::from_utf8(bytes).is_ok() => return None,
        Ok(_) => "on disk it is not valid UTF-8, so the command line may find something else",
        Err(error) if rasp_write::is_absent(error) => return None,
        Err(error) => {
            return Some(format!(
                "on disk it cannot be read, so the command line cannot check it: {error}"
            ));
        }
    };
    Some(reason.to_owned())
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
    if job.source == Source::Disk {
        rasp_write::pause_at("reading a saved file");
    }
    let disk = rasp_write::read_disk(&job.file);
    if job.source == Source::Disk {
        rasp_write::pause_at("read a saved file");
    }
    let is_marked = disk.as_ref().is_ok_and(|text| text.starts_with(MARK_BYTES));
    let marked = is_marked || job.source == Source::Buffer && job.marked;
    let was_external = is_external(job);
    if job.source == Source::Buffer {
        let mut text = if marked {
            MARK_BYTES.to_vec()
        } else {
            Vec::new()
        };
        text.extend_from_slice(job.text.as_bytes());
        rasp_write::hold(rasp_write::names_of(&job.file), text);
    }
    let state = state(kind, job, was_external);
    if state != State::Done {
        return Trailer {
            state,
            ..Trailer::default()
        };
    }
    let mut on_disk = None;
    let saved = match job.source {
        Source::Buffer => {
            if kind == Kind::Check {
                on_disk = differs_on_disk(&disk);
            }
            Saved::Same
        }
        Source::Disk => match disk {
            Ok(saved) => compare(&saved, &job.text),
            Err(error) if rasp_write::is_absent(&error) => Saved::Differs,
            Err(error) => {
                return Trailer {
                    refused: Some(format!("the file on disk cannot be read: {error}")),
                    ..Trailer::default()
                };
            }
        },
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
        if let Some(reason) = on_disk {
            details::unchecked(reason, false);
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
        .filter(|kind| **kind != Kind::Lint || !is_external(job))
        .filter(|kind| !is_outside(**kind, job))
        .filter_map(|kind| command(*kind, &job.file, true))
        .fold(None, |first: Option<String>, next| first.or(Some(next)));
    let after = rasp_write::held(&job.file);
    let left = crate::keep::take_notes();
    let refused = refused.or_else(|| (!left.is_empty()).then(|| left.join("\n")));
    Trailer {
        refused: refused.filter(|_| after == before),
        text: after
            .and_then(|text| String::from_utf8(text).ok())
            .map(|text| text.strip_prefix(MARK).map(str::to_owned).unwrap_or(text)),
        ..Trailer::default()
    }
}

fn command(kind: Kind, file: &Path, fix: bool) -> Option<String> {
    let edits: &[&str] = match kind {
        _ if fix => &["--fix"],
        Kind::Lint => &["--no-fix", "--no-fix-only"],
        Kind::Check | Kind::Spell => &[],
    };
    let args = ["rasp", kind.name(), "--format", "json"]
        .into_iter()
        .chain(edits.iter().copied())
        .map(OsString::from)
        .chain([file.as_os_str().to_owned()]);
    match crate::cli::run_with(args) {
        Ok(code) if code == ExitCode::SUCCESS || code == ExitCode::from(1) => None,
        Ok(_) => Some(String::new()),
        Err(error) => Some(format!("{error:#}")),
    }
}

fn is_outside(kind: Kind, job: &Job) -> bool {
    let real = Place::real(job);
    let is_linked = real.file != job.file || real.folder != job.folder;
    real.is_outside(kind)
        && (!is_linked
            || Place::of(job.folder.clone(), job.file.clone(), job.inside).is_outside(kind))
}

fn real(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(above), Some(name)) => real(above).join(name),
        _ => path.to_path_buf(),
    })
}

struct Place {
    folder: PathBuf,
    file: PathBuf,
    base: PathBuf,
    project: Option<Project>,
}

struct Project {
    root: PathBuf,
    tree: Tree,
    at_root: Arc<Home>,
}

impl Project {
    fn of(folder: &Path) -> Result<Self> {
        let root = crate::config::load(folder, None)?.root;
        let tree = Tree::new(&root, None)?;
        Ok(Self {
            at_root: tree.home(&root)?,
            root,
            tree,
        })
    }

    fn home(&self, file: &Path) -> Arc<Home> {
        let home = self.tree.home(file.parent().unwrap_or(&self.root));
        home.unwrap_or_else(|_| Arc::clone(&self.at_root))
    }

    fn vendored(&self) -> bool {
        self.at_root.config.files.vendored
    }

    fn excludes(&self, file: &Path) -> bool {
        crate::engine::is_excluded(&self.root, file, &self.home(file))
    }

    fn hides_python(&self, file: &Path) -> bool {
        self.at_root.excludes(file) && self.home(file).base == self.at_root.base
    }
}

impl Place {
    fn real(job: &Job) -> Self {
        let file = match (job.file.parent(), job.file.file_name()) {
            (Some(above), Some(name)) => real(above).join(name),
            _ => job.file.clone(),
        };
        Self::of(real(&job.folder), file, job.inside)
    }

    fn of(mut folder: PathBuf, file: PathBuf, inside: bool) -> Self {
        let is_inside = inside && file.starts_with(&folder);
        if inside && !is_inside {
            folder = file.parent().unwrap_or(&folder).to_path_buf();
        }
        let project = Project::of(&folder).ok();
        let base = match &project {
            Some(project) if !is_inside => project.root.clone(),
            _ => folder.clone(),
        };
        Self {
            folder,
            file,
            base,
            project,
        }
    }

    fn is_unformatted(&self) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        if crate::cli::formats_as_python(&self.file) {
            return self.is_python_skipped(project, Mode::Format, true);
        }
        let vendored = project.vendored();
        crate::engine::is_in_pruned_dir(&project.root, &self.file, vendored)
            || project.excludes(&self.file)
            || crate::engine::is_left_out(&project.root, &self.file, |builder| {
                _ = builder
                    .hidden(false)
                    .git_global(false)
                    .require_git(false)
                    .add_custom_ignore_filename(RASPIGNORE);
            })
    }

    fn is_outside(&self, kind: Kind) -> bool {
        let Some(project) = &self.project else {
            return false;
        };
        let (base, file) = (self.base.as_path(), self.file.as_path());
        let vendored = project.vendored();
        let by_git = crate::engine::is_in_pruned_dir(base, file, vendored);
        if kind != Kind::Lint {
            let spell = &project.at_root.config.spell;
            let follows = |own: Option<bool>| {
                kind != Kind::Spell || !own.or(spell.no_ignore).unwrap_or(false)
            };
            return by_git
                || project.excludes(file)
                || kind == Kind::Spell && project.home(file).is_left_out_of_spelling(file)
                || crate::engine::is_left_out(base, file, |builder| {
                    _ = builder
                        .standard_filters(false)
                        .ignore(follows(spell.no_ignore_dot))
                        .parents(follows(spell.no_ignore_parent))
                        .add_custom_ignore_filename(RASPIGNORE);
                });
        }
        if crate::cli::formats_as_python(file) {
            return self.is_python_skipped(project, Mode::Check, by_git);
        }
        if is_vendored(base, file, vendored)
            || project.excludes(file)
            || crate::engine::is_left_out(base, file, |builder| {
                _ = builder
                    .standard_filters(false)
                    .parents(true)
                    .add_custom_ignore_filename(RASPIGNORE);
            })
        {
            return true;
        }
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
        self.is_ignored(by_git)
    }

    fn is_python_skipped(&self, project: &Project, mode: Mode, by_git: bool) -> bool {
        let target = real(&self.file);
        let home = project.home(&target);
        is_vendored(&self.base, &self.file, project.vendored())
            || project.hides_python(&self.file)
            || project.excludes(&target)
            || mode == Mode::Format && crate::fmt::python_left_out(&home, &target).is_some()
            || crate::engine::is_left_out(&self.base, &self.file, |builder| {
                _ = builder
                    .standard_filters(false)
                    .parents(true)
                    .add_custom_ignore_filename(RASPIGNORE);
            })
            || self.is_excluded_by_ruff(mode, &project.at_root, || self.is_ignored(by_git))
            || !Arc::ptr_eq(&project.at_root, &home)
                && crate::python::sets_excludes(&home.config)
                && self.is_excluded_in_real_folder(mode, &home)
    }

    fn is_excluded_in_real_folder(&self, mode: Mode, home: &Home) -> bool {
        let base = real(&self.base);
        let file = self
            .file
            .strip_prefix(&self.base)
            .map_or_else(|_| self.file.clone(), |below| base.join(below));
        crate::python::is_left_out(mode, &base, &file, &home.config, || false)
    }

    fn has_blocks_excluded_by_ruff(&self) -> bool {
        self.project.as_ref().is_some_and(|project| {
            project.hides_python(&self.file)
                || self.is_excluded_by_ruff(Mode::Format, &project.at_root, || false)
        })
    }

    fn is_excluded_by_ruff(
        &self,
        mode: Mode,
        home: &Home,
        is_ignored: impl FnOnce() -> bool,
    ) -> bool {
        crate::python::is_left_out(mode, &self.base, &self.file, &home.config, is_ignored)
    }

    fn is_ignored(&self, by_git: bool) -> bool {
        crate::engine::is_left_out(&self.base, &self.file, |builder| {
            _ = builder
                .hidden(false)
                .git_ignore(by_git)
                .git_exclude(by_git)
                .git_global(by_git);
        })
    }
}

const RASPIGNORE: &str = ".raspignore";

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
    use std::io::{Error, ErrorKind};

    use super::{Saved, compare, differs_on_disk};

    #[test]
    fn what_the_command_line_finds_on_disk_is_said() {
        let said = |disk| differs_on_disk(&disk).unwrap_or_default();
        assert_eq!(said(Ok(b"a\n".to_vec())), "");
        assert_eq!(said(Err(Error::from(ErrorKind::NotFound))), "");
        assert!(said(Ok(b"\xe9\n".to_vec())).contains("not valid UTF-8"));
        let closed = said(Err(Error::from(ErrorKind::PermissionDenied)));
        assert!(closed.contains("cannot be read"), "{closed}");
    }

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
