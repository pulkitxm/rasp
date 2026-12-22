use std::error::Error as StdError;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rasp_dart::{Error, Options, Version, parse};

#[path = "../tests/tree/mod.rs"]
mod tree;

type Outcome = Result<(), Box<dyn StdError + Send + Sync>>;

const STACK_SIZE: usize = 16 << 20;

fn collect(path: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path)?
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for entry in entries {
            if !entry.is_symlink() {
                collect(&entry, files)?;
            }
        }
    } else if path
        .extension()
        .is_some_and(|extension| extension == "dart")
    {
        files.push(path.to_path_buf());
    }
    Ok(())
}

fn describe(source: &str, options: &Options) -> String {
    match parse(source, options) {
        Ok(ast) => tree::problem(&ast).map_or_else(|| "ok".into(), |text| format!("BAD {text}")),
        Err(Error::Syntax { offset, message }) => {
            let line = source[..offset].matches('\n').count() + 1;
            format!("syntax {line} {offset} {message}")
        }
        Err(Error::Unsupported { offset, message }) => format!("UNSUPPORTED {offset} {message}"),
        Err(error) => format!("UNEXPECTED {error}"),
    }
}

fn measure(files: &[PathBuf], options: &Options, out: &mut impl Write) -> Outcome {
    let sources: Vec<_> = files.iter().flat_map(std::fs::read_to_string).collect();
    let bytes: usize = sources.iter().map(String::len).sum();
    let start = std::time::Instant::now();
    let parsed = sources
        .iter()
        .filter(|source| parse(source, options).is_ok())
        .count();
    let elapsed = start.elapsed();
    writeln!(out, "{parsed} files, {bytes} bytes, {elapsed:?}")?;
    Ok(())
}

fn run() -> Outcome {
    let mut options = Options::default();
    let mut files = Vec::new();
    let mut only_parse = false;
    let mut out = std::io::stdout().lock();
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--version" => {
                let value = args.next().ok_or("expected a version")?;
                let (major, minor) = value.split_once('.').ok_or("expected a version")?;
                options.language_version = Version::new(major.parse()?, minor.parse()?);
            }
            "--experiment" => options
                .experiments
                .push(args.next().ok_or("expected an experiment")?),
            "--time" => only_parse = true,
            "-" => {
                let mut source = String::new();
                _ = std::io::stdin().read_to_string(&mut source)?;
                writeln!(out, "{}", describe(&source, &options))?;
            }
            path => collect(Path::new(path), &mut files)?,
        }
    }
    if only_parse {
        return measure(&files, &options, &mut out);
    }
    for path in files {
        let outcome = std::fs::read_to_string(&path).map_or_else(
            |_| "unreadable".into(),
            |source| describe(&source, &options),
        );
        writeln!(out, "{outcome}\t{}", path.display())?;
    }
    Ok(())
}

fn main() -> Outcome {
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(run)?
        .join()
        .map_err(|_| "the thread stopped early")?
}
