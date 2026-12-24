mod actions;
mod analysis;
pub(crate) mod details;
mod document;
mod pool;
mod replies;
mod server;
mod text;
mod wire;
mod worker;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;

#[derive(Debug, Clone, clap::Args)]
pub(crate) struct LspArgs {
    #[arg(
        long,
        help = "Accepted for editors that pass it; stdio is the only transport"
    )]
    stdio: bool,
    #[arg(long, hide = true, value_enum)]
    worker: Option<worker::Kind>,
    #[arg(long, hide = true, value_name = "FILE", requires = "folder")]
    format: Option<PathBuf>,
    #[arg(long, hide = true)]
    folder: Option<PathBuf>,
    #[arg(long, hide = true)]
    inside: bool,
    #[arg(last = true, hide = true)]
    rest: Vec<OsString>,
}

pub(crate) fn run(args: LspArgs) -> Result<ExitCode> {
    if let Some((file, folder)) = args.format.zip(args.folder) {
        let job = worker::Job {
            folder,
            inside: args.inside,
            file,
            ..worker::Job::default()
        };
        return worker::format(&job, args.rest);
    }
    args.worker.map_or_else(server::serve, worker::run)
}
