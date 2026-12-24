use rasp_java::{Options, Style, format, format_once};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [style, sources, expected, list, out] = args.as_slice() else {
        println!("usage: compare google|aosp[+SWITCH] SOURCES EXPECTED LIST OUT");
        return;
    };
    let options = Options {
        style: if style.starts_with("aosp") {
            Style::Aosp
        } else {
            Style::Google
        },
        sort_imports: !style.contains("+skip-sorting-imports"),
        remove_unused_imports: !style.contains("+skip-removing-unused-imports"),
        reflow_long_strings: !style.contains("+skip-reflowing-long-strings"),
        format_javadoc: !style.contains("+skip-javadoc-formatting"),
        wrap_import_comments: true,
        ..Options::default()
    };
    let settled = style.contains("+settled");
    let list = std::fs::read_to_string(list).unwrap_or_default();
    let files: Vec<&str> = list.lines().collect();
    let next = AtomicUsize::new(0);
    let report = Mutex::new(Vec::new());
    let started = Instant::now();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let worker = std::thread::Builder::new().stack_size(256 << 20);
            let run = || {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let line = compare(file, [sources, expected, out], &options, settled);
                    report
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(line);
                }
            };
            if let Err(error) = worker.spawn_scoped(scope, run) {
                println!("cannot start a thread: {error}");
            }
        }
    });
    let mut report = report.into_inner().unwrap_or_else(PoisonError::into_inner);
    report.sort();
    println!("{} files in {:?}", files.len(), started.elapsed());
    let written = std::fs::write(PathBuf::from(out).join("report.txt"), report.join("\n"));
    println!("report written: {}", written.is_ok());
}

fn compare(
    file: &str,
    [sources, expected, out]: [&str; 3],
    options: &Options,
    settled: bool,
) -> String {
    let Ok(source) = std::fs::read_to_string(Path::new(sources).join(file)) else {
        return format!("UNREADABLE {file}");
    };
    let expected = std::fs::read_to_string(Path::new(expected).join(file)).unwrap_or_default();
    let run = if settled { format } else { format_once };
    let formatted = std::panic::catch_unwind(|| run(&source, options));
    let unchanged = source == expected;
    match formatted {
        Err(_) => format!("PANIC {file}"),
        Ok(Err(error)) => {
            let status = if unchanged { "ERROR-SAME" } else { "ERROR" };
            format!("{status} {file} {}: {}", error.offset, error.message)
        }
        Ok(Ok(actual)) if actual == expected => match format_once(&actual, options) {
            Ok(again) if again == actual => format!("SAME {file}"),
            Ok(_) => match format(&source, options) {
                Ok(fixed) if format(&fixed, options).as_ref() == Ok(&fixed) => {
                    format!("SAME-ONCE {file}")
                }
                Ok(_) => format!("UNSTABLE {file}"),
                Err(error) => format!("UNSETTLED {file} {}", error.message),
            },
            Err(error) => format!("SECOND-ERROR {file} {}", error.message),
        },
        Ok(Ok(actual)) => {
            let target = Path::new(out).join(file);
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(target, actual);
            let status = if unchanged {
                "OFFICIAL-UNCHANGED"
            } else {
                "DIFFERENT"
            };
            format!("{status} {file}")
        }
    }
}
