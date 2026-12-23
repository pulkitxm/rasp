#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rasp_dart::config::FLUTTER;
use rasp_dart::lint::Libraries;

fn libraries(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            libraries(&path, files);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "dart")
        {
            files.push(path);
        }
    }
}

fn exported(folder: &Path, known: &Libraries) -> Option<BTreeSet<String>> {
    let mut files = Vec::new();
    libraries(&folder.join("lib"), &mut files);
    let mut packages = BTreeSet::new();
    for file in files {
        for uri in known.exports_that_may_hold_print(&file)? {
            if let Some(path) = uri.strip_prefix("package:") {
                packages.insert(path.split('/').next().unwrap_or(path).to_owned());
            }
        }
    }
    Some(packages)
}

fn main() {
    let corpus = std::env::args().nth(1).unwrap();
    let known = Libraries::default();
    let mut packages = BTreeMap::new();
    for entry in std::fs::read_dir(corpus).unwrap() {
        let folder = entry.unwrap().path();
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        if let Some((name, _)) = name.rsplit_once('-')
            && let Some(exported) = exported(&folder, &known)
        {
            packages.insert(name.to_owned(), exported);
        }
    }
    loop {
        let before = packages.len();
        let left: BTreeSet<String> = packages.keys().cloned().collect();
        packages.retain(|_, exported| {
            exported
                .iter()
                .all(|name| left.contains(name) || FLUTTER.contains(&name.as_str()))
        });
        if packages.len() == before {
            break;
        }
    }
    for name in packages.keys() {
        println!("{name}");
    }
}
