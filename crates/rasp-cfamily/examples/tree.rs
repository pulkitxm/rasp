use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe;
use rasp_cfamily::tool::{Outcome, format_once};
use std::io::BufRead as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, from, want, threads] = args.as_slice() else {
        println!("usage: tree once|settled FROM WANT THREADS < files");
        std::process::exit(2);
    };
    let files: Vec<String> = match std::io::stdin().lock().lines().collect() {
        Ok(files) => files,
        Err(error) => {
            println!("no list of files: {error}");
            std::process::exit(2);
        }
    };
    let next = AtomicUsize::new(0);
    let started = Instant::now();
    let same = AtomicUsize::new(0);
    let limits = Limits {
        time: Some(Duration::from_secs(
            std::env::var("SECONDS")
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(120),
        )),
        memory: Some(4096),
        stack: None,
    };
    std::thread::scope(|scope| {
        for _ in 0..threads.parse().unwrap_or(4) {
            let started = std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, || {
                    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let path = Path::new(from).join(file);
                        let Ok(code) = std::fs::read_to_string(&path) else {
                            println!("UNREADABLE {file}");
                            continue;
                        };
                        let result = if mode == "once" {
                            format_once(&path, &code)
                        } else {
                            safe::format(&path, &code, limits).map_err(|error| error.to_string())
                        };
                        let expected = std::fs::read_to_string(Path::new(want).join(file));
                        match result {
                            Ok(outcome) => {
                                let text = match outcome {
                                    Outcome::Formatted(text) => text,
                                    Outcome::Ignored => code.clone(),
                                };
                                if expected.is_ok_and(|expected| expected == text) {
                                    same.fetch_add(1, Ordering::Relaxed);
                                } else {
                                    if let Some(dir) = std::env::var_os("KEEP") {
                                        let kept = Path::new(&dir).join(file.replace('/', "%"));
                                        let _ = std::fs::write(kept, &text);
                                    }
                                    println!("DIFFERS {file}");
                                }
                            }
                            Err(error) => println!(
                                "REFUSED {file} {}",
                                error.lines().next().unwrap_or_default()
                            ),
                        }
                    }
                });
            if let Err(error) = started {
                println!("no thread: {error}");
                std::process::exit(2);
            }
        }
    });
    println!(
        "{} of {} identical in {:.2}s",
        same.load(Ordering::Relaxed),
        files.len(),
        started.elapsed().as_secs_f64()
    );
}
