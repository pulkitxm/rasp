use std::io::{stdin, stdout};
use std::path::Path;

use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::config_file::{PathFilter, load, nested_config_path, root_configuration};
use rasp_swift::lint::{fix, lint};

const STACK_SIZE: usize = 64 << 20;

fn main() -> Result<(), String> {
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(run)
        .expect("the worker thread starts")
        .join()
        .expect("the worker thread does not panic")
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
    let mut out = std::io::BufWriter::new(stdout().lock());
    for path in stdin().lines() {
        let path = path.map_err(|error| error.to_string())?;
        report(&mut out, &path, &config, fixes).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn lint_directory(root: &Path) -> Result<(), String> {
    let base = root_configuration(root)?;
    let filter = PathFilter::new(&base)?;
    let mut out = std::io::BufWriter::new(stdout().lock());
    for path in stdin().lines() {
        let path = path.map_err(|error| error.to_string())?;
        if !filter.accepts(Path::new(&path)) {
            continue;
        }
        let path = root.join(path);
        let config = match nested_config_path(root, path.parent().unwrap_or(root)) {
            Some(nested) => base.merged_with(load(&nested)?),
            None => base.clone(),
        };
        report(&mut out, &path.to_string_lossy(), &config, false)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn report(
    out: &mut impl std::io::Write,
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
