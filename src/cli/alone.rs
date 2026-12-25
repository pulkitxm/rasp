use std::ffi::OsString;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;

use crate::{files, loc};

const FILES: &str = "files";
const LOC: &str = "loc";

fn parse<T: Args>(name: &'static str, args: &[OsString]) -> Option<T> {
    let command = clap::Command::new(name).args_override_self(name == FILES);
    let matches = T::augment_args(command).try_get_matches_from(args).ok()?;
    T::from_arg_matches(&matches).ok()
}

pub(super) fn run() -> Option<Result<ExitCode>> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.first()?.to_str()? {
        FILES => parse(FILES, &args).map(|args| Ok(files::run(args))),
        LOC => parse(LOC, &args).map(|args| loc::run(&args)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use clap::Parser as _;

    use super::super::{Cli, Command};
    use super::{FILES, LOC, files, loc, parse};

    fn alone(args: &[&str]) -> Option<String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        match args.first()?.to_str()? {
            FILES => parse::<files::FilesArgs>(FILES, &args).map(|args| format!("{args:?}")),
            LOC => parse::<loc::LocArgs>(LOC, &args).map(|args| format!("{args:?}")),
            _ => None,
        }
    }

    fn among_all(args: &[&str]) -> Option<String> {
        let all = std::iter::once("rasp").chain(args.iter().copied());
        match Cli::try_parse_from(all).ok()?.command? {
            Command::Files(args) => Some(format!("{args:?}")),
            Command::Loc(args) => Some(format!("{args:?}")),
            _ => None,
        }
    }

    #[test]
    fn a_command_read_alone_reads_as_it_does_among_all_commands() {
        for args in [
            &["files"][..],
            &["files", "a", "b c", "d"],
            &["files", "-e", "rs", "-e", "toml", "-H", "-I", "--", "-x"],
            &["files", "--color=never", "--color", "always", "-t", "f"],
            &["files", "-uu", "-d", "2", "--max-depth", "3", "\u{e9}"],
            &["files", "-x", "echo", "{}", ";", "a"],
            &["loc"],
            &["loc", "a", "b", "--files", "-s", "lines"],
            &["loc", "-e", "a", "--exclude", "b", "--hidden", "-o", "json"],
        ] {
            let read = among_all(args);
            assert!(read.is_some(), "{args:?}");
            assert_eq!(alone(args), read, "{args:?}");
        }
    }

    #[test]
    fn help_and_mistakes_are_left_to_the_whole_command_line() {
        for name in [FILES, LOC] {
            for flag in ["--help", "-h", "--version", "-V", "--no-such-flag"] {
                assert_eq!(alone(&[name, flag]), None, "{name} {flag}");
            }
        }
        assert_eq!(alone(&["loc", "-c", "wide"]), None);
        let twice = ["loc", "-o", "json", "-o", "json"];
        assert_eq!((alone(&twice), among_all(&twice)), (None, None));
        assert_eq!(alone(&["files", "-d", "deep"]), None);
        assert_eq!(alone(&["fmt"]), None);
    }
}
