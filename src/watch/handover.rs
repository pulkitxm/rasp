use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context as _, Result};

const FLAG: &str = "--files-from=";

static LIST: OnceLock<PathBuf> = OnceLock::new();

pub(super) fn argument(list: &Path) -> OsString {
    let mut argument = OsString::from(FLAG);
    argument.push(list);
    argument
}

fn respect_writers(list: PathBuf) {
    if LIST.set(list).is_ok() {
        rasp_write::ask_before_each_replacement(|at, target| {
            if !super::writers::is_being_written(at) {
                return Ok(());
            }
            if let Some(list) = LIST.get() {
                let mut name = vec![0];
                name.extend_from_slice(target.as_os_str().as_encoded_bytes());
                name.push(0);
                let open = || std::fs::File::options().append(true).open(list);
                rasp_write::once_a_file_is_free(open)?.write_all(&name)?;
            }
            Err(std::io::Error::other(rasp_write::HELD))
        });
    }
}

pub(super) fn held(list: &Path, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let bytes = rasp_write::read(list).unwrap_or_default();
    let held: BTreeSet<PathBuf> = bytes
        .get(encoded(files).len()..)
        .into_iter()
        .flat_map(names)
        .collect();
    if held.is_empty() {
        return held;
    }
    let is_held = |file: &&PathBuf| {
        held.contains(*file) || file.canonicalize().is_ok_and(|file| held.contains(&file))
    };
    files.iter().filter(is_held).cloned().collect()
}

fn encoded(files: &BTreeSet<PathBuf>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for file in files {
        bytes.extend_from_slice(dunce::simplified(file).as_os_str().as_encoded_bytes());
        bytes.push(0);
    }
    bytes
}

fn names(bytes: &[u8]) -> impl Iterator<Item = PathBuf> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(crate::hooks::git::name)
}

pub(super) fn write(files: &BTreeSet<PathBuf>) -> Result<tempfile::TempPath> {
    let list = tempfile::Builder::new()
        .prefix("rasp-watch-")
        .tempfile()
        .context("cannot write the list of changed files")?
        .into_temp_path();
    std::fs::write(&list, encoded(files)).context("cannot write the list of changed files")?;
    Ok(list)
}

pub(crate) fn read(list: &Path) -> Result<Vec<PathBuf>> {
    let bytes =
        rasp_write::read(list).with_context(|| format!("cannot read {}", list.display()))?;
    let files: Vec<PathBuf> = names(&bytes).collect();
    anyhow::ensure!(!files.is_empty(), "{} names no files", list.display());
    respect_writers(list.to_path_buf());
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
    expanded.extend(read(Path::new(list))?.into_iter().map(|name| {
        match name.as_os_str().as_encoded_bytes().first() {
            Some(b'-') => Path::new(".").join(name).into_os_string(),
            _ => name.into_os_string(),
        }
    }));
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
    fn held_files_come_back_behind_the_list() {
        let files: BTreeSet<PathBuf> = ["a", "b"].iter().map(PathBuf::from).collect();
        let list = write(&files).unwrap();
        assert_eq!(held(&list, &files), BTreeSet::new());
        let mut file = std::fs::File::options().append(true).open(&list).unwrap();
        file.write_all(b"\0b\0").unwrap();
        assert_eq!(held(&list, &files), BTreeSet::from([PathBuf::from("b")]));
    }

    #[test]
    fn a_missing_or_empty_list_is_an_error_and_never_the_whole_project() {
        let gone = vec![argument(Path::new("/no/such/list"))];
        drop(expand(gone).unwrap_err());
        let list = write(&BTreeSet::new()).unwrap();
        drop(expand(vec![argument(&list)]).unwrap_err());
    }
}
