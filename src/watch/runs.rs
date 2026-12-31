use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::Result;
use serde::Deserialize;

use super::depends;
use super::findings::{Covered, Engine, Failure, Source};
use super::handover;
use super::python_files::{PythonFiles, Selection};
use super::{scratch, tree};
use crate::child::{self, Finished};
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::ToolFailure;
use crate::python;
use crate::skipped::Skipped;
use crate::style::plural;

const MOST_LINES_OF_AN_ERROR: usize = 3;
const MOST_FILES_OF_A_NOTE: usize = 5;
pub(super) const MOST_TRIES: usize = 4;
const NO_SUCH_PATH: &[u8] = b"rasp: no such path ";
const GO_SCRATCH: &str = "GOTMPDIR";

#[derive(Debug, Clone, Copy)]
pub(super) enum Target<'a> {
    Everything(&'a [PathBuf]),
    Files(&'a BTreeSet<PathBuf>),
}

#[derive(Debug)]
pub(super) struct Answer {
    pub(super) source: Source,
    pub(super) covered: Covered,
    pub(super) found: Vec<Diagnostic>,
    pub(super) failed: Vec<Failure>,
    pub(super) left_out: Vec<Failure>,
    pub(super) not_reached: BTreeMap<String, BTreeSet<String>>,
}

impl Answer {
    pub(super) fn narrow_failures(&mut self, root: &Path, names: &BTreeSet<String>) {
        for failure in &mut self.failed {
            let blamed: BTreeSet<String> = failure
                .message
                .split(|c: char| c.is_whitespace() || "`'\"(),;".contains(c))
                .map(|word| word.trim_end_matches([':', '.']))
                .filter_map(|word| {
                    let path = Path::new(word);
                    let name = crate::engine::relative(root, path);
                    names.contains(&name).then_some(name)
                })
                .collect();
            if !blamed.is_empty()
                && !blamed
                    .iter()
                    .any(|name| depends::is_config(Path::new(name)))
            {
                failure.files = Covered::Files(blamed);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Runner<'a> {
    pub(super) root: &'a Path,
    pub(super) named: &'a [PathBuf],
    pub(super) python: &'a Arc<PythonFiles>,
    pub(super) cancelled: &'a AtomicBool,
    pub(super) held: Option<&'a Mutex<BTreeSet<PathBuf>>>,
}

#[derive(Debug, Deserialize)]
struct Report {
    diagnostics: Vec<Diagnostic>,
    #[serde(default)]
    failed: Vec<ToolFailure>,
    #[serde(default)]
    skipped: Vec<Skipped>,
}

#[derive(Debug, Deserialize)]
struct Unused {
    check_name: String,
    description: String,
    severity: String,
    location: Location,
}

#[derive(Debug, Deserialize)]
struct Location {
    path: String,
    lines: Lines,
}

#[derive(Debug, Deserialize)]
struct Lines {
    begin: usize,
}

#[derive(Debug, Default)]
struct Said {
    unread: Vec<String>,
    notes: Vec<String>,
    errors: Vec<String>,
}

fn said(stderr: &[u8]) -> Said {
    let mut said = Said::default();
    for line in String::from_utf8_lossy(stderr).lines() {
        if let Some(note) = line.strip_prefix("warning: ") {
            if note.starts_with("skipped ") {
                said.unread.push(note.to_owned());
            } else {
                said.notes.push(note.to_owned());
            }
        } else if let Some(left) = line
            .strip_prefix("note: ")
            .filter(|note| note.starts_with(crate::keep::NOT_CHANGED))
        {
            said.notes.push(left.to_owned());
        } else if let Some(error) = line
            .strip_prefix("rasp: ")
            .or_else(|| line.strip_prefix("error: "))
        {
            said.errors.push(error.to_owned());
        } else if !line.trim().is_empty() && said.errors.is_empty() {
            said.errors.push(line.trim().to_owned());
        }
    }
    said
}

fn covers(target: Target<'_>, root: &Path) -> Covered {
    match target {
        Target::Everything(_) => Covered::Everything,
        Target::Files(files) => Covered::Files(
            files
                .iter()
                .map(|file| crate::engine::relative(root, file))
                .collect(),
        ),
    }
}

impl Runner<'_> {
    fn start(&self, args: &[&str], more: &[OsString]) -> Result<Option<Finished>> {
        #[cfg(test)]
        #[cfg(target_os = "linux")]
        if let Some(world) = super::wake_ups::world_at(self.root) {
            return Ok(world.run(args, more, self.cancelled));
        }
        #[cfg(all(test, unix, feature = "js", feature = "python"))]
        if let Some(world) = super::late::world(self.root) {
            return Ok(world.run(args, more, self.cancelled));
        }
        let mut command = child::rasp()?;
        _ = command
            .args(args)
            .args(more)
            .current_dir(dunce::simplified(self.root))
            .env("NO_COLOR", "1");
        for name in [
            "FORCE_COLOR",
            "CLICOLOR_FORCE",
            "GITHUB_ACTIONS",
            "GITHUB_STEP_SUMMARY",
            crate::cli::LINT_JSON,
        ] {
            _ = command.env_remove(name);
        }
        let scratch = scratch::folder()?;
        if std::env::var_os(GO_SCRATCH).is_none_or(|folder| folder.is_empty()) {
            _ = command.env(GO_SCRATCH, scratch.path());
        }
        Ok(child::run_unless(&mut command, self.cancelled)?)
    }

    fn on_files(&self, args: &[&str], files: &BTreeSet<PathBuf>) -> Result<Option<Finished>> {
        let list = handover::write(files)?;
        let finished = self.start(args, &[handover::argument(&list)]);
        if let Some(held) = self.held {
            let files = handover::held(&list, files);
            held.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(files);
        }
        finished
    }

    fn on(&self, args: &[&str], target: Target<'_>) -> Result<Option<Finished>> {
        match target {
            Target::Everything(paths) => {
                let paths: Vec<OsString> = paths
                    .iter()
                    .map(|path| dunce::simplified(path).as_os_str().to_owned())
                    .collect();
                self.start(args, &paths)
            }
            Target::Files(files) => {
                let mut files = files.clone();
                let mut tries = 0;
                loop {
                    let finished = self.on_files(args, &files)?;
                    tries += 1;
                    let Some(failed) = finished
                        .as_ref()
                        .filter(|finished| finished.status.code() == Some(2) && tries < MOST_TRIES)
                    else {
                        return Ok(finished);
                    };
                    let known = files.len();
                    files.retain(|file| file.exists());
                    let was_gone = memchr::memmem::find(&failed.stderr, NO_SUCH_PATH).is_some();
                    if files.is_empty() || (files.len() == known && !was_gone) {
                        return Ok(finished);
                    }
                }
            }
        }
    }

    fn picked(&self, files: &BTreeSet<PathBuf>) -> Option<BTreeSet<PathBuf>> {
        if !files.iter().any(|file| python::is_python(file)) {
            return Some(files.clone());
        }
        let is_selected = |selected: &BTreeSet<PathBuf>, file: &Path| {
            selected.contains(dunce::simplified(file)) || file.to_str().is_none()
        };
        let mut selection = self.python.selection();
        if let Selection::Only(selected, Some(asked)) = &selection
            && files.iter().any(|file| {
                python::is_python(file)
                    && !is_selected(selected, file)
                    && tree::has_changed_since(file, *asked)
            })
        {
            selection = self.python.ask_again();
        }
        let selected = match selection {
            Selection::All => return Some(files.clone()),
            Selection::Only(selected, _) => selected,
            Selection::Unknown(generation) => {
                let whole = Target::Everything(self.named);
                let asked = SystemTime::now();
                let Ok(finished) = self.on(&["lint", "--show-files"], whole) else {
                    return Some(files.clone());
                };
                let finished = finished?;
                if !finished.status.success() {
                    return Some(files.clone());
                }
                let selected = String::from_utf8_lossy(&finished.stdout)
                    .lines()
                    .map(|line| dunce::simplified(Path::new(line)).to_path_buf())
                    .collect();
                self.python.learn(generation, &selected, asked);
                selected
            }
        };
        Some(
            files
                .iter()
                .filter(|file| !python::is_python(file) || is_selected(&selected, file))
                .cloned()
                .collect(),
        )
    }

    pub(super) fn report(&self, engine: Engine, target: Target<'_>, fix: bool) -> Option<Answer> {
        let format = if engine == Engine::Lint {
            "--output-format=json"
        } else {
            "--format=json"
        };
        let mut args = vec![engine.name(), format];
        if fix {
            args.push("--fix");
        }
        if engine == Engine::Lint && cfg!(feature = "python") {
            args.push("--force-exclude");
        }
        let covered = covers(target, self.root);
        let answer = |found, failed| Answer {
            source: Source::of(engine),
            covered: covered.clone(),
            found,
            failed,
            left_out: Vec::new(),
            not_reached: BTreeMap::new(),
        };
        let failure = |message: String, certain: bool| Failure {
            message,
            certain,
            files: covered.clone(),
        };
        let picked = match target {
            Target::Files(files) if engine == Engine::Lint => Some(self.picked(files)?),
            _ => None,
        };
        if picked.as_ref().is_some_and(BTreeSet::is_empty) {
            return Some(answer(Vec::new(), Vec::new()));
        }
        let handed = picked.as_ref().map_or(target, Target::Files);
        let finished = match self.on(&args, handed) {
            Ok(finished) => finished?,
            Err(error) => {
                return Some(answer(
                    Vec::new(),
                    vec![failure(format!("{error:#}"), true)],
                ));
            }
        };
        let said = said(&finished.stderr);
        let mut failed: Vec<Failure> = said
            .unread
            .into_iter()
            .map(|message| failure(message, true))
            .chain(said.notes.into_iter().map(|note| failure(note, false)))
            .collect();
        let silent = finished.stdout.iter().all(u8::is_ascii_whitespace);
        if silent && finished.status.success() {
            return Some(answer(Vec::new(), failed));
        }
        let Ok(report) = serde_json::from_slice::<Report>(&finished.stdout) else {
            failed.push(failure(
                broken(engine.name(), &finished, &said.errors),
                true,
            ));
            return Some(answer(Vec::new(), failed));
        };
        let not_reached = not_reached(&report, self.root);
        failed.extend(
            report
                .failed
                .into_iter()
                .map(|tool| failure(tool.message, true)),
        );
        let refused = said
            .errors
            .iter()
            .any(|error| error.starts_with(crate::strict::REFUSED));
        let left_out = left_out(&report.skipped, &failed, refused);
        let is_told = failed.iter().chain(&left_out).any(|told| told.certain);
        if !is_told && finished.status.code().is_none_or(|code| code > 1) {
            failed.push(failure(
                broken(engine.name(), &finished, &said.errors),
                true,
            ));
        }
        Some(Answer {
            left_out,
            not_reached,
            ..answer(report.diagnostics, failed)
        })
    }

    pub(super) fn format(&self, files: &BTreeSet<PathBuf>) -> Option<Vec<Failure>> {
        let covered = covers(Target::Files(files), self.root);
        let told = |message: String, certain: bool| Failure {
            message,
            certain,
            files: covered.clone(),
        };
        let failure = |message: String| told(message, true);
        let picked = self.picked(files)?;
        if picked.is_empty() {
            return Some(Vec::new());
        }
        let mut args = vec!["fmt", "--log-level=error"];
        if cfg!(feature = "python") {
            args.push("--force-exclude");
        }
        Some(match self.on(&args, Target::Files(&picked)) {
            Err(error) => vec![failure(format!("{error:#}"))],
            Ok(finished) => {
                let finished = finished?;
                let said = said(&finished.stderr);
                let left: Vec<Failure> = said
                    .notes
                    .into_iter()
                    .filter(|note| note.starts_with(crate::keep::NOT_CHANGED))
                    .map(|note| told(note, false))
                    .collect();
                let has_left = finished.status.code() == Some(1) && !left.is_empty();
                let failed: Vec<Failure> = if finished.status.success() {
                    said.unread.into_iter().map(failure).collect()
                } else if !said.errors.is_empty() {
                    said.errors.into_iter().map(failure).collect()
                } else if has_left {
                    Vec::new()
                } else {
                    vec![failure(broken("fmt", &finished, &[]))]
                };
                failed.into_iter().chain(left).collect()
            }
        })
    }

    pub(super) fn deadcode(&self, unit: &crate::deadcode::Unit) -> Option<Answer> {
        let folder: Vec<OsString> = unit
            .folder
            .iter()
            .map(|folder| dunce::simplified(folder).as_os_str().to_owned())
            .collect();
        let mut args = vec!["deadcode", "--reporter=codeclimate"];
        if !unit.lang_is_found {
            args.extend(["--lang", unit.lang]);
        }
        let answer = |found, failed: Vec<String>| Answer {
            source: Source {
                engine: Engine::Deadcode,
                unit: unit.name.clone(),
            },
            covered: Covered::Everything,
            found,
            failed: failed
                .into_iter()
                .map(|message| Failure {
                    message,
                    certain: true,
                    files: Covered::Everything,
                })
                .collect(),
            left_out: Vec::new(),
            not_reached: BTreeMap::new(),
        };
        let finished = match self.start(&args, &folder) {
            Ok(finished) => finished?,
            Err(error) => return Some(answer(Vec::new(), vec![format!("{error:#}")])),
        };
        let said = said(&finished.stderr);
        let unused = serde_json::from_slice::<Vec<Unused>>(&finished.stdout);
        Some(match unused {
            Ok(unused) if finished.status.code().is_some_and(|code| code < 2) => {
                answer(unused.into_iter().map(diagnostic).collect(), said.unread)
            }
            _ => answer(
                Vec::new(),
                vec![broken("deadcode", &finished, &said.errors)],
            ),
        })
    }
}

fn not_reached(report: &Report, root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let broken = report
        .diagnostics
        .iter()
        .filter(|found| {
            found.severity == Severity::Error && crate::tools::stops_the_build(&found.rule)
        })
        .map(|found| found.path.as_str());
    let paths: BTreeSet<&str> = report
        .skipped
        .iter()
        .filter(|file| crate::tools::waits_for_the_build(&file.reason))
        .map(|file| file.path.as_str())
        .chain(broken)
        .collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let text = rasp_write::read_disk_to_string(root.join(path)).ok()?;
            let lines = text
                .lines()
                .map(|line| crate::rules::shown_line(line).trim().to_owned())
                .collect();
            Some((path.to_owned(), lines))
        })
        .collect()
}

fn left_out(skipped: &[Skipped], told: &[Failure], certain: bool) -> Vec<Failure> {
    let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in skipped.iter().filter(|file| !file.by_design) {
        let start = format!("skipped {}: ", file.path);
        if !told.iter().any(|told| told.message.starts_with(&start)) {
            reasons
                .entry(crate::skipped::kind(&file.reason))
                .or_default()
                .push(&file.path);
        }
    }
    reasons
        .into_iter()
        .map(|(reason, files)| {
            let rest = files.len().saturating_sub(MOST_FILES_OF_A_NOTE);
            let named = files
                .iter()
                .take(MOST_FILES_OF_A_NOTE)
                .copied()
                .collect::<Vec<_>>()
                .join(", ");
            let more = if rest == 0 {
                String::new()
            } else {
                format!(" and {rest} more")
            };
            Failure {
                message: format!(
                    "{} not checked: {named}{more} ({reason})",
                    plural(files.len(), "file")
                ),
                certain,
                files: Covered::Files(files.into_iter().map(str::to_owned).collect()),
            }
        })
        .collect()
}

fn diagnostic(unused: Unused) -> Diagnostic {
    let line = unused.location.lines.begin.max(1);
    Diagnostic {
        rule: format!("deadcode/{}", unused.check_name).into(),
        severity: if unused.severity == "major" {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: unused.location.path.into(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        message: unused.description.into(),
        source: None,
        fixable: false,
        unsafe_fix: false,
    }
}

fn broken(command: &str, finished: &Finished, errors: &[String]) -> String {
    let reason = if errors.is_empty() {
        finished.status.to_string()
    } else {
        errors
            .iter()
            .take(MOST_LINES_OF_AN_ERROR)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("; ")
    };
    format!("rasp {command} did not finish: {reason}")
}
