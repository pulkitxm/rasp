use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use rasp_java::lint::checkstyle::project::{Config, Module};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [rules, list] = args.as_slice() else {
        return;
    };
    let rules = std::fs::read_to_string(rules).unwrap_or_default();
    let root = match Module::parse(&rules) {
        Some(root) => root,
        None => return println!("bad rules"),
    };
    let config = match Config::new(&root) {
        Ok(config) => config,
        Err(missing) => return println!("missing {missing:?}"),
    };
    let list = std::fs::read_to_string(list).unwrap_or_default();
    let files: Vec<&str> = list.lines().collect();
    let next = AtomicUsize::new(0);
    let out = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        let work = || {
            while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                let bytes = std::fs::read(path).unwrap_or_default();
                let text = config.text(&bytes);
                let lines: Vec<String> = match config.check(path, &text) {
                    Ok(found) => found
                        .iter()
                        .map(|one| {
                            let column = one.column.unwrap_or(0);
                            format!("{path}\t{}\t{column}\t{}: {}", one.line, one.rule, one.message)
                        })
                        .collect(),
                    Err(error) => vec![format!("{path}\t0\t0\tSKIP {error:?}")],
                };
                out.lock().map(|mut out| out.extend(lines)).unwrap_or_default();
            }
        };
        for _ in 0..3 {
            let builder = std::thread::Builder::new().stack_size(1 << 28);
            _ = builder.spawn_scoped(scope, work);
        }
    });
    let mut out = out.into_inner().unwrap_or_default();
    out.sort();
    for line in out {
        println!("{line}");
    }
}
