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

type Names = BTreeSet<&'static str>;

struct Package {
    names: Names,
    exports: BTreeMap<String, Names>,
}

fn package(folder: &Path, known: &Libraries) -> Option<Package> {
    let mut files = Vec::new();
    libraries(&folder.join("lib"), &mut files);
    let mut package = Package {
        names: Names::new(),
        exports: BTreeMap::new(),
    };
    for file in files {
        let found = known.core_names(&file)?;
        package.names.extend(found.declared);
        for (uri, names) in found.exported {
            if let Some(path) = uri.strip_prefix("package:")
                && !names.is_empty()
            {
                let name = path.split('/').next().unwrap_or(path).to_owned();
                package.exports.entry(name).or_default().extend(names);
            }
        }
    }
    package
        .exports
        .retain(|name, _| !FLUTTER.contains(&name.as_str()));
    Some(package)
}

fn main() {
    let corpus = std::env::args().nth(1).unwrap();
    let known = Libraries::default();
    let mut packages = BTreeMap::new();
    for entry in std::fs::read_dir(corpus).unwrap() {
        let folder = entry.unwrap().path();
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        if let Some((name, _)) = name.rsplit_once('-')
            && let Some(package) = package(&folder, &known)
        {
            packages.insert(name.to_owned(), package);
        }
    }
    loop {
        let before: BTreeMap<String, Names> = packages
            .iter()
            .map(|(name, package)| (name.clone(), package.names.clone()))
            .collect();
        packages.retain(|_, package| {
            for (name, shown) in &package.exports {
                let Some(names) = before.get(name) else {
                    return false;
                };
                package.names.extend(names.intersection(shown));
            }
            !package.names.contains("print")
        });
        let is_done = packages.len() == before.len()
            && packages
                .iter()
                .all(|(name, package)| before.get(name) == Some(&package.names));
        if is_done {
            break;
        }
    }
    for (name, package) in packages {
        let line: Vec<&str> = std::iter::once(&*name).chain(package.names).collect();
        println!("{}", line.join(" "));
    }
}
