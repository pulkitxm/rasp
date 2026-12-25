use std::path::{Component, Path, PathBuf};

use anyhow::Result;

pub(crate) struct Mirror {
    dir: tempfile::TempDir,
    common: PathBuf,
    pub(crate) targets: Vec<PathBuf>,
}

impl Mirror {
    pub(crate) fn new(files: &[(&Path, &str)]) -> Result<Self> {
        let dir = crate::crash::folder()?;
        let mut targets = Vec::with_capacity(files.len());
        for (path, text) in files {
            let target = mirrored(&std::path::absolute(path)?);
            write(&dir.path().join(&target), text.as_bytes())?;
            targets.push(target);
        }
        let common = common_dir(&targets);
        Ok(Self {
            dir,
            common,
            targets,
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

    pub(crate) fn write(&self, target: &Path, text: &str) -> Result<()> {
        write(&self.dir.path().join(target), text.as_bytes())
    }

    pub(crate) fn read(&self, target: &Path) -> Result<String> {
        Ok(std::fs::read_to_string(self.dir.path().join(target))?)
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::write(path, bytes)?)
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
