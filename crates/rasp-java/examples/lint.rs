use rasp_java::lint::checkstyle;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

type Key = (u32, u32, String);
type Counts = BTreeMap<String, [usize; 3]>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [sources, gold, list, out, rules @ ..] = args.as_slice() else {
        println!("usage: lint SOURCES GOLD LIST OUT [RULE...]");
        return;
    };
    let wanted = |rule: &str| rules.is_empty() || rules.iter().any(|name| name == rule);
    let gold = std::fs::read_to_string(gold).unwrap_or_default();
    let mut expected: HashMap<&str, Vec<Key>> = HashMap::new();
    for line in gold.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if let [file, line, column, rule] = fields[..]
            && wanted(rule)
        {
            let number = |text: &str| text.parse().unwrap_or_default();
            let key = (number(line), number(column), rule.to_owned());
            expected.entry(file).or_default().push(key);
        }
    }
    let list = std::fs::read_to_string(list).unwrap_or_default();
    let files: Vec<&str> = list.lines().collect();
    let next = AtomicUsize::new(0);
    let total: Mutex<(Counts, Vec<String>)> = Mutex::default();
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            let worker = std::thread::Builder::new().stack_size(256 << 20);
            let run = || {
                while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let want = expected.get(file).map_or(&[][..], Vec::as_slice);
                    compare(sources, file, want, &wanted, &total);
                }
            };
            if let Err(error) = worker.spawn_scoped(scope, run) {
                println!("cannot start a thread: {error}");
            }
        }
    });
    let (counts, mut lines) = total.into_inner().unwrap_or_else(PoisonError::into_inner);
    lines.sort();
    println!("{:>9} {:>9} {:>9}  rule", "same", "missing", "extra");
    for (rule, [same, missing, extra]) in counts {
        println!("{same:>9} {missing:>9} {extra:>9}  {rule}");
    }
    if std::fs::write(out, lines.join("\n")).is_err() {
        println!("cannot write {out}");
    }
}

fn compare(
    sources: &str,
    file: &str,
    want: &[Key],
    wanted: &dyn Fn(&str) -> bool,
    total: &Mutex<(Counts, Vec<String>)>,
) {
    let source = std::fs::read(Path::new(sources).join(file)).unwrap_or_default();
    let source = String::from_utf8_lossy(&source);
    let name = file.rsplit('/').next().unwrap_or(file);
    let result = std::panic::catch_unwind(|| checkstyle::check(name, &source));
    let mut problem = String::new();
    let actual: Vec<Key> = match result {
        Ok(Ok(found)) => found
            .into_iter()
            .filter(|finding| wanted(finding.rule))
            .map(|found| {
                let column = found.column.unwrap_or_default();
                (found.line, column, found.rule.to_owned())
            })
            .collect(),
        Ok(Err(error)) => {
            _ = write!(problem, "ERROR {file}: {}", error.message);
            Vec::new()
        }
        Err(_) => {
            _ = write!(problem, "PANIC {file}");
            Vec::new()
        }
    };
    let want: BTreeSet<&Key> = want.iter().collect();
    let actual: BTreeSet<&Key> = actual.iter().collect();
    let mut left: BTreeMap<&Key, i32> = BTreeMap::new();
    for key in &want {
        *left.entry(key).or_default() += 1;
    }
    for key in &actual {
        *left.entry(key).or_default() -= 1;
    }
    let mut total = total.lock().unwrap_or_else(PoisonError::into_inner);
    if !problem.is_empty() {
        total.1.push(problem);
    }
    for key in want {
        total.0.entry(key.2.clone()).or_default()[0] += 1;
    }
    for ((line, column, rule), count) in left {
        let counts = total.0.entry(rule.clone()).or_default();
        let difference = count.unsigned_abs() as usize;
        let word = if count > 0 {
            counts[0] -= difference;
            counts[1] += difference;
            "missing"
        } else if count < 0 {
            counts[2] += difference;
            "extra"
        } else {
            continue;
        };
        total
            .1
            .push(format!("{word} {rule} {file}:{line}:{column}"));
    }
}
