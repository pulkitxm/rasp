use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use rayon::prelude::*;

use super::mirror::Mirror;

type Source<'a> = (&'a Path, &'a str);

pub(crate) struct Batch<'a> {
    pub(crate) mirror: &'a Mirror,
    pub(crate) files: &'a [Source<'a>],
    pub(crate) in_place: &'a (dyn Fn(&[PathBuf]) -> Result<bool> + Sync),
    pub(crate) alone: &'a (dyn Fn(&Path, &str) -> Result<String> + Sync),
}

impl Batch<'_> {
    pub(crate) fn format(&self, chunk: &[usize]) -> Vec<(usize, Result<String>)> {
        if chunk.len() < 2 {
            return self.each_alone(chunk);
        }
        let targets: Vec<PathBuf> = chunk
            .iter()
            .filter_map(|index| self.mirror.targets.get(*index))
            .map(|target| self.mirror.root().join(target))
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let wrote = chunk.iter().all(|index| {
            self.files
                .get(*index)
                .zip(self.mirror.targets.get(*index))
                .is_some_and(|((_, text), target)| self.mirror.write(target, text).is_ok())
        });
        let good = if wrote {
            (self.in_place)(&targets)
        } else {
            Err(anyhow!("the copies could not be written"))
        };
        match good {
            Ok(true) => {
                return chunk
                    .iter()
                    .filter_map(|index| Some((*index, self.mirror.targets.get(*index)?)))
                    .map(|(index, target)| (index, self.mirror.read(target)))
                    .collect();
            }
            Ok(false) => {}
            Err(_) => return self.each_alone(chunk),
        }
        let (left, right) = chunk.split_at(chunk.len().div_euclid(2));
        let (mut results, rest) = rayon::join(|| self.format(left), || self.format(right));
        results.extend(rest);
        results
    }

    fn each_alone(&self, chunk: &[usize]) -> Vec<(usize, Result<String>)> {
        chunk
            .par_iter()
            .filter_map(|index| {
                let (path, text) = self.files.get(*index)?;
                Some((*index, (self.alone)(path, text)))
            })
            .collect()
    }
}

pub(crate) fn in_order(
    count: usize,
    results: impl IntoIterator<Item = (usize, Result<String>)>,
) -> Vec<Result<String>> {
    let mut ordered: Vec<_> = (0..count)
        .map(|_| Err(anyhow!("the formatter returned no result")))
        .collect();
    for (index, result) in results {
        if let Some(slot) = ordered.get_mut(index) {
            *slot = result;
        }
    }
    ordered
}

pub(crate) fn alone(
    files: &[Source<'_>],
    format: impl Fn(&Path, &str) -> Result<String> + Sync,
) -> Vec<Result<String>> {
    files
        .par_iter()
        .map(|(path, text)| format(path, text))
        .collect()
}

pub(crate) fn nearest(path: &Path, names: &[&str]) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .find(|dir| names.iter().any(|name| dir.join(name).is_file()))
        .map(Path::to_path_buf)
}

pub(crate) fn mirror(files: &[Source<'_>], names: &[&str]) -> Option<Mirror> {
    let configs = configs(files, names).ok()?;
    let mirror = Mirror::new(files).ok()?;
    if nearest(mirror.root(), names).is_some() {
        return None;
    }
    for config in &configs {
        mirror.copy(config).ok()?;
    }
    Some(mirror)
}

fn configs(files: &[Source<'_>], names: &[&str]) -> Result<Vec<PathBuf>> {
    let mut dirs = std::collections::BTreeSet::new();
    for (path, _) in files {
        for dir in std::path::absolute(path)?.ancestors().skip(1) {
            if !dirs.insert(dir.to_path_buf()) {
                break;
            }
        }
    }
    Ok(dirs
        .iter()
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .filter(|config| config.is_file())
        .collect())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{Batch, in_order};
    use crate::tools::mirror::Mirror;

    #[test]
    fn a_bad_file_fails_alone_and_the_rest_are_formatted_once_from_their_source() {
        let paths: Vec<PathBuf> = (0..9)
            .map(|n| PathBuf::from(format!("/project/{n}.txt")))
            .collect();
        let texts: Vec<String> = (0..9)
            .map(|n| {
                if n == 4 {
                    "bad".to_owned()
                } else {
                    format!("file {n}")
                }
            })
            .collect();
        let files: Vec<(&Path, &str)> = paths
            .iter()
            .zip(&texts)
            .map(|(path, text)| (path.as_path(), text.as_str()))
            .collect();
        let mirror = Mirror::new(&files).unwrap();
        let runs = AtomicUsize::new(0);
        let batch = Batch {
            mirror: &mirror,
            files: &files,
            in_place: &|targets| {
                _ = runs.fetch_add(1, Ordering::Relaxed);
                let mut good = true;
                for target in targets {
                    let text = std::fs::read_to_string(target)?;
                    if text == "bad" {
                        good = false;
                    } else {
                        std::fs::write(target, format!("{text}!"))?;
                    }
                }
                Ok(good)
            },
            alone: &|path, text| {
                anyhow::ensure!(text != "bad", "cannot parse {}", path.display());
                Ok(format!("{text}!"))
            },
        };
        let results = in_order(9, batch.format(&(0..9).collect::<Vec<_>>()));
        for (n, result) in results.iter().enumerate() {
            if n == 4 {
                assert!(result.as_ref().unwrap_err().to_string().contains("4.txt"));
            } else {
                assert_eq!(result.as_ref().unwrap(), &format!("file {n}!"));
            }
        }
        assert!(
            runs.load(Ordering::Relaxed) < 9,
            "one bad file must not end batching"
        );
    }
}
