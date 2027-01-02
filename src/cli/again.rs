use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::ops::ControlFlow;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Result;

use super::{
    DENY_WARNINGS, Files, Gone, Opened, Picked, Prepared, Reports, Ruff, Scan, Setup, UnreadSetups,
    WebFlags, combine, engine_args, engine_reports, format_web, json_for, open, set_up, show_lint,
};
use crate::crash;
use crate::diagnostic::Diagnostic;
use crate::memory::{self, Memory, Record};
use crate::{fmt, left_out, output, oxlint, python, tools};

pub(super) enum Python {
    Nothing,
    Fresh(Box<python::Invocation>),
    Known(Box<Known>),
}

pub(super) struct Known {
    pub(super) code: u8,
    pub(super) found: Vec<Diagnostic>,
    pub(super) said: Vec<String>,
    pub(super) checked: usize,
    pub(super) left_out: left_out::State,
}

impl From<Option<python::Invocation>> for Python {
    fn from(invocation: Option<python::Invocation>) -> Self {
        invocation.map_or(Self::Nothing, |invocation| {
            Self::Fresh(Box::new(invocation))
        })
    }
}

const UNREADABLE: &str = "ruff/E902";

fn memory_of(opened: &Opened, command: memory::Command, args: &[OsString]) -> Option<Memory> {
    if opened.root != opened.cwd || crate::config::named().is_some() {
        return None;
    }
    Memory::of(command, args, &opened.root, &opened.home.config)
}

pub(super) fn lint(raw: &[OsString], whole: bool) -> Result<ControlFlow<ExitCode, Setup>> {
    let mut opened = open(raw.to_vec())?;
    let given = opened.extras.rest.split(|arg| arg == "--").next();
    let is_given = given.is_some_and(|given| given.iter().any(|arg| arg == DENY_WARNINGS));
    if opened.home.config.lint.deny_warnings && !is_given {
        opened.extras.rest.insert(0, DENY_WARNINGS.into());
    }
    crate::rules::chosen::follow(&opened.tree, &opened.root, &opened.cwd, &opened.extras.rest);
    let memory = memory_of(&opened, memory::Command::Lint, raw).filter(|_| whole);
    if memory.is_some() {
        start_threads(&opened.extras.rest)?;
    }
    if let Some(answer) = memory.as_ref().and_then(Memory::recall) {
        return repeat_lint(&opened.known(), answer).map(ControlFlow::Break);
    }
    set_up(opened, Gone::Lint, memory).map(ControlFlow::Continue)
}

pub(super) fn format(
    command: &[OsString],
    rest: Vec<OsString>,
    flags: &WebFlags,
) -> Result<ControlFlow<ExitCode, Setup>> {
    let started = Instant::now();
    let opened = open(rest)?;
    let memory = memory_of(&opened, memory::Command::Format, command);
    if let Some(answer) = memory.as_ref().and_then(Memory::recall) {
        return repeat_format(opened.known(), flags, answer, started).map(ControlFlow::Break);
    }
    set_up(opened, Gone::Format, memory).map(ControlFlow::Continue)
}

pub(super) fn remember_lint(
    reports: &mut Reports,
    scan: &Scan,
    scripts: bool,
) -> Option<impl FnOnce() -> Option<Record> + Send + use<>> {
    let (memory, trail, reach) = reports.recall.take()?;
    let (found, failed) = reports.python.as_ref()?;
    let unreadable = |finding: &Diagnostic| finding.rule == UNREADABLE;
    if !rasp_crash::crashes().is_empty()
        || reports.python_code > 1
        || !failed.is_empty()
        || found.iter().any(unreadable)
        || !memory::holds_all(&trail, &scan.external)
        || !memory.sees_workflows(&trail)
    {
        return None;
    }
    let said = python::repeatable_warnings()?;
    let code = reports.python_code;
    let answer = memory::Linted::new((code, found), scan, scripts, said, reports.python_checked)?;
    Some(move || memory.record(trail, &reach, &answer, answer.size()))
}

pub(super) fn say(said: &[String]) -> Result<()> {
    crash::once("said before", || {
        let mut err = rasp_write::stderr().lock();
        for line in said {
            writeln!(err, "{line}")?;
        }
        Ok(())
    })
}

fn start_threads(rest: &[OsString]) -> Result<()> {
    let is_count = |arg: &OsString| arg.to_string_lossy().starts_with("--threads");
    if !rest.iter().any(is_count) {
        return Ok(rasp_write::start_workers(None)?);
    }
    oxlint::invocation(&script_args(rest)).map_or(Ok(()), |script| script.start_threads())
}

fn script_args(rest: &[OsString]) -> Vec<OsString> {
    json_for(&engine_args(rest).1, "--format")
}

fn repeat_lint(setup: &Setup, mut answer: memory::Linted) -> Result<ExitCode> {
    let started = Instant::now();
    oxlint::leave_out(setup.home.config.files.vendored);
    let script = if answer.scripts {
        match oxlint::invocation(&script_args(&setup.extras.rest)) {
            Ok(script) => Some(script),
            Err(rejected) => return Ok(rejected.report()),
        }
    } else {
        None
    };
    let found = answer.take_findings();
    let python = Python::Known(Box::new(Known {
        code: answer.code,
        found,
        said: answer.said,
        checked: answer.python_checked,
        left_out: answer.left_out,
    }));
    let scan = Scan {
        external: answer.external,
        beside_python: answer.beside_python,
        scripts: answer.script_files,
        nested: false,
    };
    UnreadSetups::of(setup, script.as_ref(), true).name_after(|| {
        let reports = engine_reports(setup, &scan, python, script)?;
        show_lint(setup, started, &scan, Vec::new(), reports)
    })
}

pub(super) fn with_left_out(record: Record) -> Option<Record> {
    record.with(&left_out::State::now())
}

pub(super) fn remember_format(
    prepared: &mut Prepared,
    codes: &[u8],
    selected: Option<Picked>,
    known: Option<((python::Reach, python::BlockKeys), &Ruff)>,
) -> Option<impl FnOnce() -> Option<Record> + Send + use<>> {
    let Picked {
        files: mut selected,
        passed_by,
    } = selected?;
    let ((reach, blocks), ruff) = known?;
    if !rasp_crash::crashes().is_empty() {
        return None;
    }
    let repeatable = ruff.captured.as_ref().map_or(codes.is_empty(), |captured| {
        captured.repeatable && codes == [captured.code]
    });
    if !repeatable {
        return None;
    }
    let said = python::repeatable_warnings()?;
    let (memory, trail) = prepared.memory.take()?;
    let root = prepared.root.clone();
    let mut answer = memory::Formatted {
        said,
        paths: prepared.paths.clone(),
        overrides: prepared.overrides.clone(),
        captured: ruff.captured.clone(),
        others: ruff.others,
        selected: Vec::new(),
        passed_by,
        blocks,
    };
    Some(move || {
        let sizes = trail.sizes();
        let mut held = true;
        selected.retain(|path| {
            let size = sizes.get(path.as_os_str());
            held &= size.is_some();
            fmt::may_format(&root, path)
                || tools::linter(path).is_some()
                || size.is_none_or(|size| *size > crate::skipped::MAX_BYTES)
        });
        drop(sizes);
        if !held {
            return None;
        }
        answer.selected = selected;
        memory.record(trail, &reach, &answer, 0)
    })
}

fn repeat_format(
    setup: Setup,
    flags: &WebFlags,
    (answer, left_out): (memory::Formatted, left_out::State),
    started: Instant,
) -> Result<ExitCode> {
    say(&answer.said)?;
    left_out.restore();
    let ruff_args = setup.extras.rest;
    let files = Files {
        selected: Some(Picked {
            files: answer.selected,
            passed_by: answer.passed_by,
        }),
        begun: None,
        taken: HashSet::new(),
        blocks: python::Blocks::known(answer.blocks, &ruff_args, &answer.overrides),
    };
    let prepared = Prepared {
        root: setup.root,
        tree: setup.tree,
        home: setup.home,
        paths: answer.paths,
        only: None,
        invocation: None,
        ruff_args,
        overrides: answer.overrides,
        unreadable: Vec::new(),
        walked: None,
        memory: None,
    };
    let duration = started.elapsed();
    let ruff = Ruff {
        others: answer
            .others
            .map(|others| output::Others { duration, ..others }),
        captured: answer.captured,
        unexplained: false,
    };
    let code = ruff.captured.as_ref().map_or(0, |captured| captured.code);
    let web = format_web(&prepared, flags, None, Some(&ruff), files)?;
    Ok(combine(&[code, web]))
}
