use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Result;

use super::{
    Files, Gone, Opened, Prepared, Reports, Ruff, Scan, Setup, UnreadSetups, WebFlags, combine,
    engine_args, engine_reports, format_web, json_for, open, set_up, show_lint,
};
use crate::crash;
use crate::diagnostic::Diagnostic;
use crate::memory::{self, Memory};
use crate::{fmt, output, oxlint, python, tools};

pub(super) enum Python {
    Nothing,
    Fresh(Box<python::Invocation>),
    Known(u8, Vec<Diagnostic>, Vec<String>),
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
    if opened.root != opened.cwd {
        return None;
    }
    Memory::of(command, args, &opened.root, &opened.config)
}

pub(super) fn lint(raw: &[OsString], whole: bool) -> Result<ControlFlow<ExitCode, Setup>> {
    let opened = open(raw.to_vec())?;
    let memory = memory_of(&opened, memory::Command::Lint, raw).filter(|_| whole);
    if memory.is_some() {
        start_threads(&opened.extras.rest)?;
    }
    if let Some(answer) = memory.as_ref().and_then(Memory::recall) {
        return repeat_lint(&opened.known()?, answer).map(ControlFlow::Break);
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
        return repeat_format(opened.known()?, flags, answer, started).map(ControlFlow::Break);
    }
    set_up(opened, Gone::Format, memory).map(ControlFlow::Continue)
}

pub(super) fn remember_lint(reports: &mut Reports, scan: &Scan, scripts: bool) {
    let Some((memory, trail, reach)) = reports.recall.take() else {
        return;
    };
    let Some((found, failed)) = &reports.python else {
        return;
    };
    let unreadable = |finding: &Diagnostic| finding.rule == UNREADABLE;
    if !rasp_crash::crashes().is_empty()
        || reports.python_code > 1
        || !failed.is_empty()
        || found.iter().any(unreadable)
        || !memory::holds_all(&trail, &scan.external)
        || !memory.sees_workflows(&trail)
    {
        return;
    }
    let Some(said) = python::repeatable_warnings() else {
        return;
    };
    let code = reports.python_code;
    if let Some(answer) = memory::Linted::new(code, found, scan, scripts, said) {
        _ = memory.keep(trail, &reach, &answer);
    }
}

pub(super) fn say(said: &[String]) -> Result<()> {
    crash::once("said before", || {
        let mut err = std::io::stderr().lock();
        for line in said {
            writeln!(err, "{line}")?;
        }
        Ok(())
    })
}

fn start_threads(rest: &[OsString]) -> Result<()> {
    let is_count = |arg: &OsString| arg.to_string_lossy().starts_with("--threads");
    if !rest.iter().any(is_count) {
        return oxlint::start_default_threads();
    }
    oxlint::parse(&script_args(rest)).map_or(Ok(()), |script| script.start_threads())
}

fn script_args(rest: &[OsString]) -> Vec<OsString> {
    json_for(&engine_args(rest).1, "--format")
}

fn repeat_lint(setup: &Setup, mut answer: memory::Linted) -> Result<ExitCode> {
    let started = Instant::now();
    if !setup.home.config.files.vendored {
        oxlint::skip_vendored();
    }
    let script = if answer.scripts {
        match oxlint::parse(&script_args(&setup.extras.rest)) {
            Ok(script) => Some(script),
            Err(rejected) => return Ok(rejected.report()),
        }
    } else {
        None
    };
    let found = answer.take_findings();
    let python = Python::Known(answer.code, found, answer.said);
    let scan = Scan {
        external: answer.external,
        checked: answer.checked,
        python: answer.python_files,
        scripts: answer.script_files,
        nested: false,
    };
    UnreadSetups::of(setup, script.as_ref(), true).name_after(|| {
        let reports = engine_reports(setup, &scan, python, script)?;
        show_lint(setup, started, &scan, Vec::new(), reports)
    })
}

pub(super) fn remember_format(
    prepared: Prepared,
    ruff: Ruff,
    codes: &[u8],
    mut selected: Vec<PathBuf>,
    (reach, blocks): (python::Reach, python::BlockKeys),
) {
    if !rasp_crash::crashes().is_empty() {
        return;
    }
    let repeatable = ruff.captured.as_ref().map_or(codes.is_empty(), |captured| {
        captured.repeatable && codes == [captured.code]
    });
    let (true, Some(said), Some((memory, trail))) =
        (repeatable, python::repeatable_warnings(), prepared.memory)
    else {
        return;
    };
    let sizes = trail.sizes();
    let mut held = true;
    selected.retain(|path| {
        let size = sizes.get(path.as_os_str());
        held &= size.is_some();
        fmt::may_format(&prepared.root, path)
            || tools::linter(path).is_some()
            || size.is_none_or(|size| *size > crate::skipped::MAX_BYTES)
    });
    if !held {
        return;
    }
    let answer = memory::Formatted {
        said,
        paths: prepared.paths,
        overrides: prepared.overrides,
        captured: ruff.captured,
        others: ruff.others,
        selected,
        blocks,
    };
    _ = memory.keep(trail, &reach, &answer);
}

fn repeat_format(
    setup: Setup,
    flags: &WebFlags,
    answer: memory::Formatted,
    started: Instant,
) -> Result<ExitCode> {
    say(&answer.said)?;
    let ruff_args = setup.extras.rest;
    let files = Files {
        selected: Some(answer.selected),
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
    let (web, _) = format_web(&prepared, flags, None, Some(&ruff), files)?;
    Ok(combine(&[code, web]))
}
