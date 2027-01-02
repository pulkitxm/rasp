#[cfg(unix)]
mod client;
#[cfg(unix)]
mod place;
#[cfg(unix)]
mod server;
#[cfg(unix)]
mod shadow;
#[cfg(unix)]
mod wire;
#[cfg(unix)]
mod world;

use std::io::Write as _;
use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

#[cfg(unix)]
pub(crate) use client::{check, stop};

#[cfg(not(unix))]
pub(crate) use crate::engine::run as check;

#[cfg(not(unix))]
pub(crate) const fn stop(_root: &std::path::Path) -> Stopped {
    Stopped::NoneRan
}

#[cfg(unix)]
fn setting(variable: &str) -> Result<Option<u64>> {
    let Some(value) = crate::variables::given(variable) else {
        return Ok(None);
    };
    let value = value.to_string_lossy();
    value.trim().parse().map(Some).map_err(|_| {
        anyhow::anyhow!("{variable} is `{value}`, but it must be a whole number of 0 or more")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stopped {
    NoneRan,
    #[cfg(unix)]
    Ended,
    #[cfg(unix)]
    StillRuns,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DaemonCommand {
    #[command(about = "Show whether a daemon runs for this project and what it holds")]
    Status {
        #[arg(long, help = "Print the status as JSON")]
        json: bool,
    },
    #[command(about = "Stop the daemon of this project")]
    Stop,
    #[command(about = "Run the daemon of a project", hide = true)]
    Serve,
    #[command(about = "Compute one answer for the daemon", hide = true)]
    Shadow,
}

#[cfg(unix)]
pub(crate) fn command(command: &DaemonCommand) -> Result<ExitCode> {
    match command {
        DaemonCommand::Status { json } => client::status(*json),
        DaemonCommand::Stop => {
            let root = crate::canonical::current_folder()?.canonicalize()?;
            let stopped = stop(&root);
            let mut out = std::io::stdout().lock();
            writeln!(
                out,
                "{}",
                match stopped {
                    Stopped::NoneRan => "no daemon was running for this project",
                    Stopped::Ended => "stopped the daemon of this project",
                    Stopped::StillRuns => "the daemon of this project is busy and stops soon",
                }
            )?;
            crate::footer::say("Asked the daemon");
            Ok(ExitCode::from(u8::from(stopped == Stopped::StillRuns)))
        }
        DaemonCommand::Serve => server::serve(),
        DaemonCommand::Shadow => shadow::run(),
    }
}

#[cfg(not(unix))]
pub(crate) fn command(command: &DaemonCommand) -> Result<ExitCode> {
    let mut out = std::io::stdout().lock();
    match command {
        DaemonCommand::Status { json: true } => writeln!(out, "{{\n  \"running\": false\n}}")?,
        DaemonCommand::Status { json: false } => {
            writeln!(out, "not running: the daemon needs macOS or Linux")?;
        }
        DaemonCommand::Stop => writeln!(out, "no daemon was running for this project")?,
        DaemonCommand::Serve | DaemonCommand::Shadow => {
            anyhow::bail!("the daemon needs macOS or Linux");
        }
    }
    if !matches!(command, DaemonCommand::Status { json: true }) {
        crate::footer::say("Asked the daemon");
    }
    Ok(match command {
        DaemonCommand::Status { .. } => ExitCode::from(1),
        _ => ExitCode::SUCCESS,
    })
}
