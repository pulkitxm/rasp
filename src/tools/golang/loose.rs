use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::partial::shown;
use super::{Found, ignored, is_go, is_ignored, is_vetted, package_dirs, reported};
use crate::tools::covering::{covering, on_disk, shared};
use crate::tools::{FileFailure, Linter};

pub(super) type Folders<'a> = BTreeMap<&'a Path, Vec<&'a Path>>;

fn every_folder(files: &[PathBuf]) -> Folders<'_> {
    let mut folders = Folders::new();
    for file in files.iter().filter(|file| is_go(&name(file))) {
        if let Some(dir) = file.parent() {
            folders.entry(dir).or_default().push(file);
        }
    }
    folders
}

fn module(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|dir| dir.join("go.mod").is_file())
}

fn is_left_out(root: &Path, dir: &Path) -> bool {
    if let Some(module) = module(dir) {
        return !is_vetted(module, dir) || is_ignored(module, dir, &ignored(module));
    }
    dir.strip_prefix(root).is_ok_and(|dir| {
        dir.components()
            .any(|part| part.as_os_str() == "testdata" || part.as_os_str() == "vendor")
    })
}

fn is_hidden(file: &Path) -> bool {
    name(file).starts_with(['_', '.'])
}

fn failure(root: &Path, path: &Path, reason: String) -> FileFailure {
    FileFailure {
        tool: Linter::Govet.tool(),
        path: shown(root, path),
        reason,
    }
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
    let failure = |path: &Path, reason| failure(root, path, reason);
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

pub(super) fn vet_folders(
    platform: &rasp_go::Platform,
    root: &Path,
    folders: Folders<'_>,
) -> (Vec<Found>, Vec<FileFailure>) {
    flat(
        folders
            .into_par_iter()
            .map(|(dir, files)| vet_folder(platform, root, dir, &files))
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
    let mut folders = every_folder(files);
    folders.retain(|dir, _| module(dir).is_none() && !is_left_out(root, dir));
    if folders.is_empty() {
        return (Vec::new(), Vec::new());
    }
    vet_folders(super::platform(), root, folders)
}

pub(super) fn packages(files: &[PathBuf]) -> BTreeMap<&Path, Folders<'_>> {
    let mut folders = every_folder(files);
    let mut packages: BTreeMap<&Path, Folders<'_>> = BTreeMap::new();
    for (module, dir) in package_dirs(files) {
        let mut files = folders.remove(dir).unwrap_or_default();
        files.retain(|file| !is_hidden(file));
        if !files.is_empty() {
            let packages = packages.entry(module).or_default();
            packages.extend([(dir, files)]);
        }
    }
    packages
}

fn vet_left_out_of(
    platform: &rasp_go::Platform,
    root: &Path,
    dir: &Path,
    files: &[&Path],
) -> (Vec<Found>, Vec<FileFailure>) {
    let failure = |path: &Path, reason| failure(root, path, reason);
    let asked: HashSet<String> = files.iter().map(|file| name(file)).collect();
    let mut failed = Vec::new();
    let mut texts = Vec::new();
    let paths = match siblings(dir) {
        Ok(paths) => paths,
        Err(error) => {
            failed.push(failure(dir, format!("it cannot be read: {error}")));
            return (Vec::new(), failed);
        }
    };
    for path in paths.iter().filter(|path| !is_hidden(path)) {
        let name = name(path);
        let is_asked = asked.contains(&name);
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if is_asked {
                    failed.push(failure(path, format!("it cannot be read: {error}")));
                }
                continue;
            }
        };
        let is_text = std::str::from_utf8(&bytes).is_ok();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let source = rasp_go::Source {
            name: &name,
            text: &text,
        };
        if is_asked && !is_text && !platform.builds(&source) {
            failed.push(failure(path, "it is not valid UTF-8".to_owned()));
            continue;
        }
        texts.push((name, text));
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
    findings.retain(|finding| asked.contains(&finding.file));
    (reported(root, dir, findings), failed)
}

pub(super) fn is_told_elsewhere(platform: &rasp_go::Platform, root: &Path, path: &str) -> bool {
    let path = root.join(path);
    let name = name(&path);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let source = rasp_go::Source {
                name: &name,
                text: &text,
            };
            is_go(&name) && !platform.builds(&source)
        }
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

pub(super) fn vet_left_out(
    platform: &rasp_go::Platform,
    root: &Path,
    folders: Folders<'_>,
) -> (Vec<Found>, Vec<FileFailure>) {
    flat(
        folders
            .into_par_iter()
            .map(|(dir, files)| vet_left_out_of(platform, root, dir, &files))
            .collect(),
    )
}

fn is_named(root: &Path, dir: &Path, targets: &HashSet<&Path>) -> bool {
    dir.ancestors()
        .any(|dir| targets.contains(dir) && is_left_out(root, dir))
}

fn told(
    folders: &Folders<'_>,
    mut names: Vec<String>,
    root: &Path,
    every: &BTreeSet<&Path>,
    what: &str,
) -> Option<String> {
    let count = names.len() + folders.values().map(Vec::len).sum::<usize>();
    if count == 0 {
        return None;
    }
    let chosen = folders.keys().map(|dir| dir.to_path_buf()).collect();
    if let Some(top) = shared(&chosen) {
        let beside = on_disk(top, "go");
        let beside = beside.iter().filter_map(|file| file.parent());
        let every = every.iter().copied().chain(beside).collect();
        names.extend(covering(root, top, &chosen, &every));
    }
    names.sort();
    let files = if count == 1 { "file is" } else { "files are" };
    Some(format!("{count} Go {files} {what}: {}", names.join(", ")))
}

pub(crate) fn unvetted(root: &Path, files: &[PathBuf], targets: &[PathBuf]) -> Vec<String> {
    let targets: HashSet<&Path> = targets.iter().map(PathBuf::as_path).collect();
    let folders = every_folder(files);
    let every: BTreeSet<&Path> = folders.keys().copied().chain([root]).collect();
    let mut checked = Folders::new();
    let mut left_out = Folders::new();
    let mut hidden = Vec::new();
    for (dir, mut files) in folders {
        if module(dir).is_none() {
            let folders = if is_left_out(root, dir) {
                &mut left_out
            } else {
                &mut checked
            };
            folders.extend([(dir, files)]);
            continue;
        }
        if !is_named(root, dir, &targets) {
            files.retain(|file| targets.contains(file));
        }
        if files.is_empty() {
            continue;
        }
        if is_left_out(root, dir) {
            left_out.extend([(dir, files)]);
        } else {
            let files = files.into_iter().filter(|file| is_hidden(file));
            hidden.extend(files.map(|file| shown(root, file)));
        }
    }
    if !super::available() {
        checked.clear();
    }
    let checked = told(
        &checked,
        Vec::new(),
        root,
        &every,
        "in no module, so go vet only ran the checks that need no types",
    );
    let left_out = told(
        &left_out,
        hidden,
        root,
        &every,
        "left out by Go because of a name such as testdata, vendor or _x.go or an ignore line in go.mod, so go vet did not run",
    );
    checked.into_iter().chain(left_out).collect()
}
