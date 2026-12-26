#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_applying = args.get(1).is_some_and(|arg| arg == "--apply");
    let mut files = Vec::new();
    collect(Path::new(&args[0]), &mut files);
    files.sort();
    let cache = rasp_dart::config::ConfigCache::default();
    let libraries = rasp_dart::lint::Libraries::default();
    let mut fixed = Vec::new();
    for file in &files {
        let (Ok(settings), Ok(source)) = (cache.settings(file), std::fs::read_to_string(file))
        else {
            continue;
        };
        let options = &settings.options;
        let Ok(found) = rasp_dart::lint::lint(&source, file, options, &settings, &libraries) else {
            continue;
        };
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for finding in &found.findings {
            *counts.entry(finding.rule).or_default() += 1;
        }
        for (rule, count) in counts {
            println!("{rule}\t{}\t{count}", file.display());
        }
        if is_applying && !found.findings.is_empty() {
            let fix =
                |source: &str| rasp_dart::lint::fix(source, file, options, &settings, &libraries);
            let once = match fix(&source) {
                Ok(once) => once,
                Err(error) => {
                    println!("unfixed\t{}\t{error}", file.display());
                    continue;
                }
            };
            if fix(&once).unwrap() != once {
                println!("unstable\t{}\t1", file.display());
            }
            if once != source {
                fixed.push((file, once));
            }
        }
    }
    for (file, text) in fixed {
        std::fs::write(file, text).unwrap();
    }
}
