use std::path::{Path, PathBuf};

use anyhow::Result;
use ignore::gitignore::Gitignore;

use super::{Choice, LogLevel, Prepared, Reports, Scan, Setup, WebFlags, lint_targets, selection};
use crate::engine::{self, Outcome, Request};
use crate::left_out::by::{self, Place, Reader};
use crate::{fmt, output, oxlint, python, tools};

const OXLINT_IGNORE_FILE: &str = ".eslintignore";
const NO_SCRIPT: &[u8] = b"\"number_of_files\": 0,";
const TAIL: usize = 512;

const fn not_listed(_: &Path, _: bool) -> Option<PathBuf> {
    None
}

fn by_ruff(path: &Path) -> Option<&'static str> {
    python::is_python(path).then_some(by::RUFF)
}

const PYTHON: Reader<'_> = Reader {
    follows_rasp: true,
    wants: &python::is_python,
    listed: &not_listed,
    passed_over: &by_ruff,
};

pub(super) fn checked(request: &Request<'_>, config: Option<&Path>, outcome: &Outcome) {
    if outcome.files_checked > 0 || !outcome.failed.is_empty() {
        return;
    }
    let place = Place {
        root: request.root,
        tree: request.tree,
        config,
        paths: &request.paths,
        only: request.only.as_ref(),
    };
    let reader = Reader {
        follows_rasp: true,
        wants: &|path| engine::name_skip(&engine::relative(request.root, path)).is_none(),
        listed: &not_listed,
        passed_over: &|_| None,
    };
    by::note(&place, &[reader]);
}

pub(super) fn linted(setup: &Setup, outcome: &Outcome) -> Result<()> {
    if outcome.files_checked > 0 || !outcome.failed.is_empty() || setup.stdin {
        return Ok(());
    }
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let targets = lint_targets(setup);
    let place = Place {
        root: &setup.root,
        tree: &setup.tree,
        config: None,
        paths: &targets,
        only: only.as_ref(),
    };
    let ignore_file = oxlint_ignore_file(setup);
    let rules = Gitignore::new(&ignore_file).0;
    let others = Reader {
        follows_rasp: false,
        wants: &|path| {
            !python::is_python(path) && (oxlint::is_lintable(path) || tools::linter(path).is_some())
        },
        listed: &|path, is_dir| {
            let is_listed = !is_dir
                && oxlint::is_lintable(path)
                && path.starts_with(rules.path())
                && rules.matched_path_or_any_parents(path, false).is_ignore();
            is_listed.then(|| ignore_file.clone())
        },
        passed_over: &|path| oxlint::is_lintable(path).then_some(by::OXLINT),
    };
    by::note(&place, &[PYTHON, others]);
    Ok(())
}

fn oxlint_ignore_file(setup: &Setup) -> PathBuf {
    let mut args = setup.extras.rest.iter().filter_map(|arg| arg.to_str());
    let mut given = None;
    while let Some(arg) = args.next() {
        if arg == "--ignore-path" {
            given = args.next();
        } else if let Some(file) = arg.strip_prefix("--ignore-path=") {
            given = Some(file);
        }
    }
    setup.cwd.join(given.unwrap_or(OXLINT_IGNORE_FILE))
}

impl Reports {
    pub(super) fn scripts_passed_over(&self, scan: &Scan) -> usize {
        let json = self.json.as_bytes();
        let tail = json.get(json.len().saturating_sub(TAIL)..).unwrap_or(json);
        let read_none = tail.windows(NO_SCRIPT.len()).any(|part| part == NO_SCRIPT);
        if read_none { scan.scripts } else { 0 }
    }
}

pub(super) fn formatted(
    prepared: &Prepared,
    flags: &WebFlags,
    report: &fmt::Report,
    python_ran: bool,
) -> Result<()> {
    if python_ran
        || report.files > 0
        || !report.failed.is_empty()
        || !prepared.unreadable.is_empty()
        || crate::left_out::any_was_read()
    {
        return Ok(());
    }
    let resolver = Choice::of(prepared, flags).resolver()?;
    let native = Reader {
        follows_rasp: true,
        wants: &|path| {
            !python::is_python(path)
                && fmt::has_formatter(path, &engine::relative(&prepared.root, path))
        },
        listed: &|path, is_dir| resolver.listed_in(path, is_dir),
        passed_over: &|_| None,
    };
    let place = Place {
        root: &prepared.root,
        tree: &prepared.tree,
        config: None,
        paths: &prepared.paths,
        only: prepared.only.as_ref(),
    };
    by::note(&place, &[PYTHON, native]);
    if (flags.list_different || flags.diff) && flags.level() >= LogLevel::Warn {
        output::tell_nothing()?;
    }
    Ok(())
}
