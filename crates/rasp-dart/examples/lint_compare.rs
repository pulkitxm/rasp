#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

type Key = (String, PathBuf, usize, usize);

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(path).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_symlink() || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect(&path, files);
        } else if name.ends_with(".dart") {
            files.push(path);
        }
    }
}

fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => fields.last_mut().unwrap().extend(chars.next()),
            '|' => fields.push(String::new()),
            _ => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

fn show(name: &str, [expected, missing, extra, unchecked]: [usize; 4]) {
    println!(
        "{name}: {expected} expected, {missing} missing, {extra} extra, {unchecked} reported as not checked"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&args[0]).unwrap()).unwrap();
    let enabled: BTreeSet<String> = rasp_dart::lint::RULES
        .iter()
        .map(|rule| (*rule).to_owned())
        .collect();
    let mut expected: BTreeSet<Key> = BTreeSet::new();
    let mut files = Vec::new();
    let mut broken = BTreeSet::new();
    let results = report["results"].as_array().unwrap();
    for unit in results.iter().filter(|unit| unit["error"].is_null()) {
        for folder in unit["units"].as_array().unwrap() {
            collect(Path::new(folder.as_str().unwrap()), &mut files);
        }
        for line in unit["lints"].as_array().unwrap() {
            let fields = fields(line.as_str().unwrap());
            let rule = fields[2].to_lowercase();
            if enabled.contains(&rule) {
                _ = expected.insert((
                    rule,
                    PathBuf::from(&fields[3]),
                    fields[4].parse().unwrap(),
                    fields[5].parse().unwrap(),
                ));
            }
        }
        for line in unit["syntax"].as_array().unwrap() {
            _ = broken.insert(PathBuf::from(&fields(line.as_str().unwrap())[3]));
        }
    }
    let cache = rasp_dart::config::ConfigCache::default();
    let libraries = rasp_dart::lint::Libraries::default();
    let mut actual: BTreeSet<Key> = BTreeSet::new();
    let start = std::time::Instant::now();
    let mut skipped = BTreeSet::new();
    let mut unchecked: BTreeSet<(String, PathBuf)> = BTreeSet::new();
    for file in &files {
        let Ok(settings) = cache.settings(file) else {
            _ = skipped.insert(file.clone());
            continue;
        };
        let Ok(source) = std::fs::read_to_string(file) else {
            _ = skipped.insert(file.clone());
            continue;
        };
        match rasp_dart::lint::lint(&source, file, &settings.options, &settings, &libraries) {
            Ok(linted) => {
                for rule in linted.uncertain {
                    _ = unchecked.insert((rule.to_owned(), file.clone()));
                }
                actual.extend(linted.findings.into_iter().map(|finding| {
                    (
                        finding.rule.to_owned(),
                        file.clone(),
                        finding.line,
                        finding.column,
                    )
                }));
            }
            Err(error) => {
                if !broken.contains(file) {
                    println!("rejected {} {error}", file.display());
                }
                _ = skipped.insert(file.clone());
            }
        }
    }
    expected.retain(|key| !skipped.contains(&key.1));
    let mut counts: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    for key in &expected {
        let entry = counts.entry(&key.0).or_default();
        entry[0] += 1;
        if actual.contains(key) {
            continue;
        }
        if unchecked.contains(&(key.0.clone(), key.1.clone())) {
            entry[3] += 1;
            if args.get(1) == Some(&key.0) {
                println!(
                    "unchecked {} {}:{}:{}",
                    key.0,
                    key.1.display(),
                    key.2,
                    key.3
                );
            }
        } else {
            entry[1] += 1;
            if args.get(1).is_none_or(|rule| *rule == key.0) {
                println!("missing {} {}:{}:{}", key.0, key.1.display(), key.2, key.3);
            }
        }
    }
    for key in &actual {
        if !expected.contains(key) {
            counts.entry(&key.0).or_default()[2] += 1;
            if args.get(1).is_none_or(|rule| *rule == key.0) {
                println!("extra {} {}:{}:{}", key.0, key.1.display(), key.2, key.3);
            }
        }
    }
    println!(
        "{} files, {} skipped, {:?}",
        files.len(),
        skipped.len(),
        start.elapsed()
    );
    let mut total = [0; 4];
    for (rule, counts) in counts {
        for (sum, count) in total.iter_mut().zip(counts) {
            *sum += count;
        }
        show(rule, counts);
    }
    show("total", total);
    std::process::exit(i32::from(total[1] + total[2] > 0));
}
