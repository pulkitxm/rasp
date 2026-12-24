use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::partial::{covering, shown};
use super::{Found, is_go, is_vetted, package_dirs, reported};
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

fn home<'a>(root: &'a Path, dir: &'a Path) -> &'a Path {
    dir.ancestors()
        .find(|dir| dir.join("go.mod").is_file())
        .unwrap_or(root)
}

fn is_left_out(root: &Path, dir: &Path) -> bool {
    let home = home(root, dir);
    if home.join("go.mod").is_file() {
        return !is_vetted(home, dir);
    }
    dir.strip_prefix(home).is_ok_and(|dir| {
        dir.components()
            .any(|part| part.as_os_str() == "testdata" || part.as_os_str() == "vendor")
    })
}

fn is_hidden(file: &Path) -> bool {
    name(file).starts_with(['_', '.'])
}

fn is_named(root: &Path, file: &Path, targets: &[PathBuf]) -> bool {
    let Some(dir) = file.parent() else {
        return false;
    };
    let is_skipped = is_hidden(file) || is_left_out(root, dir);
    is_skipped
        && targets.iter().any(|target| {
            target == file
                || !is_hidden(file)
                    && dir.starts_with(target)
                    && is_left_out(root, target)
                    && is_vetted(target, dir)
        })
}

struct Loose<'a> {
    checked: Folders<'a>,
    left_out: Folders<'a>,
}

fn loose<'a>(root: &Path, files: &'a [PathBuf]) -> Loose<'a> {
    let mut folders = every_folder(files);
    folders.retain(|dir, _| !home(root, dir).join("go.mod").is_file());
    let (left_out, checked) = folders
        .into_iter()
        .partition(|(dir, _)| is_left_out(root, dir));
    Loose { checked, left_out }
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
    vet_folders(root, loose(root, files).checked)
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
        if is_hidden(&path) {
            continue;
        }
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

pub(crate) fn unvetted(root: &Path, files: &[PathBuf], targets: &[PathBuf]) -> Vec<String> {
    let every = every_folder(files);
    let Loose {
        checked,
        mut left_out,
    } = loose(root, files);
    for (dir, files) in &every {
        if home(root, dir).join("go.mod").is_file() {
            let mut named = files.clone();
            named.retain(|file| is_named(root, file, targets));
            if !named.is_empty() {
                left_out.extend([(*dir, named)]);
            }
        }
    }
    let every: BTreeSet<&Path> = every.into_keys().chain([root]).collect();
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
        "left out by Go, as everything in testdata and vendor folders is, so go vet did not run",
    );
    checked.into_iter().chain(left_out).collect()
}
