#![cfg_attr(
    not(all(
        feature = "python",
        feature = "js",
        feature = "json",
        feature = "markdown",
        feature = "css",
        feature = "markup",
        feature = "yaml",
        feature = "toml-fmt",
        feature = "spell"
    )),
    allow(unused, unreachable_code, reason = "a lean build compiles engines out")
)]

mod agents;
mod cli;
mod comments;
mod config;
mod diagnostic;
mod engine;
mod files;
mod fmt;
mod grep;
mod lang;
mod lint;
mod loc;
mod output;
mod progress;
mod rules;
mod spell;
mod style;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    match cli::run() {
        Ok(code) => code,
        Err(error) => {
            let mut err = std::io::stderr().lock();
            drop(writeln!(err, "rasp: {error:#}"));
            ExitCode::from(2)
        }
    }
}
