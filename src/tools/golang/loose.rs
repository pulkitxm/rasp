use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::partial::{covering, shown};
use super::{Found, is_go, package_dirs, reported};
use crate::tools::{FileFailure, Linter};

type Folders<'a> = BTreeMap<&'a Path, Vec<&'a Path>>;

fn folders(files: &[PathBuf]) -> Folders<'_> {
    let mut folders = Folders::new();
    for file in files.iter().filter(|file| is_go(&name(file))) {
        if let Some(dir) = file.parent() {
            folders.entry(dir).or_default().push(file);
        }
    }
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
    let vetted: Vec<_> = folders
        .into_par_iter()
        .map(|(dir, files)| vet_folder(super::platform(), root, dir, &files))
        .collect();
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

pub(super) fn vet_module(
    root: &Path,
    module: &Path,
    files: &[PathBuf],
) -> (Vec<Found>, Vec<FileFailure>) {
    let dirs = package_dirs(files);
    let mut folders = Folders::new();
    for file in files.iter().filter(|file| is_go(&name(file))) {
        if let Some(dir) = file.parent()
            && dirs.contains(&(module, dir))
        {
            folders.entry(dir).or_default().push(file);
        }
    }
    vet_folders(root, folders)
}

pub(crate) fn outside_modules(root: &Path, files: &[PathBuf]) -> Vec<String> {
    let (left_out, checked): (Folders<'_>, Folders<'_>) = folders(files)
        .into_iter()
        .partition(|(dir, _)| is_left_out(root, dir));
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
        "in testdata or vendor folders outside every module, so go vet did not run",
    );
    checked.into_iter().chain(left_out).collect()
}
