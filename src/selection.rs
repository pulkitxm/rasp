use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context, Result, bail};

const NEW_FILES: [&str; 3] = ["ls-files", "--others", "--exclude-standard"];
const UNREADABLE: &str = "warning: could not open directory '";

pub(crate) struct Untracked {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) unreadable: Vec<PathBuf>,
}

pub(crate) fn staged(top: &Path) -> Result<HashSet<PathBuf>> {
    let args = ["diff", "--cached", "--name-only", "--diff-filter=d"];
    Ok(within_reach(git_files(top, &args)?))
}

pub(crate) fn changed(top: &Path, base: Option<&str>) -> Result<HashSet<PathBuf>> {
    let mut args = vec!["diff", "--name-status", "--no-renames"];
    args.extend(base);
    args.push("--");
    let output = git(Command::new("git").current_dir(top), &args)?;
    let mut files: Vec<PathBuf> = items(&output)
        .as_chunks()
        .0
        .iter()
        .map(|[status, name]| (status, top.join(name)))
        .filter(|(status, path)| status.as_os_str() != "D" || is_out_of_reach(path))
        .map(|(_, path)| path)
        .collect();
    let new = untracked(top)?;
    files.extend(new.files);
    files.extend(new.unreadable);
    Ok(within_reach(files))
}

pub(crate) fn untracked(top: &Path) -> Result<Untracked> {
    let output = git(
        Command::new("git").current_dir(top).env("LC_ALL", "C"),
        &NEW_FILES,
    )?;
    let unreadable = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(UNREADABLE)?.rsplit_once("': "))
        .map(|(folder, _)| nearest(&top.join(folder)))
        .collect();
    Ok(Untracked {
        files: items(&output).iter().map(|name| top.join(name)).collect(),
        unreadable,
    })
}

pub(crate) fn git_files(top: &Path, args: &[&str]) -> Result<Vec<PathBuf>> {
    let output = git(Command::new("git").current_dir(top), args)?;
    Ok(items(&output).iter().map(|name| top.join(name)).collect())
}

pub(crate) fn within_reach(paths: impl IntoIterator<Item = PathBuf>) -> HashSet<PathBuf> {
    paths
        .into_iter()
        .filter_map(|path| match path.canonicalize() {
            Ok(real) => Some(real),
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                Some(path.components().collect())
            }
            Err(_) => None,
        })
        .collect()
}

fn nearest(folder: &Path) -> PathBuf {
    folder
        .ancestors()
        .find(|above| above.symlink_metadata().is_ok())
        .unwrap_or(folder)
        .to_path_buf()
}

pub(crate) fn can_reach(root: &Path, path: &Path) -> bool {
    match path.metadata() {
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            let closed = path
                .ancestors()
                .skip(1)
                .take_while(|folder| folder.read_dir().is_err())
                .last();
            if path.starts_with(root) {
                crate::skipped::report(closed.unwrap_or(path), &error);
            }
            false
        }
        _ => true,
    }
}

fn is_out_of_reach(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|error| error.kind() == ErrorKind::PermissionDenied)
}

fn git(command: &mut Command, args: &[&str]) -> Result<Output> {
    let (name, rest) = args.split_first().context("git needs a command")?;
    let output = command
        .args([name, "-z"])
        .args(rest)
        .output()
        .context("cannot run git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output)
}

fn items(output: &Output) -> Vec<PathBuf> {
    output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(path_of)
        .collect()
}

#[cfg(unix)]
fn path_of(name: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    PathBuf::from(std::ffi::OsStr::from_bytes(name))
}

#[cfg(not(unix))]
fn path_of(name: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(name).into_owned())
}
