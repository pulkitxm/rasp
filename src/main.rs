#![cfg_attr(
    not(all(
        feature = "python",
        feature = "js",
        feature = "markup",
        feature = "php",
        feature = "spell",
        feature = "sql"
    )),
    allow(
        unused,
        unreachable_code,
        irrefutable_let_patterns,
        clippy::default_constructed_unit_structs,
        clippy::match_like_matches_macro,
        clippy::match_wildcard_for_single_variants,
        clippy::missing_const_for_fn,
        clippy::needless_bool,
        clippy::needless_pass_by_ref_mut,
        clippy::needless_pass_by_value,
        clippy::struct_excessive_bools,
        clippy::unnecessary_wraps,
        clippy::unused_self,
        reason = "a lean build compiles engines out"
    )
)]

mod agents;
mod audit;
mod biome_rules;
mod browsers;
mod cache;
mod canonical;
mod child;
mod ci;
mod cli;
mod comments;
mod config;
mod confined;
#[cfg(windows)]
mod cradle;
mod crash;
mod daemon;
mod deadcode;
mod deep_json;
mod deploy;
mod diagnostic;
mod doctor;
mod engine;
mod env;
mod files;
mod first_look;
mod fmt;
mod fmt_output;
mod footer;
#[cfg(test)]
mod generate;
mod github;
mod glance;
mod grammars;
#[cfg(test)]
#[path = "../tests/support/growth.rs"]
mod growth;
mod hooks;
mod i18n;
#[cfg(feature = "js")]
mod js_tokens;
mod jvm_package;
mod keep;
mod kept_spaces;
mod lang;
mod left_out;
mod lenient_json;
mod lint_formats;
mod lint_javascript;
mod loc;
mod look;
mod lsp;
mod markup;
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
mod plain;
mod preview;
mod process_tree;
mod progress;
mod project_code;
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
mod ruff_reports;
mod rules;
mod schema;
mod script;
mod selection;
mod skipped;
mod slash;
mod spell;
mod strict;
mod style;
mod survey;
mod text;
mod timings;
mod tools;
mod variables;
mod watch;
mod workspaces;
mod write;
mod yaml_quotes;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use etcetera::BaseStrategy as _;

#[cfg(all(target_env = "musl", target_pointer_width = "64"))]
#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(not(all(target_env = "musl", target_pointer_width = "64")))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(unix)]
fn holds_new_files(folder: &Path) -> bool {
    use nix::unistd::{AccessFlags, access};
    access(&folder.join("."), AccessFlags::W_OK | AccessFlags::X_OK).is_ok()
}

#[cfg(not(unix))]
fn holds_new_files(folder: &Path) -> bool {
    folder.is_dir()
}

fn leave_unusable_temp_folder() {
    if holds_new_files(&std::env::temp_dir()) {
        return;
    }
    let shared = ["/tmp", "/var/tmp"].map(PathBuf::from).into_iter();
    let own = || {
        let cache = etcetera::choose_base_strategy().ok()?.cache_dir();
        let folder = cache.join("rasp").join("tmp");
        std::fs::create_dir_all(&folder).ok()?;
        Some(folder)
    };
    if let Some(folder) = shared
        .filter(|folder| cfg!(unix) && holds_new_files(folder))
        .chain(std::iter::once_with(own).flatten())
        .find(|folder| tempfile::tempfile_in(folder).is_ok())
    {
        drop(tempfile::env::override_temp_dir(&folder));
    }
}

fn main() -> ExitCode {
    if let Some(code) = child::enter_own_session() {
        return code;
    }
    #[cfg(unix)]
    if let Some(code) = child::look_after_tasks() {
        return code;
    }
    child::reserve_no_space();
    crash::watch();
    let code = crash::settle(run());
    #[cfg(unix)]
    child::let_the_attendant_go();
    code
}

fn run() -> ExitCode {
    rasp_write::stack::prepare_for_a_memory_limit();
    child::end_with_parent();
    if std::process::id() == 1 {
        child::watch_signals();
    }
    if let Err(error) = rasp_write::claim_stack() {
        drop(writeln!(std::io::stderr().lock(), "rasp: {error}"));
        return ExitCode::from(2);
    }
    footer::start();
    rasp_write::on_unread(skipped::unread_config);
    let mut args = std::env::args_os();
    let command = args.nth(1);
    if command.as_ref().is_some_and(|command| command == "grep") {
        return cli::grep(args.collect());
    }
    #[cfg(feature = "php")]
    if command
        .as_ref()
        .is_some_and(|command| command == tools::php_format::CHILD)
    {
        return match tools::php_format::serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                drop(writeln!(std::io::stderr().lock(), "rasp: {error:#}"));
                ExitCode::from(2)
            }
        };
    }
    #[cfg(feature = "sql")]
    if command.is_some_and(|command| command == tools::SQL_HELPER) {
        return tools::serve_sql();
    }
    if cfg!(windows) {
        enter_real_folder();
    }
    leave_unusable_temp_folder();
    let ran = cli::run();
    #[cfg(feature = "sql")]
    tools::end_sql_helpers();
    write::name_left_texts();
    match ran {
        Ok(finished) => {
            footer::finish();
            let code = if nesting::refused_under_a_memory_limit() {
                drop(writeln!(
                    rasp_write::stderr().lock(),
                    "rasp: not every file could be checked under this memory limit"
                ));
                ExitCode::from(2)
            } else {
                finished.code
            };
            with_unread(code, finished.gate)
        }
        Err(error) if closed_stdout(&error) => {
            let code = write::name_unsaved();
            with_unread(code, true)
        }
        Err(error) => {
            let reason = format!("{error:#}");
            if rasp_write::is_lack_of_space(&reason) {
                drop(rasp_write::take_lack_of_space());
            }
            let mut err = rasp_write::stderr().lock();
            drop(writeln!(err, "rasp: {}", style::visible_lines(&reason)));
            drop(err);
            with_unread(ExitCode::from(2), true)
        }
    }
}

fn with_unread(code: ExitCode, gate: bool) -> ExitCode {
    let code = keep::settle(&mut rasp_write::stderr().lock(), code);
    let unread = skipped::failures("rasp");
    let lack = rasp_write::take_lack_of_space();
    if unread.is_empty() && lack.is_none() && !(gate && python::has_unread()) {
        return code;
    }
    let mut err = rasp_write::stderr().lock();
    if let Some(lack) = &lack {
        drop(writeln!(err, "rasp: {lack}"));
    }
    for failure in &unread {
        drop(writeln!(
            err,
            "{}: {}",
            if gate { "rasp" } else { "warning" },
            style::visible_but_colored(&failure.message)
        ));
    }
    let is_answer = code == ExitCode::SUCCESS || code == ExitCode::from(1);
    if is_answer && (gate || lack.is_some()) {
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
