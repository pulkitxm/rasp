#![cfg_attr(
    not(all(
        feature = "python",
        feature = "js",
        feature = "markup",
        feature = "spell",
        feature = "sql"
    )),
    allow(
        unused,
        unreachable_code,
        irrefutable_let_patterns,
        reason = "a lean build compiles engines out"
    )
)]

mod agents;
mod audit;
mod cache;
mod canonical;
mod child;
mod cli;
mod comments;
mod config;
mod confined;
#[cfg(windows)]
mod cradle;
mod crash;
mod deadcode;
mod diagnostic;
mod doctor;
mod engine;
mod env;
mod files;
mod first_look;
mod fmt;
mod footer;
#[cfg(test)]
mod generate;
mod github;
mod hooks;
mod i18n;
mod jvm_package;
mod lang;
mod lenient_json;
mod loc;
mod memory;
mod migrate;
mod nesting;
mod output;
#[cfg(feature = "js")]
mod oxlint;
#[cfg(not(feature = "js"))]
#[path = "oxlint_lean.rs"]
mod oxlint;
mod pipeline;
mod process_tree;
mod progress;
#[cfg(feature = "python")]
mod python;
#[cfg(not(feature = "python"))]
#[path = "python_lean.rs"]
mod python;
mod ruff_capture;
#[cfg(feature = "python")]
mod ruff_excludes;
mod ruff_reports;
mod rules;
mod schema;
mod selection;
mod skipped;
mod slash;
mod spell;
mod strict;
mod style;
mod survey;
mod timings;
mod tools;
mod workspaces;
mod write;

use std::io::Write;
use std::process::ExitCode;

#[cfg(all(target_env = "musl", target_pointer_width = "64"))]
#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(not(all(target_env = "musl", target_pointer_width = "64")))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    crash::watch();
    crash::settle(run())
}

fn run() -> ExitCode {
    rasp_write::stack::prepare_for_a_memory_limit();
    child::end_with_parent();
    if std::process::id() == 1 {
        child::watch_signals();
    }
    footer::start();
    let mut args = std::env::args_os();
    if args.nth(1).is_some_and(|command| command == "grep") {
        return cli::grep(args.collect());
    }
    if cfg!(windows) {
        enter_real_folder();
    }
    let ran = cli::run();
    write::name_left_texts();
    match ran {
        Ok(finished) => {
            footer::finish();
            let code = if nesting::refused_under_a_memory_limit() {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "rasp: not every file could be checked under this memory limit"
                ));
                ExitCode::from(2)
            } else {
                finished.code
            };
            with_unread(code, finished.gate)
        }
        Err(error) if closed_stdout(&error) => write::name_unsaved(),
        Err(error) => {
            let mut err = std::io::stderr().lock();
            drop(writeln!(err, "rasp: {error:#}"));
            drop(err);
            with_unread(ExitCode::from(2), true)
        }
    }
}

fn with_unread(code: ExitCode, gate: bool) -> ExitCode {
    let unread = skipped::failures("rasp");
    if unread.is_empty() {
        return code;
    }
    let mut err = std::io::stderr().lock();
    for failure in &unread {
        drop(writeln!(
            err,
            "{}: {}",
            if gate { "rasp" } else { "warning" },
            failure.message
        ));
    }
    if gate && (code == ExitCode::SUCCESS || code == ExitCode::from(1)) {
        ExitCode::from(2)
    } else {
        code
    }
}

fn enter_real_folder() {
    let Ok(cwd) = std::env::current_dir() else {
        return;
    };
    if let Ok(real) = dunce::canonicalize(&cwd)
        && real != cwd
        && !real.to_string_lossy().starts_with(r"\\")
    {
        drop(std::env::set_current_dir(real));
    }
}

fn closed_stdout(error: &anyhow::Error) -> bool {
    let bare = |inner: &dyn std::fmt::Display| error.to_string() == inner.to_string();
    if let Some(io) = error.downcast_ref::<std::io::Error>() {
        return io.kind() == std::io::ErrorKind::BrokenPipe && bare(io);
    }
    error
        .downcast_ref::<serde_json::Error>()
        .is_some_and(|json| {
            json.io_error_kind() == Some(std::io::ErrorKind::BrokenPipe) && bare(json)
        })
}
