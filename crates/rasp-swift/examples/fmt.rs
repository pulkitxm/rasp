use std::io::stdin;
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};

use rasp_swift::format::config::{Configuration, config_path};
use rasp_swift::format::ignore::is_ignored;
use rasp_swift::format::{
    FormatError, dump_token_stream, format, format_once, format_with_rules_only,
};

const STACK_SIZE: usize = 64 << 20;

type Formatter = fn(&str, &Configuration) -> Result<String, FormatError>;

struct Options {
    configuration: Option<Configuration>,
    formatter: Formatter,
    out: PathBuf,
}

fn main() -> Result<(), String> {
    let worker = std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(|| {
            let options = parse_arguments()?;
            for (index, path) in stdin().lines().enumerate() {
                let path = path.map_err(|error| error.to_string())?;
                write_result(&options, index, Path::new(&path))?;
            }
            Ok(())
        })
        .map_err(|error| format!("the worker thread did not start: {error}"))?;
    worker
        .join()
        .unwrap_or_else(|_| Err("the worker thread panicked".to_owned()))
}

fn parse_arguments() -> Result<Options, String> {
    let mut configuration = None;
    let mut formatter: Formatter = format;
    let mut out = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--configuration" => {
                let path = arguments.next().ok_or("--configuration needs a path")?;
                configuration = Some(read_configuration(Path::new(&path))?);
            }
            "--rules-only" => formatter = format_with_rules_only,
            "--once" => formatter = format_once,
            "--dump-stream" => formatter = dump_token_stream,
            "--out" => out = arguments.next().map(PathBuf::from),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let out = out.ok_or("--out needs a directory")?;
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    Ok(Options {
        configuration,
        formatter,
        out,
    })
}

fn read_configuration(path: &Path) -> Result<Configuration, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    Configuration::from_json(&text)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

fn write_result(options: &Options, index: usize, path: &Path) -> Result<(), String> {
    let result = catch_unwind(|| format_file(options, path)).unwrap_or_else(|payload| {
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("unknown");
        Err(format!("panic: {message}"))
    });
    let (extension, text) = match result {
        Ok(text) => ("out", text),
        Err(message) => ("err", message),
    };
    std::fs::write(options.out.join(format!("{index}.{extension}")), text)
        .map_err(|error| error.to_string())
}

fn format_file(options: &Options, path: &Path) -> Result<String, String> {
    if is_ignored(path).map_err(|list| format!("cannot read {}", list.display()))? {
        return Err("ignored".to_owned());
    }
    let source = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let found;
    let configuration = match &options.configuration {
        Some(configuration) => configuration,
        None => {
            found = config_path(path).map_or_else(
                || Ok(Configuration::default()),
                |path| read_configuration(&path),
            )?;
            &found
        }
    };
    (options.formatter)(&source, configuration).map_err(|error| error.to_string())
}
