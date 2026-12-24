use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result};

const FLAG: &str = "--files-from=";
const HELD: &str = "RASP_WATCH_HELD";
pub(super) const IS_HELD: &str = "another program is still writing it, so it was left alone";

pub(super) fn argument(list: &Path) -> OsString {
    let mut argument = OsString::from(FLAG);
    argument.push(list);
    argument
}

pub(crate) fn respect_writers() {
    if std::env::var_os(HELD).is_some() {
        rasp_write::ask_before_each_replacement(|path| {
            if !super::writers::is_being_written(path) {
                return Ok(());
            }
            let list = std::env::var_os(HELD).unwrap_or_default();
            let mut name = path.as_os_str().as_encoded_bytes().to_vec();
            name.push(0);
            std::fs::File::options()
                .append(true)
                .open(list)?
                .write_all(&name)?;
            Err(std::io::Error::other(IS_HELD))
        });
    }
}

#[derive(Debug)]
pub(super) struct Held(tempfile::TempPath);

impl Held {
    pub(super) fn new() -> Result<Self> {
        list().map(Self)
    }

    pub(super) fn ask(&self, command: &mut Command) {
        _ = command.env(HELD, &self.0);
    }

    pub(super) fn among(&self, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let held: BTreeSet<PathBuf> = names(&std::fs::read(&self.0).unwrap_or_default()).collect();
        if held.is_empty() {
            return held;
        }
        let is_held = |file: &&PathBuf| {
            held.contains(*file) || file.canonicalize().is_ok_and(|file| held.contains(&file))
        };
        files.iter().filter(is_held).cloned().collect()
    }
}

fn names(bytes: &[u8]) -> impl Iterator<Item = PathBuf> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(crate::hooks::git::name)
}

fn list() -> Result<tempfile::TempPath> {
    let list = tempfile::Builder::new()
        .prefix("rasp-watch-")
        .tempfile()
        .context("cannot write the list of changed files")?;
    Ok(list.into_temp_path())
}

pub(super) fn write(files: &BTreeSet<PathBuf>) -> Result<tempfile::TempPath> {
    let mut bytes = Vec::new();
    for file in files {
        bytes.extend_from_slice(dunce::simplified(file).as_os_str().as_encoded_bytes());
        bytes.push(0);
    }
    let list = list()?;
    std::fs::write(&list, bytes).context("cannot write the list of changed files")?;
    Ok(list)
}

pub(crate) fn read(list: &Path) -> Result<Vec<PathBuf>> {
    let bytes = std::fs::read(list).with_context(|| format!("cannot read {}", list.display()))?;
    let files: Vec<PathBuf> = names(&bytes).collect();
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
