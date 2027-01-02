#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rasp_write::watched_time;

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for entry in entries {
        let name = entry.file_name().unwrap().to_string_lossy().into_owned();
        if entry.is_symlink() || name.starts_with('.') {
            continue;
        }
        if entry.is_dir() {
            collect(&entry, files);
        } else if name.ends_with(".dart") {
            files.push(entry);
        }
    }
}

const LIMIT: Duration = Duration::from_secs(60);
const BYTE_ORDER_MARK: char = '\u{feff}';

fn check(source: &str, expected: &str, path: &Path, options: &rasp_dart::Options) -> String {
    let limited = || rasp_dart::Options {
        deadline: watched_time().checked_add(LIMIT),
        ..options.clone()
    };
    let start = Instant::now();
    let result = rasp_dart::format_once(source, &limited());
    let millis = start.elapsed().as_millis();
    let version = options.language_version;
    let status = match result {
        Ok(output)
            if output == expected
                || expected == source
                    && expected.strip_prefix(BYTE_ORDER_MARK) == Some(&output) =>
        {
            let settled = rasp_dart::format(source, &limited());
            if settled.as_deref() == Ok(expected) {
                "same".to_owned()
            } else {
                match settled.and_then(|settled| rasp_dart::format_once(&settled, &limited())) {
                    Ok(_) => "same, settles later".to_owned(),
                    Err(error) => format!("same, {error:?}"),
                }
            }
        }
        Ok(output) => {
            let line = output
                .lines()
                .zip(expected.lines())
                .position(|(ours, theirs)| ours != theirs)
                .map_or(0, |line| line + 1);
            format!("different at {line}")
        }
        Err(error) if expected == source => format!("rejected unchanged {error:?}"),
        Err(error) => format!("rejected {error:?}"),
    };
    format!(
        "{}\t{}.{}\t{millis}\t{status}",
        path.display(),
        version.major,
        version.minor
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [ours, official] = &args[..2] else {
        return;
    };
    let mut files = Vec::new();
    for part in args.get(2..).filter(|parts| !parts.is_empty()).map_or_else(
        || vec![PathBuf::from(ours)],
        |parts| {
            parts
                .iter()
                .map(|part| Path::new(ours).join(part))
                .collect()
        },
    ) {
        collect(&part, &mut files);
    }
    let cache = rasp_dart::config::ConfigCache::default();
    let next = AtomicUsize::new(0);
    let lines = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let run = || {
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let relative = path.strip_prefix(ours).unwrap();
                    let line = match (
                        std::fs::read_to_string(path),
                        std::fs::read_to_string(Path::new(official).join(relative)),
                        cache.settings(path),
                    ) {
                        (Ok(source), Ok(expected), Ok(settings)) => {
                            check(&source, &expected, relative, &settings.options)
                        }
                        (_, _, Err(error)) => {
                            format!("{}\t\t0\tconfig {error}", relative.display())
                        }
                        _ => format!("{}\t\t0\tunreadable", relative.display()),
                    };
                    lines.lock().unwrap().push(line);
                }
            };
            _ = std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, run)
                .unwrap();
        }
    });
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    for line in lines {
        println!("{line}");
    }
}
