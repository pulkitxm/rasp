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
mod first_look;
mod fmt;
mod footer;
mod github;
mod glance;
mod grammars;
mod hooks;
mod i18n;
mod journal;
#[cfg(feature = "js")]
mod js_tokens;
mod jvm_package;
mod kept_spaces;
mod lang;
mod loc;
mod markup;
mod migrate;
mod output;
#[cfg(feature = "js")]
mod oxlint;
#[cfg(not(feature = "js"))]
#[path = "oxlint_lean.rs"]
mod oxlint;
mod pipeline;
mod plain;
mod process_tree;
mod progress;
mod prose;
#[cfg(feature = "python")]
mod python;
#[cfg(not(feature = "python"))]
#[path = "python_lean.rs"]
mod python;
mod quoting;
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
mod unverified;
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
    if let Some(code) = tools::clippy_wrapper::run() {
        return code;
    }
    child::end_with_parent();
    if std::process::id() == 1 {
        child::watch_signals();
    }
    journal::recover();
    footer::start();
    let mut args = std::env::args_os();
    if args.nth(1).is_some_and(|command| command == "grep") {
        return cli::grep(args.collect());
    }
    if cfg!(windows) {
        enter_real_folder();
    }
    let ended = cli::run();
    child::wait_while_stopping();
    write::name_left_texts();
    match ended {
        Ok(code) => {
            footer::finish();
            code
        }
        Err(error) if closed_stdout(&error) => write::name_unsaved(),
        Err(error) => {
            let mut err = std::io::stderr().lock();
            drop(writeln!(err, "rasp: {error:#}"));
            ExitCode::from(2)
        }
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
