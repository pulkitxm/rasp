use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::Instant;
use std::{env, fs, panic, thread};

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Request, lint, run};
use rasp_ruby::util::inspect;

fn judge(store: &ConfigStore, path: &str, out: &Path, only: &[&str], options: Options) -> String {
    let Ok(text) = fs::read_to_string(path) else {
        return "unreadable".to_owned();
    };
    let config = match store.for_file(Path::new(path)) {
        Ok(config) => config,
        Err(error) => return format!("config {}", inspect(&error.to_string())),
    };
    let request = Request {
        only,
        options,
        ..Request::default()
    };
    match run(path, &text, &config, request) {
        Ok(outcome) => {
            let mut lines = Vec::new();
            for o in &outcome.offenses {
                lines.push(format!(
                    "{path}\t{}\t{}\t{}\t{:?}\t{}\n",
                    o.line,
                    o.column,
                    o.cop,
                    o.status,
                    inspect(&o.message)
                ));
            }
            let target = out.join(path);
            fs::create_dir_all(target.parent().expect("parent")).expect("create");
            fs::write(&target, outcome.output.as_deref().unwrap_or(&text)).expect("write");
            fs::write(format!("{}.offenses", target.display()), lines.concat()).expect("write");
            match (outcome.endless, outcome.same_meaning) {
                (Some(cops), _) => format!("endless {cops:?}"),
                (None, false) => "meaning".to_owned(),
                _ => "ok".to_owned(),
            }
        }
        Err(error) => {
            let mut lines = Vec::new();
            for o in lint(path, text.into_bytes(), &config)
                .unwrap_or_default()
                .offenses
            {
                lines.push(format!(
                    "{path}\t{}\t{}\t{}\t{:?}\t{}\n",
                    o.line,
                    o.column,
                    o.cop,
                    o.status,
                    inspect(&o.message)
                ));
            }
            let target = out.join(path);
            fs::create_dir_all(target.parent().expect("parent")).expect("create");
            fs::write(format!("{}.offenses", target.display()), lines.concat()).expect("write");
            format!("error {error:?}")
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let list = fs::read_to_string(&args[1]).expect("list");
    let files: Vec<&str> = list.lines().collect();
    let out = Path::new(&args[2]);
    let only: Vec<&str> = args[3].split(',').filter(|s| !s.is_empty()).collect();
    let options = Options {
        autocorrect: args[4] != "lint",
        safe: args[4] == "safe",
        ..Options::default()
    };
    let store = &ConfigStore::new(
        &env::current_dir().expect("directory"),
        ConfigOptions {
            ignore_unrecognized_cops: true,
            ..ConfigOptions::default()
        },
        Environment::from_process(),
    );
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    let states = Mutex::new(BTreeMap::new());
    let start = Instant::now();
    thread::scope(|scope| {
        for _ in 0..args[5].parse().expect("threads") {
            let sender = sender.clone();
            scope.spawn(|| {
                let sender = sender;
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let state = panic::catch_unwind(AssertUnwindSafe(|| {
                        judge(store, path, out, &only, options)
                    }));
                    let state = state.unwrap_or_else(|_| "panic".to_owned());
                    sender.send((*path, state)).expect("send");
                }
            });
        }
        drop(sender);
        for (path, state) in receiver {
            states.lock().expect("lock").insert(path, state);
        }
    });
    for (path, state) in states.into_inner().expect("lock") {
        println!("{state}\t{path}");
    }
    println!(
        "timing {} files in {:.2}s	",
        files.len(),
        start.elapsed().as_secs_f64()
    );
}
