#![expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a development tool stops at the first problem"
)]

use std::path::{Path, PathBuf};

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

fn main() {
    let corpus = std::env::args().nth(1).unwrap();
    let cache = rasp_dart::config::ConfigCache::default();
    let known = rasp_dart::lint::Libraries::default();
    let mut packages: Vec<_> = std::fs::read_dir(corpus)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    packages.sort();
    for package in packages {
        let folder = package.file_name().unwrap().to_string_lossy().into_owned();
        let Some((name, _)) = folder.rsplit_once('-') else {
            continue;
        };
        let mut files = Vec::new();
        libraries(&package.join("lib"), &mut files);
        let settings = cache.settings(&package.join("lib/a.dart")).unwrap();
        if !files
            .iter()
            .any(|file| known.may_export_print(file, &settings))
        {
            println!("{name}");
        }
    }
}
