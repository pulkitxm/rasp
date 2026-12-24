use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::{Found, is_go, is_vetted, reported};
use crate::tools::FileFailure;
use crate::tools::Linter;

type Folders<'a> = BTreeMap<&'a Path, Vec<&'a Path>>;

fn folders<'a>(root: &Path, files: &'a [PathBuf]) -> Folders<'a> {
    let mut folders = Folders::new();
    for file in files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if is_go(&name)
            && !name.starts_with(['_', '.'])
            && let Some(dir) = file.parent()
        {
            folders.entry(dir).or_default().push(file);
        }
    }
    folders.retain(|dir, _| {
        is_vetted(root, dir) && !dir.ancestors().any(|dir| dir.join("go.mod").is_file())
    });
    folders
}

fn siblings(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_go(&name) && !name.starts_with(['_', '.']) && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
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
        path: crate::engine::relative(root, path),
        reason,
    };
    let mut failed = Vec::new();
    let mut texts = Vec::new();
    for path in
        siblings(dir).unwrap_or_else(|_| files.iter().map(|file| file.to_path_buf()).collect())
    {
        let is_asked = files.contains(&&*path);
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match std::fs::read_to_string(&path) {
            Ok(text) => texts.push((name, text, is_asked)),
            Err(error) if is_asked => {
                failed.push(failure(&path, format!("it cannot be read: {error}")))
            }
            Err(_) => {}
        }
    }
    let sources: Vec<_> = texts
        .iter()
        .map(|(name, text, _)| rasp_go::Source { name, text })
        .collect();
    let Some(mut findings) = rasp_go::vet_loose(platform, &sources) else {
        failed.push(failure(dir, "its Go files could not be checked".to_owned()));
        return (Vec::new(), failed);
    };
    findings.retain(|finding| {
        texts
            .iter()
            .any(|(name, _, is_asked)| *is_asked && *name == finding.file)
    });
    (reported(root, dir, findings), failed)
}

pub(super) fn vet(root: &Path, files: &[PathBuf]) -> (Vec<Found>, Vec<FileFailure>) {
    let platform = rasp_go::Platform::named(|name| std::env::var(name).ok());
    let vetted: Vec<_> = folders(root, files)
        .into_par_iter()
        .map(|(dir, files)| vet_folder(&platform, root, dir, &files))
        .collect();
    let (found, failed): (Vec<_>, Vec<_>) = vetted.into_iter().unzip();
    (
        found.into_iter().flatten().collect(),
        failed.into_iter().flatten().collect(),
    )
}

pub(crate) fn outside_modules(root: &Path, files: &[PathBuf]) -> Option<String> {
    let folders = folders(root, files);
    let count: usize = folders.values().map(Vec::len).sum();
    if count == 0 || !super::available() {
        return None;
    }
    let every: BTreeSet<&Path> = files
        .iter()
        .filter(|file| file.extension().is_some_and(|extension| extension == "go"))
        .filter_map(|file| file.parent())
        .collect();
    let chosen = folders.keys().map(|dir| dir.to_path_buf()).collect();
    let names = super::partial::covering(root, root, &chosen, &every).join(", ");
    let (files, are) = if count == 1 {
        ("file", "is")
    } else {
        ("files", "are")
    };
    Some(format!(
        "{count} Go {files} {are} in no module, so go vet cannot load them and they were only checked for what vet finds without types: {names}"
    ))
}
