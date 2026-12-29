pub(crate) mod embedded;
mod fixes;
mod other;
mod shader;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::{Result, anyhow, bail};
use rasp_shell::{Formatter, Lang, Options, Refusal, Style};
use rayon::iter::Either;
use rayon::prelude::*;
use serde::Deserialize;

use super::lint_cache::{Dependency, Linted};
use super::managed::{Archive, Asset, Tool};
use super::shell_sources::{Library, Script};
use super::shell_stage::Stage;
use super::{Crashed, FileFailure, Found, run_bounded, run_tool, why_stopped};
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one shfmt flag read from rasp.toml"
)]
pub(crate) struct ShellFormat {
    indent: Option<u32>,
    #[serde(default)]
    binary_next_line: bool,
    #[serde(default)]
    switch_case_indent: bool,
    #[serde(default)]
    space_redirects: bool,
    #[serde(default)]
    keep_padding: bool,
    #[serde(default)]
    func_next_line: bool,
    #[serde(default)]
    simplify: bool,
    #[serde(default)]
    pub(super) minify: bool,
    language_dialect: Option<Dialect>,
}

#[derive(Debug, Clone, Copy, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Dialect {
    Auto,
    Bash,
    Posix,
    Mksh,
    Bats,
    Zsh,
}

impl Dialect {
    const fn lang(self) -> Option<Lang> {
        match self {
            Self::Auto => None,
            Self::Bash => Some(Lang::Bash),
            Self::Posix => Some(Lang::Posix),
            Self::Mksh => Some(Lang::Mksh),
            Self::Bats => Some(Lang::Bats),
            Self::Zsh => Some(Lang::Zsh),
        }
    }
}
use crate::diagnostic::{Fix, LineIndex, Severity};
use crate::fmt::{Left, LeftAlone};
use crate::skipped::{OTHER_LANGUAGE, SHADER, Skipped};

pub(crate) static SHELLCHECK: Tool = Tool {
    name: "shellcheck",
    version: "0.12.0",
    env: "RASP_SHELLCHECK",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.x86_64.tar.gz",
            sha256: "11b3672390576d2dc9d7172d52d51a90f917100b07e0f840a1a96bcc6bc9294e",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.aarch64.tar.gz",
            sha256: "67c620344c90f87fe229844d537bc45499c9e6bb93efeb136d0ccf05b6f51aed",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.x86_64.tar.gz",
            sha256: "5d7d970bb3b1f4bbc085bb832931732628969873df9e13678cd0204ab540fc65",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.aarch64.tar.gz",
            sha256: "c014f7e5f766d68c9ce6f2cd322f8c2b7e531dc7ad7f008b30ec76b6d606a307",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.zip",
            sha256: "42c9b96f4fe8a066c2895af28eb6ddfc95cc90ec17d0b7ddb8ced40237418507",
            archive: Archive::Zip,
            member: "shellcheck.exe",
        },
    ],
};

pub(crate) fn is_shell(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    matches!(ext, "sh" | "bash" | "ksh" | "mksh" | "bats")
}

static FORMATTER: LazyLock<Formatter> = LazyLock::new(Formatter::default);

impl ShellFormat {
    fn options(&self) -> Option<Options> {
        let Self {
            indent,
            binary_next_line,
            switch_case_indent,
            space_redirects,
            keep_padding,
            func_next_line,
            simplify,
            minify,
            language_dialect,
        } = *self;
        let options = Options {
            lang: language_dialect.and_then(Dialect::lang),
            simplify: simplify || minify,
            style: Style {
                indent: indent.map_or(0, |width| width as usize),
                binary_next_line,
                case_indent: switch_case_indent,
                space_redirects,
                keep_padding,
                func_next_line,
                block_next_line: false,
                minify,
            },
        };
        let is_set =
            indent.is_some() || language_dialect.is_some() || options != Options::default();
        is_set.then_some(options)
    }
}

fn no_shell_script(text: &str) -> Option<&'static str> {
    if shader::is_shader(text) {
        return Some(SHADER);
    }
    other::is_other_language(text).then_some(OTHER_LANGUAGE)
}

pub(crate) fn format(path: &Path, text: &str, options: &ShellFormat) -> Result<String> {
    if let Some(reason) = no_shell_script(text) {
        return LeftAlone::because(reason);
    }
    let options = options.options();
    let formatted = FORMATTER.ignores(path).and_then(|ignored| {
        if ignored {
            Ok(text.to_owned())
        } else {
            FORMATTER.format(path, text, options.as_ref())
        }
    });
    formatted.map_err(|refusal| match refusal {
        Refusal::Syntax(place) => {
            let error = format!("{}:{place}", path.display());
            let works_in_bash = with_a_first_line_for_bash(text)
                .is_some_and(|bash| FORMATTER.format(path, &bash, options.as_ref()).is_ok());
            if works_in_bash {
                anyhow!("{error}; {BASH_ADVICE}")
            } else {
                anyhow!(error)
            }
        }
        Refusal::Settings(reason) | Refusal::NoThread(reason) => anyhow!(reason),
        Refusal::Unsafe(reason) => Left(reason).into(),
    })
}

const BASH_ADVICE: &str = "the first line asks for a POSIX shell, so start the script with #!/usr/bin/env bash if it needs bash";

fn with_a_first_line_for_bash(text: &str) -> Option<String> {
    let (first, rest) = text.split_once('\n')?;
    let mut words = first.strip_prefix("#!")?.split_whitespace();
    let shell = words
        .next()
        .filter(|word| !word.ends_with("/env"))
        .or_else(|| words.next())?;
    (shell.rsplit('/').next() == Some("sh")).then(|| format!("#!/usr/bin/env bash\n{rest}"))
}

#[derive(Debug, Deserialize)]
struct Report {
    comments: Vec<Comment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    file: String,
    line: usize,
    end_line: usize,
    column: usize,
    end_column: usize,
    level: String,
    code: u32,
    message: String,
    fix: Option<CommentFix>,
}

#[derive(Debug, Deserialize)]
struct CommentFix {
    replacements: Vec<Replacement>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Replacement {
    line: usize,
    column: usize,
    end_line: usize,
    end_column: usize,
    #[serde(rename = "replacement")]
    text: String,
}

struct Indexed {
    path: PathBuf,
    text: String,
    index: LineIndex,
    script: OnceLock<fixes::Script>,
}

impl Indexed {
    fn read(path: &Path) -> Self {
        let text = rasp_write::own_utf8(path).unwrap_or_default();
        let index = LineIndex::new(&text);
        Self {
            path: path.to_path_buf(),
            text,
            index,
            script: OnceLock::new(),
        }
    }

    fn offset(&self, line: usize, column: usize) -> usize {
        let start = self.index.start_of(line).unwrap_or(self.text.len());
        let rest = self.text.get(start..).unwrap_or("");
        let before = column.saturating_sub(1);
        if rest.get(..before).is_some_and(str::is_ascii) {
            return start + before;
        }
        start
            + rest
                .char_indices()
                .nth(before)
                .map_or(rest.len(), |(at, _)| at)
    }
}

const GUESSED: [u32; 2] = [2086, 2223];

pub(super) const LEFT_OUT: &str =
    "SC2071 between variables, SC2086, SC2218, SC2223, SC2248, SC2317 to SC2320, SC2324 and SC2329";

pub(super) fn is_guessed(code: u32) -> bool {
    GUESSED.contains(&code)
}

pub(super) fn scripts(files: &[PathBuf]) -> Vec<PathBuf> {
    files
        .iter()
        .filter(|file| {
            !rasp_write::read(file)
                .is_ok_and(|text| shader::is_shader(&String::from_utf8_lossy(&text)))
        })
        .cloned()
        .collect()
}

const UNREADABLE: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Followed,
    Ignored,
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let (scripts, shaders): (Vec<Script>, Vec<Skipped>) = files.par_iter().partition_map(|file| {
        let bytes = rasp_write::own_file(file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let rel = crate::engine::relative(root, file);
        if shader::is_shader(&text) {
            Either::Right(Skipped::new(&rel, SHADER))
        } else {
            Either::Left(Script::new(rel, &text))
        }
    });
    if !scripts.is_empty() {
        drop(SHELLCHECK.binary()?);
    }
    let library = Library::new(root, scripts);
    let run = Run {
        root,
        alone: library.scripts.iter().map(|_| OnceLock::new()).collect(),
        stopped: Mutex::default(),
        slow: Mutex::default(),
        broken: Mutex::default(),
        refused: Mutex::default(),
        answered: AtomicBool::new(false),
        stage: library
            .can_be_staged()
            .then(|| Stage::new(root, &library))
            .flatten(),
        library,
    };
    let mut together = Vec::new();
    let all = 0..run.library.scripts.len();
    if run.stage.is_none() && run.library.fits_the_official_run() {
        run.lint(vec![all.collect()], &mut together);
        return run.finish(together, shaders);
    }
    let large = run.library.large_sources();
    run.lint(large.iter().map(|at| vec![*at]).collect(), &mut together);
    let rest = all.filter(|at| !large.contains(at));
    let batches = if run.stage.is_some() {
        run.library.staged_batches(&rest.collect::<Vec<_>>())
    } else {
        run.library.batches(rest)
    };
    run.lint(batches, &mut together);
    run.finish(together, shaders)
}

struct Run<'a> {
    root: &'a Path,
    library: Library,
    alone: Vec<OnceLock<Option<Linted>>>,
    stopped: Mutex<Causes>,
    slow: Mutex<Causes>,
    broken: Mutex<Option<anyhow::Error>>,
    refused: Mutex<Vec<anyhow::Error>>,
    answered: AtomicBool,
    stage: Option<Stage>,
}

const SMALLER: usize = 32;

#[derive(Default)]
struct Batch {
    found: Vec<Found>,
    alone: BTreeSet<usize>,
    smaller: Vec<Vec<usize>>,
}

impl Batch {
    fn of(found: Vec<Found>, alone: BTreeSet<usize>) -> Self {
        Self {
            found,
            alone,
            ..Self::default()
        }
    }
}

#[derive(Clone)]
struct Cause {
    reason: String,
    lasting: bool,
}

type Causes = BTreeMap<usize, Cause>;

impl Cause {
    fn of(error: anyhow::Error) -> Result<Self> {
        let stopped = error.downcast_ref::<crate::child::Stopped>();
        let lasting = stopped.is_some_and(|stopped| !stopped.ran_out_of_time());
        let reason = why_stopped(error)?;
        Ok(Self { reason, lasting })
    }
}

fn cause_of(causes: &Mutex<Causes>, at: usize) -> Option<Cause> {
    let causes = causes.lock().unwrap_or_else(PoisonError::into_inner);
    causes.get(&at).cloned()
}

fn remember(causes: &Mutex<Causes>, at: usize, cause: Cause) {
    let mut causes = causes.lock().unwrap_or_else(PoisonError::into_inner);
    drop(causes.insert(at, cause));
}

const REFUSED: usize = 64;

impl Run<'_> {
    fn lint(&self, mut batches: Vec<Vec<usize>>, together: &mut Vec<Found>) {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let mut again = BTreeSet::new();
        while !batches.is_empty() {
            let runs = run_bounded(std::mem::take(&mut batches), cores, |batch| {
                self.lint_batch(&batch)
            });
            for run in runs {
                match run {
                    Ok(run) => {
                        together.extend(run.found);
                        again.extend(run.alone);
                        batches.extend(run.smaller);
                    }
                    Err(_) => self.break_off(anyhow!("shellcheck panicked")),
                }
            }
        }
        self.settle(again);
    }

    fn finish(self, together: Vec<Found>, shaders: Vec<Skipped>) -> Result<Linted> {
        let broken = self.broken.into_inner();
        if let Some(error) = broken.unwrap_or_else(PoisonError::into_inner) {
            return Err(error);
        }
        let refused = self.refused.into_inner();
        let mut refused = refused.unwrap_or_else(PoisonError::into_inner);
        if !self.answered.into_inner()
            && let Some(error) = refused.pop()
        {
            return Err(error);
        }
        let mut linted = Linted {
            skipped: shaders,
            ..Linted::default()
        };
        let mut settled = HashSet::new();
        let library = self.library;
        for (script, links) in library.links(self.root) {
            let links = links.map_or_else(
                || vec![Dependency::unknown()],
                |links| links.into_iter().map(Dependency::real).collect(),
            );
            drop(linted.deps.insert(script.to_owned(), links));
        }
        for (script, alone) in library.scripts.iter().zip(self.alone) {
            if let Some(alone) = alone.into_inner().flatten() {
                linted.found.extend(alone.found);
                linted.failed.extend(alone.failed);
                linted.lasting.extend(alone.lasting);
                _ = settled.insert(script.rel.clone());
            }
        }
        linted.found.extend(
            together
                .into_iter()
                .filter(|found| !settled.contains(found.path.as_str())),
        );
        let mut configs = HashSet::new();
        linted.found.retain(|found| {
            library.is_script(&found.path)
                || configs.insert((
                    found.path.clone(),
                    (found.line, found.column),
                    found.message.clone(),
                ))
        });
        Ok(linted)
    }

    fn slow_source(&self, at: usize) -> Option<(usize, Cause)> {
        let slow = self
            .slow
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if slow.is_empty() {
            return None;
        }
        let sources = self.library.with_sources([at]);
        std::iter::once(at)
            .chain(sources)
            .find_map(|source| Some((source, slow.get(&source)?.clone())))
    }

    fn is_broken(&self) -> bool {
        let broken = self.broken.lock().unwrap_or_else(PoisonError::into_inner);
        broken.is_some()
    }

    fn is_settled(&self, at: usize) -> bool {
        self.alone.get(at).is_some_and(|run| run.get().is_some())
    }

    fn break_off(&self, error: anyhow::Error) {
        _ = self
            .broken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert(error);
    }

    fn refuse(&self, error: anyhow::Error) -> String {
        let reason = format!("{error:#}");
        let too_many = {
            let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
            refused.push(error);
            if refused.len() >= REFUSED && !self.answered.load(Ordering::Relaxed) {
                refused.pop()
            } else {
                None
            }
        };
        if let Some(error) = too_many {
            self.break_off(error);
        }
        reason
    }

    fn lint_batch(&self, batch: &[usize]) -> Batch {
        let (slow, members): (BTreeSet<usize>, Vec<usize>) = {
            let pending = batch.iter().copied().filter(|at| !self.is_settled(*at));
            let (slow, members): (Vec<usize>, Vec<usize>) =
                pending.partition(|at| self.slow_source(*at).is_some());
            (slow.into_iter().collect(), members)
        };
        if members.is_empty() || self.is_broken() {
            return Batch::of(Vec::new(), slow);
        }
        if members.len() > 1 && !self.fits_one_command(&members) {
            let (left, right) = members.split_at(members.len().div_euclid(2));
            let mut run = self.lint_batch(left);
            let other = self.lint_batch(right);
            run.found.extend(other.found);
            run.alone.extend(other.alone);
            run.alone.extend(slow);
            run.smaller.extend(other.smaller);
            return run;
        }
        let error = match self.check(&members, Flow::Followed) {
            Ok(found) => return Batch::of(found, slow),
            Err(error) => error,
        };
        if let (Ok(cause), [at]) = (Cause::of(error), members.as_slice()) {
            remember(&self.stopped, *at, cause);
        }
        if members.len() > SMALLER {
            return Batch {
                alone: slow,
                smaller: members.chunks(SMALLER).map(<[usize]>::to_vec).collect(),
                ..Batch::default()
            };
        }
        let inputs = self.library.with_sources(members.iter().copied());
        let mut again = self.library.sourced_among(&inputs);
        again.extend(members);
        again.extend(slow);
        Batch::of(Vec::new(), again)
    }

    fn settle(&self, mut pending: BTreeSet<usize>) {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        let sources: HashMap<usize, BTreeSet<usize>> = pending
            .iter()
            .map(|at| {
                let mut sources = self.library.with_sources([*at]);
                sources.retain(|source| source != at && pending.contains(source));
                (*at, sources)
            })
            .collect();
        while !pending.is_empty() {
            let waits_for = |at: &usize| {
                let sources = sources.get(at).into_iter().flatten();
                sources.filter(|source| pending.contains(source))
            };
            let in_a_circle = |at: &usize| {
                waits_for(at).all(|source| sources.get(source).is_some_and(|own| own.contains(at)))
            };
            let innermost: Vec<usize> = pending.iter().copied().filter(in_a_circle).collect();
            let known = |at: &usize| {
                waits_for(at).next().is_none() || cause_of(&self.stopped, *at).is_some()
            };
            let mut ready: Vec<usize> = innermost.iter().copied().filter(known).collect();
            if ready.is_empty() {
                ready = innermost;
            }
            for at in &ready {
                _ = pending.remove(at);
            }
            for run in run_bounded(ready, cores, |at| self.lint_alone(at)) {
                if run.is_err() {
                    self.break_off(anyhow!("shellcheck panicked"));
                }
            }
        }
    }

    fn lint_alone(&self, at: usize) {
        let Some(run) = self.alone.get(at) else {
            return;
        };
        if self.is_broken() {
            return;
        }
        _ = run.get_or_init(|| {
            if let Some((source, cause)) = self.slow_source(at) {
                let rel = self.rel(source);
                let reason = format!("it sources {rel}, and {}", cause.reason);
                return Some(self.without_data_flow(at, Cause { reason, ..cause }));
            }
            let cause = match cause_of(&self.stopped, at) {
                Some(cause) => Ok(cause),
                None => match self.check(&[at], Flow::Followed) {
                    Ok(found) => return Some(found.into()),
                    Err(error) => Cause::of(error),
                },
            };
            Some(match cause {
                Ok(cause) => {
                    self.answered.store(true, Ordering::Relaxed);
                    remember(&self.slow, at, cause.clone());
                    self.without_data_flow(at, cause)
                }
                Err(error) => self.failed(at, self.refuse(error)),
            })
        });
    }

    fn rel(&self, at: usize) -> String {
        let script = self.library.scripts.get(at);
        script.map_or_else(String::new, |script| script.rel.clone())
    }

    fn failed(&self, at: usize, reason: String) -> Linted {
        Linted {
            failed: vec![FileFailure {
                tool: SHELLCHECK.name,
                path: self.rel(at),
                reason,
            }],
            ..Linted::default()
        }
    }

    fn without_data_flow(&self, at: usize, cause: Cause) -> Linted {
        let Cause { reason, lasting } = cause;
        let Ok(found) = self.check(&[at], Flow::Ignored) else {
            return self.failed(at, reason);
        };
        let reason = format!(
            "{reason} while it followed the data flow, so only the rules that work without it ran; {LEFT_OUT} were left out"
        );
        let lasting = lasting.then(|| self.rel(at));
        Linted {
            found,
            lasting: lasting.into_iter().collect(),
            ..self.failed(at, reason)
        }
    }

    fn fits_one_command(&self, batch: &[usize]) -> bool {
        let batch = batch.iter().copied();
        let inputs = if self.stage.is_some() {
            batch.collect()
        } else {
            self.library.with_all_it_may_source(batch)
        };
        self.library.fits_one_command(&inputs)
    }

    fn check_staged(&self, stage: &Stage, batch: &[usize], flow: Flow) -> Result<Vec<Comment>> {
        let inputs: BTreeSet<usize> = batch.iter().copied().collect();
        let is_script = |path: &str| !self.library.found_by(&inputs, [path]).is_empty();
        let mut args = arguments(&self.library, &inputs, flow);
        args.insert(1, "--external-sources".to_owned());
        let limits = crate::child::Limits::per_batch(batch.len());
        let mut comments = comments(&stage.run(&args, limits)?)?;
        for comment in &mut comments {
            if comment.code == 1091
                && let Some(message) = as_if_not_named(&comment.message, is_script)
            {
                comment.message = message;
            }
            if let Some(config) = stage.original(&comment.file) {
                comment.message = comment.message.replace(&comment.file, &config);
                comment.file = config;
            }
        }
        Ok(comments)
    }

    fn check_with_sources(&self, batch: &[usize], flow: Flow) -> Result<Vec<Comment>> {
        let library = &self.library;
        let mut inputs = library.with_all_it_names(batch.iter().copied());
        loop {
            if !library.fits_one_command(&inputs) {
                let reason = "it sources more scripts than one command can name";
                return Err(Crashed(reason.to_owned()).into());
            }
            let output = run_tool(
                &SHELLCHECK,
                &arguments(library, &inputs, flow),
                None,
                Some(self.root),
                crate::child::Limits::per_batch(inputs.len()),
            )?;
            let comments = comments(&output)?;
            let missed: Vec<usize> = library
                .reached_by(
                    &inputs,
                    comments
                        .iter()
                        .filter_map(|comment| Some((&*comment.file, unfollowed(comment)?))),
                )
                .difference(&inputs)
                .copied()
                .collect();
            if missed.is_empty() {
                return Ok(comments);
            }
            inputs.extend(library.with_all_it_may_source(missed));
        }
    }

    fn check(&self, batch: &[usize], flow: Flow) -> Result<Vec<Found>> {
        let library = &self.library;
        let comments = match &self.stage {
            Some(stage) => {
                let comments = self.check_staged(stage, batch, flow)?;
                let mut missed = comments.iter().filter_map(unfollowed);
                if missed.any(|path| library.is_script_on_disk(path)) {
                    self.check_with_sources(batch, flow)?
                } else {
                    comments
                }
            }
            None => self.check_with_sources(batch, flow)?,
        };
        self.answered.store(true, Ordering::Relaxed);
        let wanted: BTreeSet<&str> = batch
            .iter()
            .filter_map(|at| Some(library.scripts.get(*at)?.rel.as_str()))
            .collect();
        let mut sources: HashMap<String, Indexed> = HashMap::new();
        Ok(comments
            .into_iter()
            .filter(|comment| {
                wanted.contains(comment.file.as_str()) || !library.is_script(&comment.file)
            })
            .filter(|comment| flow == Flow::Followed || !is_guessed(comment.code))
            .map(|comment| {
                let source = sources
                    .entry(comment.file.clone())
                    .or_insert_with(|| Indexed::read(&self.root.join(&comment.file)));
                found(source, comment)
            })
            .collect())
    }
}

fn as_if_not_named(message: &str, is_script: impl Fn(&str) -> bool) -> Option<String> {
    let reason = message.strip_prefix("Not following: ")?;
    let path = if reason.starts_with("<stdin>: ") {
        "-"
    } else {
        let (path, reason) = reason.rsplit_once(": openBinaryFile: ")?;
        let named = path.trim_end_matches('/');
        if named != path && reason.contains("Not a directory") && is_script(named) {
            return None;
        }
        path
    };
    Some(format!(
        "Not following: {path} was not specified as input (see shellcheck -x)."
    ))
}

fn unfollowed(comment: &Comment) -> Option<&str> {
    if comment.code != 1091 {
        return None;
    }
    comment
        .message
        .strip_prefix("Not following: ")?
        .split_once(" was not specified as input")
        .map(|(path, _)| path)
}

fn arguments(library: &Library, inputs: &BTreeSet<usize>, flow: Flow) -> Vec<String> {
    let mut args = vec!["--format=json1".to_owned()];
    if flow == Flow::Ignored {
        args.push("--extended-analysis=false".to_owned());
    }
    args.push("--".to_owned());
    args.extend(
        inputs
            .iter()
            .filter_map(|at| Some(library.scripts.get(*at)?.rel.clone())),
    );
    args
}

fn comments(output: &std::process::Output) -> Result<Vec<Comment>> {
    if output
        .status
        .code()
        .is_none_or(|code| code < 0 || code == UNREADABLE)
    {
        return Err(Crashed(super::reason(output)).into());
    }
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("shellcheck failed: {}", super::reason(output));
    }
    serde_json::from_slice(&output.stdout)
        .map(|report: Report| report.comments)
        .ok()
        .filter(|comments: &Vec<Comment>| output.status.success() || !comments.is_empty())
        .ok_or_else(|| Crashed(super::reason(output)).into())
}

fn found(source: &Indexed, comment: Comment) -> Found {
    let severity = match comment.level.as_str() {
        "error" | "warning" => Severity::Error,
        _ => Severity::Warn,
    };
    let start = source.offset(comment.line, comment.column);
    let end = source.offset(comment.end_line, comment.end_column);
    let safe = |_: &_| {
        let script = source
            .script
            .get_or_init(|| fixes::Script::new(&source.path, &source.text));
        script.keeps_meaning(comment.code, &source.text, start, end)
            && !other::is_other_language(&source.text)
    };
    let fixes = comment.fix.filter(safe).map_or_else(Vec::new, |fix| {
        fix.replacements
            .into_iter()
            .map(|r| Fix {
                start: source.offset(r.line, r.column),
                end: source.offset(r.end_line, r.end_column),
                replacement: r.text,
            })
            .collect()
    });
    Found {
        rule: format!("shellcheck/SC{}", comment.code).into(),
        severity,
        path: comment.file.into(),
        line: comment.line,
        column: comment.column,
        end_line: comment.end_line,
        end_column: comment.end_column,
        message: comment.message.into(),
        has_fix: false,
        fixes,
    }
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;
    use std::time::Instant;

    use super::{Indexed, as_if_not_named};

    fn counted(line: &str, column: usize) -> usize {
        let mut places = line.char_indices().map(|(at, _)| at);
        places.nth(column - 1).unwrap_or(line.len())
    }

    #[test]
    fn many_places_on_one_long_line_are_found_without_counting_characters() {
        let long = "x=$y; ".repeat(40_000);
        let mixed = "\u{fc}x \u{1f600}y";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.sh");
        std::fs::write(&path, format!("{long}\n{mixed}")).unwrap();
        let script = Indexed::read(&path);
        for column in 1..9 {
            let place = script.offset(2, column);
            assert_eq!(place, long.len() + 1 + counted(mixed, column), "{column}");
        }
        assert_eq!(script.offset(3, 1), long.len() + 1 + mixed.len());
        let columns = || (long.len() - 200..long.len()).map(|at| at + 1);
        let start = Instant::now();
        let found: Vec<usize> = columns().map(|column| script.offset(1, column)).collect();
        let taken = start.elapsed();
        let start = Instant::now();
        let expected: Vec<usize> = columns()
            .map(|column| counted(black_box(&long), column))
            .collect();
        let by_counting = start.elapsed();
        assert_eq!(found, expected);
        assert!(taken * 2 < by_counting, "{taken:?} {by_counting:?}");
    }

    #[test]
    fn an_absent_source_reads_as_one_that_was_not_named() {
        for reason in [
            "does not exist (No such file or directory)",
            "inappropriate type (is a directory)",
            "permission denied (Permission denied)",
        ] {
            assert_eq!(
                as_if_not_named(
                    &format!("Not following: ./a: b.sh: openBinaryFile: {reason}"),
                    |_| true
                )
                .as_deref(),
                Some("Not following: ./a: b.sh was not specified as input (see shellcheck -x).")
            );
        }
        assert_eq!(
            as_if_not_named(
                "Not following: <stdin>: hGetContents: inappropriate type (Is a directory)",
                |_| true
            )
            .as_deref(),
            Some("Not following: - was not specified as input (see shellcheck -x).")
        );
        for same in [
            "Not following: a source loop.",
            "Not following: ./b.sh/: openBinaryFile: inappropriate type (Not a directory)",
        ] {
            assert_eq!(as_if_not_named(same, |path| path == "./b.sh"), None);
        }
        let outside =
            "Not following: /etc/x/: openBinaryFile: inappropriate type (Not a directory)";
        assert_eq!(
            as_if_not_named(outside, |_| false).as_deref(),
            Some("Not following: /etc/x/ was not specified as input (see shellcheck -x).")
        );
    }
}
