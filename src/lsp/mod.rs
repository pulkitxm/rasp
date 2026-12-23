mod actions;
mod analysis;
pub(crate) mod details;
mod document;
mod pool;
mod server;
mod text;
mod worker;

use std::process::ExitCode;

use anyhow::Result;

#[derive(Debug, Clone, Copy, clap::Args)]
pub(crate) struct LspArgs {
    #[arg(
        long,
        help = "Accepted for editors that pass it; stdio is the only transport"
    )]
    stdio: bool,
    #[arg(long, hide = true, value_enum)]
    worker: Option<worker::Kind>,
}

pub(crate) fn run(args: &LspArgs) -> Result<ExitCode> {
    match args.worker {
        Some(kind) => worker::run(kind),
        None => server::serve(),
    }
}
