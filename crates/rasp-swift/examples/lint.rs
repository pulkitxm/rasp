use std::io::{Write, stderr, stdin, stdout};
use std::path::Path;

use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::project::Project;
use rasp_swift::lint::{fix, lint};

const STACK_SIZE: usize = 64 << 20;

fn main() -> Result<(), String> {
    let worker = std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(run)
        .map_err(|error| format!("the worker thread did not start: {error}"))?;
    worker
        .join()
        .unwrap_or_else(|_| Err("the worker thread panicked".to_owned()))
}

fn run() -> Result<(), String> {
    let mut config = Configuration::default();
    let mut fixes = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--config" => {
                let path = arguments.next().ok_or("--config needs a path")?;
                config = Configuration::from_yaml(&read(&path)?)?;
            }
            "--root" => {
                let path = arguments.next().ok_or("--root needs a path")?;
                return lint_directory(Path::new(&path));
            }
            "--fix" => fixes = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    for warning in config.warnings() {
        writeln!(stderr(), "warning: {warning}").map_err(|error| error.to_string())?;
    }
    let mut out = std::io::BufWriter::new(stdout().lock());
    for path in stdin().lines() {
        let path = path.map_err(|error| error.to_string())?;
        report(&mut out, &path, &config, fixes).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn lint_directory(root: &Path) -> Result<(), String> {
    let project = Project::open(root)?;
    let mut out = std::io::BufWriter::new(stdout().lock());
    for path in stdin().lines() {
        let path = path.map_err(|error| error.to_string())?;
        if let Some(folder) = project
            .folder(Path::new(&path))
            .map_err(|broken| broken.reason)?
        {
            let path = root.join(path);
            report(
                &mut out,
                &path.to_string_lossy(),
                &folder.configuration,
                false,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn report(
    out: &mut impl Write,
    path: &str,
    config: &Configuration,
    fixes: bool,
) -> std::io::Result<()> {
    let Ok(source) = String::from_utf8(std::fs::read(path)?) else {
        return writeln!(out, "{path}\tfailed\tthe file is not valid UTF-8");
    };
    if fixes {
        return match fix(Path::new(path), &source, config) {
            Ok(text) => std::fs::write(path, text),
            Err(error) => writeln!(out, "{path}\tfailed\t{error}"),
        };
    }
    match lint(Path::new(path), &source, config) {
        Ok(violations) => {
            for violation in violations {
                let location = violation.location;
                let character = location
                    .character
                    .map_or_else(|| "-".to_owned(), |character| character.to_string());
                writeln!(
                    out,
                    "{path}\t{}\t{character}\t{}\t{:?}\t{}",
                    location.line, violation.rule, violation.severity, violation.reason
                )?;
            }
        }
        Err(error) => writeln!(out, "{path}\tfailed\t{error}")?,
    }
    Ok(())
}
