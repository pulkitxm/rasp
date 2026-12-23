#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use rasp_java::lint::checkstyle::project::{Config, Module, Reported};
use rasp_java::token::SyntaxError;

type Places = BTreeSet<(String, u32, u32)>;

fn read(path: &str) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn wanted(gold: &str, names: &BTreeSet<String>) -> BTreeMap<String, Places> {
    let mut wanted: BTreeMap<String, Places> = BTreeMap::new();
    for line in read(gold).lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [path, line, column, rule] = parts.as_slice() else {
            continue;
        };
        if names.contains(*rule) {
            let number = |text: &str| text.parse().unwrap_or(0);
            let place = ((*rule).to_owned(), number(line), number(column));
            _ = wanted.entry((*path).to_owned()).or_default().insert(place);
        }
    }
    wanted
}

fn load(rules: &str, root: &Module) -> Result<Config, Vec<String>> {
    let folder = Path::new(rules).parent().unwrap_or_else(|| Path::new(""));
    Config::with_files(root, &|name| {
        std::fs::read_to_string(folder.join(name)).ok()
    })
}

fn keep(rules: &str, group: &Module, only: &[String], names: &mut BTreeSet<String>) -> Module {
    let mut kept = Module {
        children: Vec::new(),
        ..group.clone()
    };
    for module in &group.children {
        if module.name == "TreeWalker" {
            kept.children.push(keep(rules, module, only, names));
            continue;
        }
        if !only.is_empty() && !only.contains(&module.name) {
            continue;
        }
        let alone = Module {
            children: vec![module.clone()],
            ..kept.clone()
        };
        let alone = if group.name == "TreeWalker" {
            Module {
                name: "Checker".to_owned(),
                children: vec![alone],
                ..Module::default()
            }
        } else {
            alone
        };
        match load(rules, &alone) {
            Ok(_) => {
                let ids = module.properties.iter().filter(|(name, _)| name == "id");
                names.extend(ids.map(|(_, id)| id.clone()));
                kept.children.push(module.clone());
            }
            Err(missing) if !only.is_empty() => println!("not supported: {missing:?}"),
            Err(_) => {}
        }
    }
    kept
}

fn check(
    config: &Config,
    path: &str,
    text: &str,
    is_first: bool,
) -> Result<Vec<Reported>, SyntaxError> {
    if is_first {
        config.check_first(path, text)
    } else {
        config.check(path, text)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [rules, base, gold, list, diff, only @ ..] = args.as_slice() else {
        println!("project UNION.xml BASE GOLD.tsv LIST DIFF [RULE]...");
        return;
    };
    let mut names = BTreeSet::new();
    let root = Module::parse(&read(rules)).unwrap_or_default();
    let Ok(config) = load(rules, &keep(rules, &root, only, &mut names)) else {
        println!("the rules do not load together");
        return;
    };
    let wanted = wanted(gold, &names);
    let files = read(list);
    let files: Vec<&str> = files.lines().collect();
    let firsts = config.firsts(files.iter().copied());
    let next = AtomicUsize::new(0);
    let counts: Mutex<BTreeMap<String, [usize; 3]>> = Mutex::default();
    let out: Mutex<String> = Mutex::default();
    std::thread::scope(|scope| {
        let work = || {
            let take = || {
                let index = next.fetch_add(1, Ordering::Relaxed);
                files.get(index).zip(firsts.get(index))
            };
            while let Some((path, is_first)) = take() {
                let full = Path::new(base).join(path).to_string_lossy().into_owned();
                let source = read(&full);
                let found: Places = match check(&config, &full, &source, *is_first) {
                    Ok(found) => found
                        .into_iter()
                        .map(|one| (one.rule, one.line, one.column.unwrap_or(0)))
                        .collect(),
                    Err(error) => {
                        println!("{path}: {error:?}");
                        continue;
                    }
                };
                let empty = Places::new();
                let wanted = wanted.get(*path).unwrap_or(&empty);
                let (Ok(mut counts), Ok(mut out)) = (counts.lock(), out.lock()) else {
                    return;
                };
                for place in found.union(wanted) {
                    let (at, word) = match (found.contains(place), wanted.contains(place)) {
                        (true, true) => (0, ""),
                        (false, _) => (1, "missing"),
                        _ => (2, "extra"),
                    };
                    if let Some(count) = counts.entry(place.0.clone()).or_default().get_mut(at) {
                        *count += 1;
                    }
                    if at > 0 {
                        _ = writeln!(out, "{word} {} {path}:{}:{}", place.0, place.1, place.2);
                    }
                }
            }
        };
        for _ in 0..4 {
            let builder = std::thread::Builder::new().stack_size(1 << 29);
            drop(builder.spawn_scoped(scope, work));
        }
    });
    let counts = counts.into_inner().unwrap_or_default();
    println!("{:>9} {:>9} {:>9}  rule", "same", "missing", "extra");
    for name in &names {
        let [same, missing, extra] = counts.get(name).copied().unwrap_or_default();
        println!("{same:>9} {missing:>9} {extra:>9}  {name}");
    }
    drop(std::fs::write(diff, out.into_inner().unwrap_or_default()));
}
