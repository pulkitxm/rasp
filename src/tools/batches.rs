use std::path::Path;

use anyhow::Result;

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

#[cfg(test)]
mod tests {
    use super::{ARGS_BYTES, within_args};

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
}
