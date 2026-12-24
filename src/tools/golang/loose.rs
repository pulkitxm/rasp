use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::partial::{covering, shown};
use super::{Found, is_go, package_dirs, reported};
use crate::tools::{FileFailure, Linter};

type Folders<'a> = BTreeMap<&'a Path, Vec<&'a Path>>;

fn every_folder(files: &[PathBuf]) -> Folders<'_> {
    let mut folders = Folders::new();
    for file in files.iter().filter(|file| is_go(&name(file))) {
        if let Some(dir) = file.parent() {
            folders.entry(dir).or_default().push(file);
        }
    }
    folders
}

fn folders(files: &[PathBuf]) -> Folders<'_> {
    let mut folders = every_folder(files);
    folders.retain(|dir, _| !dir.ancestors().any(|dir| dir.join("go.mod").is_file()));
    folders
}

fn is_left_out(root: &Path, dir: &Path) -> bool {
    dir.strip_prefix(root).is_ok_and(|dir| {
        dir.components()
            .any(|part| part.as_os_str() == "testdata" || part.as_os_str() == "vendor")
    })
}

fn name(file: &Path) -> String {
    file.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn siblings(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if is_go(&name(&path)) && path.is_file() {
            paths.push(path);
        }
    }
    Ok(paths)
}

fn vet_folder(
    platform: &rasp_go::Platform,
    root: &Path,
    dir: &Path,
    files: &[&Path],
) -> (Vec<Found>, Vec<FileFailure>) {
    let failure = |path: &Path, reason: String| FileFailure {
        tool: Linter::Govet.tool(),
        path: shown(root, path),
        reason,
    };
    let mut failed = Vec::new();
    let mut texts = Vec::new();
    for file in files {
        match std::fs::read_to_string(file) {
            Ok(text) => texts.push((name(file), text)),
            Err(error) => failed.push(failure(file, format!("it cannot be read: {error}"))),
        }
    }
    let asked: HashSet<String> = files.iter().map(|file| name(file)).collect();
    let mut is_whole = failed.is_empty();
    match siblings(dir) {
        Ok(others) => {
            for other in others.iter().filter(|other| !asked.contains(&name(other))) {
                match std::fs::read_to_string(other) {
                    Ok(text) => texts.push((name(other), text)),
                    Err(_) => is_whole = false,
                }
            }
        }
        Err(_) => is_whole = false,
    }
    texts.sort();
    let sources: Vec<_> = texts
        .iter()
        .map(|(name, text)| rasp_go::Source { name, text })
        .collect();
    let Some(mut findings) = rasp_go::vet_loose(platform, &sources, is_whole) else {
        failed.push(failure(dir, "its Go files could not be checked".to_owned()));
        return (Vec::new(), failed);
    };
    findings.retain(|finding| asked.contains(&finding.file));
    (reported(root, dir, findings), failed)
}

fn vet_folders(root: &Path, folders: Folders<'_>) -> (Vec<Found>, Vec<FileFailure>) {
    flat(
        folders
            .into_par_iter()
            .map(|(dir, files)| vet_folder(super::platform(), root, dir, &files))
            .collect(),
    )
}

fn flat(vetted: Vec<(Vec<Found>, Vec<FileFailure>)>) -> (Vec<Found>, Vec<FileFailure>) {
    let (found, failed): (Vec<_>, Vec<_>) = vetted.into_iter().unzip();
    (
        found.into_iter().flatten().collect(),
        failed.into_iter().flatten().collect(),
    )
}

pub(super) fn vet(root: &Path, files: &[PathBuf]) -> (Vec<Found>, Vec<FileFailure>) {
    let mut folders = folders(files);
    folders.retain(|dir, _| !is_left_out(root, dir));
    vet_folders(root, folders)
}

fn package_folders(files: &[PathBuf], is_asked: impl Fn(&Path) -> bool) -> Folders<'_> {
    let dirs: BTreeSet<&Path> = package_dirs(files)
        .into_iter()
        .filter(|(module, _)| is_asked(module))
        .map(|(_, dir)| dir)
        .collect();
    let mut folders = every_folder(files);
    folders.retain(|dir, _| dirs.contains(dir));
    folders
}

pub(super) fn vet_module(
    root: &Path,
    module: &Path,
    files: &[PathBuf],
) -> (Vec<Found>, Vec<FileFailure>) {
    vet_folders(root, package_folders(files, |home| home == module))
}

fn vet_left_out_of(
    platform: &rasp_go::Platform,
    root: &Path,
    dir: &Path,
    files: &[&Path],
) -> (Vec<Found>, Vec<FileFailure>) {
    let failure = |path: &Path, reason: String| FileFailure {
        tool: Linter::Govet.tool(),
        path: shown(root, path),
        reason,
    };
    let asked: HashSet<String> = files.iter().map(|file| name(file)).collect();
    let mut failed = Vec::new();
    let mut texts = Vec::new();
    let mut left_out = HashSet::new();
    for path in siblings(dir).unwrap_or_default() {
        let name = name(&path);
        let is_asked = asked.contains(&name);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if is_asked {
                    failed.push(failure(&path, format!("it cannot be read: {error}")));
                }
                continue;
            }
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let source = rasp_go::Source {
            name: &name,
            text: &text,
        };
        if is_asked && !platform.builds(&source) {
            if std::str::from_utf8(&bytes).is_err() {
                failed.push(failure(&path, "it is not valid UTF-8".to_owned()));
                continue;
            }
            _ = left_out.insert(name.clone());
        }
        texts.push((name, text));
    }
    if left_out.is_empty() {
        return (Vec::new(), failed);
    }
    texts.sort();
    let sources: Vec<_> = texts
        .iter()
        .map(|(name, text)| rasp_go::Source { name, text })
        .collect();
    let Some(mut findings) = rasp_go::vet_left_out(platform, &sources) else {
        failed.push(failure(dir, "its Go files could not be checked".to_owned()));
        return (Vec::new(), failed);
    };
    findings.retain(|finding| left_out.contains(&finding.file));
    (reported(root, dir, findings), failed)
}

pub(super) fn vet_left_out(root: &Path, files: &[PathBuf]) -> (Vec<Found>, Vec<FileFailure>) {
    flat(
        package_folders(files, |_| true)
            .into_par_iter()
            .map(|(dir, files)| vet_left_out_of(super::platform(), root, dir, &files))
            .collect(),
    )
}

fn is_without_package(files: &[PathBuf]) -> impl Fn(&Path) -> bool {
    let vetted: BTreeSet<&Path> = package_dirs(files)
        .into_iter()
        .map(|(module, _)| module)
        .collect();
    move |dir| {
        let module = dir.ancestors().find(|dir| dir.join("go.mod").is_file());
        module.is_some_and(|module| !vetted.contains(module))
    }
}

pub(crate) fn outside_modules(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let (mut left_out, checked): (Folders<'_>, Folders<'_>) = folders(files)
        .into_iter()
        .partition(|(dir, _)| is_left_out(root, dir));
    let mut inside = every_folder(files);
    let is_without_package = is_without_package(files);
    inside.retain(|dir, _| is_without_package(dir));
    left_out.extend(inside);
    let every: BTreeSet<&Path> = files
        .iter()
        .filter(|file| is_go(&name(file)))
        .filter_map(|file| file.parent())
        .chain([root])
        .collect();
    let told = |folders: &Folders<'_>, what: &str| {
        let count: usize = folders.values().map(Vec::len).sum();
        let files = if count == 1 { "file is" } else { "files are" };
        let chosen = folders.keys().map(|dir| dir.to_path_buf()).collect();
        let names = covering(root, root, &chosen, &every).join(", ");
        (count > 0).then(|| format!("{count} Go {files} {what}: {names}"))
    };
    let checked = super::available()
        .then(|| {
            told(
                &checked,
                "in no module, so go vet only ran the checks that need no types",
            )
        })
        .flatten();
    let left_out = told(
        &left_out,
        "in folders that Go leaves out, such as testdata and vendor, so go vet did not run",
    );
    checked.into_iter().chain(left_out).collect()
}
