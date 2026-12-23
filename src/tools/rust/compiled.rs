use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
struct Artifact {
    package_id: String,
    target: Target,
    filenames: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Target {
    src_path: PathBuf,
}

#[derive(Default)]
pub(super) struct Compiled {
    files: HashSet<PathBuf>,
    unsure: bool,
}

fn is_foreign(package_id: &str) -> bool {
    ["registry+", "sparse+", "git+"]
        .iter()
        .any(|source| package_id.contains(source))
}

fn sources(dep_info: &str) -> impl Iterator<Item = PathBuf> {
    dep_info
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.trim_end().strip_suffix(':'))
        .map(|path| PathBuf::from(path.replace("\\ ", " ")))
}

fn dep_infos(artifact: &Path) -> Vec<PathBuf> {
    let (Some(folder), Some(stem)) = (artifact.parent(), artifact.file_stem()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy();
    let own = folder.join(format!("{}.d", stem.strip_prefix("lib").unwrap_or(&stem)));
    if own.is_file() {
        return vec![own];
    }
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "d"))
        .collect()
}

impl Compiled {
    pub(super) fn add(&mut self, workspace: &Path, event: &str) {
        let Ok(artifact) = serde_json::from_str::<Artifact>(event) else {
            self.unsure = true;
            return;
        };
        if is_foreign(&artifact.package_id) {
            return;
        }
        self.insert(&artifact.target.src_path);
        let infos: Vec<PathBuf> = artifact
            .filenames
            .iter()
            .flat_map(|file| dep_infos(file))
            .collect();
        self.unsure |= infos.is_empty();
        for info in infos {
            match std::fs::read_to_string(info) {
                Ok(text) => sources(&text).for_each(|file| self.insert(&workspace.join(file))),
                Err(_) => self.unsure = true,
            }
        }
    }

    fn insert(&mut self, file: &Path) {
        _ = self
            .files
            .insert(dunce::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()));
    }

    pub(super) fn leaves_out(&self, file: &Path) -> bool {
        !self.unsure
            && !self.files.is_empty()
            && !self
                .files
                .contains(&dunce::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::sources;

    #[test]
    fn dep_info_names_each_source_once() {
        let text = "/t/a-1.d: src/lib.rs src/x\\ y/z.rs\n\n/t/liba-1.rmeta: src/lib.rs src/x\\ y/z.rs\n\nsrc/lib.rs:\nsrc/x\\ y/z.rs:\nC:\\work\\a.rs:\n\n# env-dep:CLIPPY_ARGS=\n# env-dep:X:\n";
        assert_eq!(
            sources(text).collect::<Vec<_>>(),
            ["src/lib.rs", "src/x y/z.rs", "C:\\work\\a.rs"].map(PathBuf::from)
        );
    }
}
