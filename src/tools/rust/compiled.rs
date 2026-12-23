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

#[derive(Deserialize)]
struct Told {
    target: Source,
}

#[derive(Deserialize)]
struct Source {
    #[serde(default)]
    kind: Vec<String>,
    src_path: PathBuf,
}

struct Stopped {
    source: PathBuf,
    is_build_script: bool,
    is_compiled: bool,
}

impl Stopped {
    fn holds(&self, file: &Path) -> bool {
        let is_other_program = file
            .file_name()
            .is_some_and(|name| name == "main.rs" || name == "lib.rs" || name == "build.rs");
        *file == *self.source
            || (!self.is_build_script
                && !is_other_program
                && self
                    .source
                    .parent()
                    .is_some_and(|folder| file.starts_with(folder)))
    }
}

pub(super) const NOT_COMPILED: &str = "in a package that does not compile";
pub(super) const NOT_REACHED: &str = "not reached, because clippy stopped at an error before";
pub(super) const NO_TARGET: &str = "not compiled by any target of its package here";

#[derive(Default)]
pub(super) struct Compiled {
    stopped: Vec<Stopped>,
    refused: bool,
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
        .filter(|line| !line.starts_with("# "))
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

fn resolved(file: &Path) -> PathBuf {
    dunce::canonicalize(file).unwrap_or_else(|_| file.to_path_buf())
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
        _ = self.files.insert(resolved(file));
    }

    pub(super) fn stop_at(&mut self, event: &str, is_compiled: bool) {
        if let Ok(Told { target }) = serde_json::from_str(event) {
            self.stopped.push(Stopped {
                is_build_script: target.kind.iter().any(|kind| kind == "custom-build"),
                source: resolved(&target.src_path),
                is_compiled,
            });
        }
    }

    pub(super) const fn refuse(&mut self) {
        self.refused = true;
    }

    pub(super) fn why_not(&self, file: &Path) -> Option<&'static str> {
        let file = resolved(file);
        if self.files.contains(&file) || (!self.refused && (self.unsure || self.files.is_empty())) {
            return None;
        }
        if !self.refused {
            return Some(NO_TARGET);
        }
        let mut holding = self.stopped.iter().filter(|stopped| stopped.holds(&file));
        match holding.next() {
            None => Some(NOT_REACHED),
            Some(first) if first.is_compiled && holding.all(|stopped| stopped.is_compiled) => None,
            Some(_) => Some(NOT_COMPILED),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Compiled, NOT_COMPILED, NOT_REACHED, sources};

    #[test]
    fn an_error_covers_the_files_below_its_target_and_no_other_program() {
        let event = |source: &str, kind: &str| {
            format!(r#"{{"target":{{"kind":["{kind}"],"src_path":"{source}"}}}}"#)
        };
        let mut compiled = Compiled::default();
        compiled.refuse();
        compiled.stop_at(&event("/w/a/src/lib.rs", "lib"), true);
        compiled.stop_at(&event("/w/b/src/lib.rs", "lib"), false);
        compiled.stop_at(&event("/w/c/build.rs", "custom-build"), false);
        for (file, why) in [
            ("/w/a/src/lib.rs", None),
            ("/w/a/src/deep/x.rs", None),
            ("/w/a/src/main.rs", Some(NOT_REACHED)),
            ("/w/a/tests/t.rs", Some(NOT_REACHED)),
            ("/w/b/src/x.rs", Some(NOT_COMPILED)),
            ("/w/c/build.rs", Some(NOT_COMPILED)),
            ("/w/c/src/lib.rs", Some(NOT_REACHED)),
        ] {
            assert_eq!(compiled.why_not(&PathBuf::from(file)), why, "{file}");
        }
    }

    #[test]
    fn dep_info_names_each_source_once() {
        let text = "/t/a-1.d: src/lib.rs src/x\\ y/z.rs\n\n/t/liba-1.rmeta: src/lib.rs src/x\\ y/z.rs\n\nsrc/lib.rs:\nsrc/x\\ y/z.rs:\nC:\\work\\a.rs:\n\n# env-dep:CLIPPY_ARGS=\n# env-dep:X:\n#m.rs:\n";
        assert_eq!(
            sources(text).collect::<Vec<_>>(),
            ["src/lib.rs", "src/x y/z.rs", "C:\\work\\a.rs", "#m.rs"].map(PathBuf::from)
        );
    }
}
