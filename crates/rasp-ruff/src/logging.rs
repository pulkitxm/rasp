use std::cell::{Cell, RefCell};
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

pub(crate) struct Line {
    text: String,
    level: Level,
    repeatable: bool,
    shown: bool,
}

impl Line {
    fn of(record: &log::Record<'_>, shown: bool) -> Self {
        Self {
            text: record.args().to_string(),
            level: record.level(),
            repeatable: follows_from_the_files(record),
            shown,
        }
    }

    pub(crate) fn say(self) {
        if self.shown && crate::linked::is_news(self.level, || self.text.clone()) {
            writeln!(io::stderr().lock(), "{}", self.text).ok();
        }
        if cfg!(debug_assertions) && self.text.contains(DEBUG_BUILD) {
            return;
        }
        let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.repeatable {
            *said = None;
        } else if let Some(said) = said.as_mut().filter(|_| self.shown) {
            said.push(self.text);
        }
    }
}

pub(crate) fn holding<R>(work: impl FnOnce() -> R) -> (R, Vec<Line>) {
    let outer = HELD.replace(Some(Vec::new()));
    let result = work();
    (result, HELD.replace(outer).unwrap_or_default())
}

thread_local! {
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
    static HELD: RefCell<Option<Vec<Line>>> = const { RefCell::new(None) };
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
                let line = Line::of(record, shown);
                let line = HELD.with_borrow_mut(|held| match held {
                    Some(held) => {
                        held.push(line);
                        None
                    }
                    None => Some(line),
                });
                if let Some(line) = line {
                    line.say();
                }
            } else if shown && crate::linked::is_news(record.level(), || record.args().to_string())
            {
                writeln!(io::stderr().lock(), "{}", record.args()).ok();
            }
        }))
        .apply()?;
    Ok(())
}
