use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use rayon::prelude::*;

const EDITORCONFIG: &str = ".editorconfig";

pub(crate) struct Mirror {
    dir: tempfile::TempDir,
    common: PathBuf,
    pub(crate) targets: Vec<PathBuf>,
    pub(crate) relative: Vec<String>,
}

pub(crate) struct Probe {
    pub(crate) path: PathBuf,
    text: &'static str,
}

impl Probe {
    pub(crate) fn new(dir: &Path, name: &str, text: &'static str) -> Result<Self> {
        let path = dir.join(name);
        std::fs::File::create_new(&path)?.write_all(text.as_bytes())?;
        Ok(Self { path, text })
    }

    pub(crate) fn was_formatted(&self) -> bool {
        std::fs::read_to_string(&self.path).is_ok_and(|text| !text.is_empty() && text != self.text)
    }
}

impl Mirror {
    pub(crate) fn new(files: &[(&Path, &str)]) -> Result<Self> {
        let dir = crate::crash::folder()?;
        let targets = files
            .iter()
            .map(|(path, _)| Ok(mirrored(&std::path::absolute(path)?)))
            .collect::<Result<Vec<_>>>()?;
        let folders: BTreeSet<&Path> = targets.iter().filter_map(|path| path.parent()).collect();
        for folder in folders {
            std::fs::create_dir_all(dir.path().join(folder))?;
        }
        targets
            .par_iter()
            .zip(files)
            .try_for_each(|(target, (_, text))| {
                std::fs::File::create_new(dir.path().join(target))?.write_all(text.as_bytes())
            })?;
        let common = common_dir(&targets);
        let relative = targets
            .iter()
            .map(|target| {
                super::argument(
                    &target
                        .strip_prefix(&common)
                        .unwrap_or(target)
                        .to_string_lossy(),
                )
            })
            .collect();
        Ok(Self {
            dir,
            common,
            targets,
            relative,
        })
    }

    pub(crate) fn root(&self) -> &Path {
        self.dir.path()
    }

    pub(crate) fn cwd(&self) -> PathBuf {
        self.dir.path().join(&self.common)
    }

    pub(crate) fn copy(&self, file: &Path) -> Result<()> {
        write(&self.dir.path().join(mirrored(file)), &std::fs::read(file)?)
    }

    pub(crate) fn place(&self, path: &Path) -> Result<PathBuf> {
        Ok(self.root().join(mirrored(&std::path::absolute(path)?)))
    }

    pub(crate) fn editorconfigs(&self, files: &[(&Path, &str)]) -> Result<()> {
        let folders = folders_above(files)?;
        let mut top = b"root = true\n".to_vec();
        for config in folders.iter().map(|dir| dir.join(EDITORCONFIG)) {
            if !config.is_file() {
                continue;
            }
            if mirrored(&config) == Path::new(EDITORCONFIG) {
                top.extend(std::fs::read(&config)?);
            } else {
                self.copy(&config)?;
            }
        }
        write(&self.root().join(EDITORCONFIG), &top)
    }

    pub(crate) fn write(&self, target: &Path, text: &str) -> Result<()> {
        write(&self.dir.path().join(target), text.as_bytes())
    }

    pub(crate) fn append(&self, target: &Path, text: &str) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.path().join(target))?;
        Ok(file.write_all(text.as_bytes())?)
    }

    pub(crate) fn batches(&self) -> Vec<Range<usize>> {
        batches(&self.relative)
    }

    pub(crate) fn read(&self, target: &Path) -> Result<String> {
        Ok(std::fs::read_to_string(self.dir.path().join(target))?)
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let root = self.dir.path();
        self.targets
            .par_iter()
            .for_each(|target| drop(std::fs::remove_file(root.join(target))));
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::write(path, bytes)?)
}

fn folders_above(files: &[(&Path, &str)]) -> Result<BTreeSet<PathBuf>> {
    let mut folders = BTreeSet::new();
    for (path, _) in files {
        let path = std::path::absolute(path)?;
        for dir in path.ancestors().skip(1) {
            if !folders.insert(dir.to_path_buf()) {
                break;
            }
        }
    }
    Ok(folders)
}

fn mirrored(path: &Path) -> PathBuf {
    path.components()
        .filter(|component| matches!(component, Component::Normal(_)))
        .collect()
}

fn common_dir(targets: &[PathBuf]) -> PathBuf {
    let mut common: Option<Vec<Component<'_>>> = None;
    for target in targets {
        let dir: Vec<_> = target
            .parent()
            .map_or_default(|dir| dir.components().collect());
        common = Some(match common {
            None => dir,
            Some(prefix) => prefix
                .into_iter()
                .zip(dir)
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a)
                .collect(),
        });
    }
    common.unwrap_or_default().into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sources_never_share_a_mirrored_file() {
        let path = std::env::temp_dir().join("a.sh");
        let files = [(path.as_path(), "one"), (path.as_path(), "two")];
        assert!(Mirror::new(&files).is_err());
    }

    #[test]
    fn common_dir_is_the_shared_parent() {
        let targets = [
            PathBuf::from("home/me/app/src/a/One.kt"),
            PathBuf::from("home/me/app/src/b/Two.kt"),
            PathBuf::from("home/me/app/src/Three.kt"),
        ];
        assert_eq!(common_dir(&targets), PathBuf::from("home/me/app/src"));
        assert_eq!(
            common_dir(&targets[..1]),
            PathBuf::from("home/me/app/src/a")
        );
    }

    #[test]
    fn mirror_keeps_each_file_under_one_shared_directory() {
        let source = tempfile::tempdir().unwrap();
        let one = source.path().join("src/a/One.java");
        let two = source.path().join("src/b/Two.java");
        let mirror = Mirror::new(&[(one.as_path(), "one"), (two.as_path(), "two")]).unwrap();
        let texts: Vec<String> = mirror
            .targets
            .iter()
            .map(|target| mirror.read(target).unwrap())
            .collect();
        assert_eq!(texts, ["one", "two"]);
        assert!(mirror.cwd().join("a").join("One.java").is_file());
    }
}
