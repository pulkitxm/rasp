use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use crate::style::plural;

const SHOWN: usize = 4;

static COUNTS: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

const fn is_program_text(extension: &[u8]) -> bool {
    matches!(
        extension,
        b"awk"
            | b"bat"
            | b"clj"
            | b"cljs"
            | b"cmd"
            | b"coffee"
            | b"cr"
            | b"cs"
            | b"d"
            | b"elm"
            | b"erl"
            | b"ex"
            | b"exs"
            | b"f90"
            | b"fish"
            | b"fs"
            | b"fsx"
            | b"gd"
            | b"groovy"
            | b"hs"
            | b"hx"
            | b"jl"
            | b"lisp"
            | b"lua"
            | b"m"
            | b"ml"
            | b"mli"
            | b"mm"
            | b"nim"
            | b"pas"
            | b"pl"
            | b"pm"
            | b"ps1"
            | b"purs"
            | b"r"
            | b"R"
            | b"rkt"
            | b"scala"
            | b"sol"
            | b"sv"
            | b"tcl"
            | b"vb"
            | b"vhd"
            | b"vim"
            | b"zig"
            | b"zsh"
            | b"zsh-theme"
    )
}

pub(crate) fn is_likely(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| is_program_text(extension.as_encoded_bytes()))
}

pub(crate) fn count(counts: &mut BTreeMap<String, usize>, path: &Path) {
    if let Some(kind) = path.extension() {
        let kind = kind.to_string_lossy().into_owned();
        *counts.entry(kind).or_default() += 1;
    }
}

pub(crate) fn set(counts: BTreeMap<String, usize>) {
    *COUNTS.lock().unwrap_or_else(PoisonError::into_inner) = counts;
}

pub(crate) fn counts() -> BTreeMap<String, usize> {
    COUNTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub(crate) fn line() -> Option<String> {
    described(counts())
}

pub(crate) fn described(counts: BTreeMap<String, usize>) -> Option<String> {
    let total: usize = counts.values().sum();
    let mut counts: Vec<(String, usize)> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let kinds: Vec<String> = counts
        .iter()
        .take(SHOWN)
        .map(|(extension, count)| format!("{count} .{extension}"))
        .collect();
    let more = match counts.len().saturating_sub(SHOWN) {
        0 => String::new(),
        more => format!(" and {}", plural(more, "other kind")),
    };
    (total > 0).then(|| {
        format!(
            "Did not lint {} in languages without a linter in rasp: {}{more}",
            plural(total, "file"),
            kinds.join(", ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::described;

    #[test]
    fn the_line_counts_the_files_of_every_kind() {
        let line = |counts: &[(&str, usize)]| {
            described(
                counts
                    .iter()
                    .map(|(name, count)| ((*name).to_owned(), *count))
                    .collect(),
            )
        };
        assert_eq!(line(&[]), None);
        assert_eq!(
            line(&[("lua", 1)]).unwrap(),
            "Did not lint 1 file in languages without a linter in rasp: 1 .lua"
        );
        assert_eq!(
            line(&[("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5), ("f", 6)]).unwrap(),
            "Did not lint 21 files in languages without a linter in rasp: 6 .f, 5 .e, 4 .d, 3 .c and 2 other kinds"
        );
    }
}
