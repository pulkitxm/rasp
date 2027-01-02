#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::disallowed_macros,
    clippy::excessive_nesting,
    reason = "a development tool stops at the first problem"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rasp_dart::{Options, TrailingCommas, Version};
use rasp_write::watched_time;

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for entry in entries {
            let hidden = entry
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'));
            if !entry.is_symlink() && !hidden {
                collect(&entry, files);
            }
        }
    } else if path.extension().is_some_and(|ext| ext == "dart") {
        files.push(path.to_path_buf());
    }
}

fn main() {
    let mut options = Options::default();
    let mut files = Vec::new();
    let mut write = false;
    let mut statement = false;
    let cache = rasp_dart::config::ConfigCache::default();
    let mut configured = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" => {
                let value = args.next().unwrap();
                let (major, minor) = value.split_once('.').unwrap();
                options.language_version =
                    Version::new(major.parse().unwrap(), minor.parse().unwrap());
            }
            "--width" => options.page_width = args.next().unwrap().parse().unwrap(),
            "--indent" => options.indent = args.next().unwrap().parse().unwrap(),
            "--preserve" => options.trailing_commas = TrailingCommas::Preserve,
            "--experiment" => options.experiments.push(args.next().unwrap()),
            "--seconds" => {
                let limit = Duration::from_secs(args.next().unwrap().parse().unwrap());
                options.deadline = Some(watched_time() + limit);
            }
            "--write" => write = true,
            "--statement" => statement = true,
            "--config" => configured = true,
            path => collect(Path::new(path), &mut files),
        }
    }
    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..if write { 4 } else { 1 } {
            let run = || {
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let source = match std::fs::read_to_string(path) {
                        Ok(source) => source,
                        Err(error) => {
                            eprintln!("{}: {error}", path.display());
                            continue;
                        }
                    };
                    let found = configured.then(|| cache.settings(path));
                    let options = match &found {
                        Some(Ok(settings)) => &settings.options,
                        Some(Err(message)) => {
                            _ = failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("{}: {message}", path.display());
                            continue;
                        }
                        None => &options,
                    };
                    let result = if statement {
                        rasp_dart::format_statement(&source, options)
                    } else {
                        rasp_dart::format(&source, options)
                    };
                    match result {
                        Ok(output) if write => {
                            if output != source {
                                std::fs::write(path, output).unwrap();
                            }
                        }
                        Ok(output) => print!("{output}"),
                        Err(error) => {
                            failed.fetch_add(1, Ordering::Relaxed);
                            eprintln!("{}: {error:?}", path.display());
                        }
                    }
                }
            };
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, run)
                .unwrap();
        }
    });
    eprintln!(
        "{} files, {} failed, {:?}",
        files.len(),
        failed.load(Ordering::Relaxed),
        start.elapsed()
    );
}
