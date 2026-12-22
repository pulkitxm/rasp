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
mod deadcode;
mod diagnostic;
mod doctor;
mod engine;
mod env;
mod files;
mod fmt;
mod footer;
mod github;
mod hooks;
mod i18n;
mod jvm_package;
mod lang;
mod loc;
mod migrate;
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
mod rules;
mod schema;
mod selection;
mod skipped;
mod slash;
mod spell;
mod style;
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
    child::end_with_parent();
    footer::start();
    let mut args = std::env::args_os();
    if args.nth(1).is_some_and(|command| command == "grep") {
        return cli::grep(args.collect());
    }
    if cfg!(windows) {
        enter_real_folder();
    }
    match cli::run() {
        Ok(code) => {
            footer::finish();
            with_unread(code, is_gate(std::env::args_os().skip(1)))
        }
        Err(error) if closed_stdout(&error) => ExitCode::SUCCESS,
        Err(error) => {
            let mut err = std::io::stderr().lock();
            drop(writeln!(err, "rasp: {error:#}"));
            ExitCode::from(2)
        }
    }
}

const REPORTS: [&str; 10] = [
    "loc",
    "files",
    "doctor",
    "hook",
    "mcp",
    "init",
    "new",
    "plan",
    "workspaces",
    "env",
];
const GATES: [&str; 6] = ["check", "fmt", "lint", "spell", "deadcode", "i18n"];

fn is_gate(args: impl Iterator<Item = std::ffi::OsString>) -> bool {
    let args: Vec<String> = args.map(|arg| arg.to_string_lossy().into_owned()).collect();
    let command = args
        .iter()
        .find(|arg| REPORTS.contains(&arg.as_str()) || GATES.contains(&arg.as_str()));
    command.is_none_or(|command| GATES.contains(&command.as_str()))
        && !args.iter().any(|arg| arg == "--no-exit-code")
}

fn with_unread(code: ExitCode, gate: bool) -> ExitCode {
    let unread = skipped::take_unread();
    if unread.is_empty() {
        return code;
    }
    let mut err = std::io::stderr().lock();
    for (path, reason) in &unread {
        drop(writeln!(
            err,
            "{}: {}",
            if gate { "rasp" } else { "warning" },
            skipped::unread_message(path, reason)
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
