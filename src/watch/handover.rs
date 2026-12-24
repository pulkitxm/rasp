use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

const FLAG: &str = "--files-from=";

pub(super) fn argument(list: &Path) -> OsString {
    let mut argument = OsString::from(FLAG);
    argument.push(list);
    argument
}

pub(super) fn write(files: &BTreeSet<PathBuf>) -> Result<tempfile::TempPath> {
    let mut bytes = Vec::new();
    for file in files {
        bytes.extend_from_slice(dunce::simplified(file).as_os_str().as_encoded_bytes());
        bytes.push(0);
    }
    let list = tempfile::Builder::new()
        .prefix("rasp-watch-")
        .tempfile()
        .context("cannot write the list of changed files")?
        .into_temp_path();
    std::fs::write(&list, bytes).context("cannot write the list of changed files")?;
    Ok(list)
}

pub(crate) fn read(list: &Path) -> Result<Vec<PathBuf>> {
    let bytes = std::fs::read(list).with_context(|| format!("cannot read {}", list.display()))?;
    let files: Vec<PathBuf> = bytes
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(crate::hooks::git::name)
        .collect();
    anyhow::ensure!(!files.is_empty(), "{} names no files", list.display());
    Ok(files)
}

pub(crate) fn expand(args: Vec<OsString>) -> Result<Vec<OsString>> {
    let Some(at) = args
        .iter()
        .position(|arg| arg.to_str().is_some_and(|text| text.starts_with(FLAG)))
    else {
        return Ok(args);
    };
    let mut expanded = args;
    let argument = expanded.remove(at);
    let list = argument
        .to_str()
        .and_then(|text| text.strip_prefix(FLAG))
        .unwrap_or_default();
    expanded.extend(
        read(Path::new(list))?
            .into_iter()
            .map(PathBuf::into_os_string),
    );
    Ok(expanded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_files_comes_back_as_arguments() {
        let files: BTreeSet<PathBuf> = ["a b.py", "\u{e4}.js", "line\nbreak.ts"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let list = write(&files).unwrap();
        let args = vec!["--output-format=json".into(), argument(&list)];
        let mut expected = vec![OsString::from("--output-format=json")];
        expected.extend(files.into_iter().map(PathBuf::into_os_string));
        assert_eq!(expand(args).unwrap(), expected);
    }

    #[test]
    fn a_missing_or_empty_list_is_an_error_and_never_the_whole_project() {
        let gone = vec![argument(Path::new("/no/such/list"))];
        drop(expand(gone).unwrap_err());
        let list = write(&BTreeSet::new()).unwrap();
        drop(expand(vec![argument(&list)]).unwrap_err());
    }
}
