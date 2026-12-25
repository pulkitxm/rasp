use std::cell::Cell;
use std::io::{self, Write};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;
use colored::Colorize;
use log::{Level, LevelFilter};
use ruff_linter::logging::LogLevel;

static SAID: Mutex<Option<Vec<String>>> = Mutex::new(Some(Vec::new()));
const DEBUG_BUILD: &str = "Detected debug build";
const ABOUT_CONTENT: [&str; 3] = [
    "ruff_linter::noqa",
    "ruff_workspace",
    "ruff::commands::format",
];

fn follows_from_the_files(record: &log::Record<'_>) -> bool {
    record.level() == Level::Warn
        && ABOUT_CONTENT.iter().any(|module| {
            record
                .target()
                .strip_prefix(module)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
        })
}

fn note(record: &log::Record<'_>, shown: bool) {
    let text = record.args().to_string();
    if cfg!(debug_assertions) && text.contains(DEBUG_BUILD) {
        return;
    }
    let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
    if !follows_from_the_files(record) {
        *said = None;
    } else if let Some(said) = said.as_mut().filter(|_| shown) {
        said.push(text);
    }
}

static REHEARSED: Mutex<(bool, Vec<String>)> = Mutex::new((false, Vec::new()));

pub(crate) fn rehearse(on: bool) {
    let mut rehearsed = REHEARSED.lock().unwrap_or_else(PoisonError::into_inner);
    rehearsed.0 = on;
    if on {
        rehearsed.1.clear();
    }
}

pub(crate) fn is_rehearsing() -> bool {
    REHEARSED.lock().unwrap_or_else(PoisonError::into_inner).0
}

fn is_told_elsewhere(record: &log::Record<'_>) -> bool {
    let mut rehearsed = REHEARSED.lock().unwrap_or_else(PoisonError::into_inner);
    let (is_on, told) = &mut *rehearsed;
    if *is_on {
        if record.level() == Level::Warn {
            told.push(record.args().to_string());
        }
        return record.level() != Level::Warn;
    }
    if told.is_empty() {
        return false;
    }
    let text = record.args().to_string();
    let known = told.iter().position(|told| *told == text);
    known.map(|known| told.swap_remove(known)).is_some()
}

thread_local! {
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
    static REPEATS: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn repeating<T>(run: impl FnOnce() -> T) -> T {
    REPEATS.set(true);
    let done = run();
    REPEATS.set(false);
    done
}

pub(crate) fn warnings() -> usize {
    WARNINGS.get()
}

pub fn repeatable_warnings() -> Option<Vec<String>> {
    SAID.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn set_up_logging(level: LogLevel) -> Result<()> {
    let shown = level > LogLevel::Quiet;
    fern::Dispatch::new()
        .format(|out, message, record| match record.level() {
            Level::Error => out.finish(format_args!(
                "{}{} {}",
                "error".red().bold(),
                ":".bold(),
                message
            )),
            Level::Warn => out.finish(format_args!(
                "{}{} {}",
                "warning".yellow().bold(),
                ":".bold(),
                message
            )),
            Level::Info | Level::Debug | Level::Trace => out.finish(format_args!(
                "{}[{}][{}] {}",
                jiff::Zoned::now().strftime("[%Y-%m-%d][%H:%M:%S]"),
                record.target(),
                record.level(),
                message
            )),
        })
        .level(match level {
            LogLevel::Default => LevelFilter::Info,
            LogLevel::Verbose => LevelFilter::Debug,
            LogLevel::Quiet | LogLevel::Silent => LevelFilter::Warn,
        })
        .level_for("globset", LevelFilter::Warn)
        .level_for("ty_python_semantic", LevelFilter::Warn)
        .level_for("salsa", LevelFilter::Warn)
        .chain(fern::Output::call(move |record| {
            if record.level() <= Level::Warn {
                WARNINGS.set(WARNINGS.get() + 1);
            }
            if REPEATS.get() || is_told_elsewhere(record) {
                return;
            }
            if record.level() <= Level::Warn {
                note(record, shown);
            }
            if shown {
                writeln!(io::stderr().lock(), "{}", record.args()).ok();
            }
        }))
        .apply()?;
    Ok(())
}
