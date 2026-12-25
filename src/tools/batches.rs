use std::path::Path;

use anyhow::Result;
use rayon::prelude::*;

pub(crate) type Source<'a> = (&'a Path, &'a str);
pub(crate) type Results<T = String> = Vec<Result<T>>;

#[derive(Debug)]
pub(crate) struct Formatted {
    pub(crate) text: String,
    pub(crate) settled: bool,
    pub(crate) passes: usize,
}

impl From<String> for Formatted {
    fn from(text: String) -> Self {
        Self {
            text,
            settled: false,
            passes: 1,
        }
    }
}

pub(super) const ARGS_BYTES: usize = if cfg!(windows) { 24_000 } else { 512_000 };
pub(super) const PARTS: usize = 8;
const FEWEST: usize = 8;

pub(crate) fn share(files: usize, most: usize) -> usize {
    files.div_ceil(super::cores() * 2).clamp(FEWEST, most)
}

pub(crate) fn within_args(names: Vec<String>, most: usize) -> Vec<Vec<String>> {
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut bytes = 0;
    for name in names {
        bytes += name.len() + 1;
        match chunks.last_mut() {
            Some(chunk) if bytes <= ARGS_BYTES && chunk.len() < most => chunk.push(name),
            _ => {
                bytes = name.len() + 1;
                chunks.push(vec![name]);
            }
        }
    }
    chunks
}

pub(crate) fn format<T: Send>(
    files: &[Source<'_>],
    size: usize,
    together: &(impl Fn(&[Source<'_>]) -> Result<Option<Results<T>>> + Sync),
    alone: &(impl Fn(&Path, &str) -> Result<T> + Sync),
) -> Results<T> {
    files
        .par_chunks(size.max(1))
        .flat_map(|chunk| run(chunk, together, alone))
        .collect()
}

fn run<T: Send>(
    files: &[Source<'_>],
    together: &(impl Fn(&[Source<'_>]) -> Result<Option<Results<T>>> + Sync),
    alone: &(impl Fn(&Path, &str) -> Result<T> + Sync),
) -> Results<T> {
    if let [(path, text)] = files {
        return vec![alone(path, text)];
    }
    match together(files) {
        Ok(Some(results)) if results.len() == files.len() => results,
        _ => format(files, files.len().div_ceil(PARTS), together, alone),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use anyhow::bail;

    use super::{ARGS_BYTES, Results, Source, format, within_args};

    #[test]
    fn names_are_shared_out_by_number_and_by_length() {
        let names = |count: usize, length: usize| vec!["a".repeat(length); count];
        let sizes = |chunks: Vec<Vec<String>>| chunks.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(within_args(Vec::new(), 4).len(), 0);
        assert_eq!(sizes(within_args(names(9, 1), 4)), [4, 4, 1]);
        assert_eq!(sizes(within_args(names(3, ARGS_BYTES), 4)), [1, 1, 1]);
        assert_eq!(
            sizes(within_args(names(5, ARGS_BYTES.div_euclid(2) - 1), 9)),
            [2, 2, 1]
        );
    }

    #[test]
    fn a_batch_that_fails_is_split_until_the_file_is_found() {
        let paths: Vec<PathBuf> = (0..300).map(|n| PathBuf::from(format!("{n}"))).collect();
        let files: Vec<Source<'_>> = paths.iter().map(|path| (path.as_path(), "text")).collect();
        let (shared, single) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let broken = |path: &Path| path == Path::new("77");
        let together = |files: &[Source<'_>]| {
            _ = shared.fetch_add(1, Ordering::Relaxed);
            if files.iter().any(|(path, _)| broken(path)) {
                return Ok(None);
            }
            let results: Results = files
                .iter()
                .map(|(path, _)| Ok(path.display().to_string()))
                .collect();
            Ok(Some(results))
        };
        let alone = |path: &Path, _: &str| {
            _ = single.fetch_add(1, Ordering::Relaxed);
            if broken(path) {
                bail!("broken");
            }
            Ok(path.display().to_string())
        };
        let results = format(&files, 100, &together, &alone);
        assert_eq!(results.len(), files.len());
        for (index, result) in results.iter().enumerate() {
            match result {
                Ok(name) => assert_eq!(*name, index.to_string()),
                Err(error) => assert_eq!((index, error.to_string().as_str()), (77, "broken")),
            }
        }
        assert_eq!(results.iter().filter(|result| result.is_err()).count(), 1);
        assert!(shared.into_inner() <= 3 + 8 + 7);
        assert!(single.into_inner() <= 8);
    }
}
