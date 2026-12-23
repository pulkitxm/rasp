use std::cell::Cell;
use std::io::{self, Write};

use anyhow::Result;
use colored::Colorize;
use log::{Level, LevelFilter};
use ruff_linter::logging::LogLevel;

thread_local! {
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn warnings() -> usize {
    WARNINGS.get()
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
            if shown {
                writeln!(io::stderr().lock(), "{}", record.args()).ok();
            }
        }))
        .apply()?;
    Ok(())
}
