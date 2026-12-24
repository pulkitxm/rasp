use std::collections::HashMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use rasp_kotlin::{Config, Loader, format, format_once, lint_once};
use sha1::{Digest, Sha1};

fn sha(text: &str) -> String {
    let mut out = String::new();
    for byte in Sha1::digest(text.as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn virtual_path(config: &str, file: &str) -> PathBuf {
    let path = Path::new(file);
    if config == "-" {
        return path.to_path_buf();
    }
    let home = std::env::var("KOTLIN_CONFIGS").unwrap_or_default();
    let corpus = std::env::var("KOTLIN_CORPUS").unwrap_or_default();
    let relative = path
        .strip_prefix(corpus)
        .ok()
        .or_else(|| path.file_name().map(Path::new))
        .unwrap_or(path);
    Path::new(&home).join(config).join(relative)
}

fn failure(failure: &rasp_kotlin::Failure) -> String {
    failure.rule.map_or_else(
        || format!("PARSE {}:{}", failure.line, failure.column),
        |rule| format!("CRASH {rule}"),
    )
}

fn check(mode: &str, file: &str, path: &Path, config: &Config) -> Result<String, Box<dyn Error>> {
    let source = String::from_utf8_lossy(&std::fs::read(file)?).into_owned();
    let path = path.to_string_lossy();
    let mut out = format!("== {file}\n");
    if mode == "lint" || mode == "both" {
        let (findings, error) = lint_once(&source, &path, config);
        let mut lines: Vec<String> = findings
            .iter()
            .map(|finding| {
                format!(
                    "{}:{} {} {} {}",
                    finding.line,
                    finding.column,
                    finding.rule,
                    if finding.fixable { "F" } else { "-" },
                    finding.message.replace('\n', "\\n")
                )
            })
            .collect();
        lines.extend(error.as_ref().map(failure));
        lines.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        for line in lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    if mode == "result" {
        match format(&source, &path, config) {
            Ok(text) => out.push_str(&text),
            Err(error) => writeln!(out, "=> refused: {}", error.message)?,
        }
        return Ok(out);
    }
    if mode == "stable" {
        match format(&source, &path, config) {
            Ok(text) => {
                let state = if text == source { "same" } else { "changed" };
                let again = format(&text, &path, config).ok().as_ref() == Some(&text);
                writeln!(out, "=> {} {state} {again}", sha(&text))?;
            }
            Err(error) => writeln!(out, "=> refused: {}", error.message)?,
        }
        return Ok(out);
    }
    if mode == "safe" {
        match (
            format_once(&source, &path, config),
            format(&source, &path, config),
        ) {
            (_, Ok(text)) if format(&text, &path, config).ok().as_ref() != Some(&text) => {
                out.push_str("changes again\n");
            }
            (Ok(once), Ok(text)) if once == text => out.push_str("safe\n"),
            (_, Ok(_)) => out.push_str("unstable\n"),
            (_, Err(error)) => writeln!(out, "error {error:?}")?,
        }
        return Ok(out);
    }
    if mode != "lint" {
        match format_once(&source, &path, config) {
            Ok(text) if mode == "text" => out.push_str(&text),
            Ok(text) => {
                let state = if text == source { "same" } else { "changed" };
                writeln!(out, "=> {} {state}", sha(&text))?;
            }
            Err(error) => writeln!(out, "=> {}", failure(&error))?,
        }
    }
    Ok(out)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [config, rules, mode, list, output, ..] = args.as_slice() else {
        return Err(
            "cfg|- rules|all lint|format|both|text|result|safe|stable listfile outfile|- [threads]"
                .into(),
        );
    };
    let threads = args.get(5).map_or(Ok(2), |count| count.parse::<usize>())?;
    let only = (rules != "all").then(|| {
        rules
            .split(',')
            .map(|rule| format!("standard:{rule}"))
            .collect::<Vec<_>>()
    });
    let files: Vec<String> = std::fs::read_to_string(list)?
        .lines()
        .map(str::to_owned)
        .collect();
    let loader = Loader::new();
    let next = AtomicUsize::new(0);
    let results = Mutex::new(HashMap::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let work = || {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let path = virtual_path(config, file);
                    let result = match loader.load(&path) {
                        Ok(mut settings) => {
                            settings.only.clone_from(&only);
                            check(mode, file, &path, &settings)
                                .unwrap_or_else(|error| format!("== {file}\nEXC {error}\n"))
                        }
                        Err(error) => format!("== {file}\nEXC {error}\n"),
                    };
                    results
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(file.clone(), result);
                }
            };
            let builder = std::thread::Builder::new().stack_size(256 << 20);
            let _ = builder.spawn_scoped(scope, work);
        }
    });
    let results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    let text: String = files
        .iter()
        .filter_map(|file| results.get(file).map(String::as_str))
        .collect();
    if output == "-" {
        use std::io::Write as _;
        std::io::stdout().write_all(text.as_bytes())?;
    } else {
        std::fs::write(output, text)?;
    }
    Ok(())
}
