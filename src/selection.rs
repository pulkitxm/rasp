use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::hooks::git;
use crate::keep::Keep;

const UNREADABLE: &str = "warning: could not open directory '";

pub(crate) struct Untracked {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) unreadable: Vec<PathBuf>,
}

pub(crate) fn staged(top: &Path) -> Result<HashSet<PathBuf>> {
    let entries = git::staged_entries(top)?.into_iter();
    let files = entries.filter(|entry| entry.kind == git::Kind::File);
    let files = files.map(|entry| top.join(entry.path));
    Ok(within_reach(files.filter(|file| {
        is_file_of(top, file) || is_out_of_reach(file)
    })))
}

pub(crate) fn leave_pointers_out(root: &Path, selected: &mut HashSet<PathBuf>) {
    let mut pointers = Vec::new();
    selected.retain(|file| {
        let is_pointer = crate::keep::is_pointer(file);
        if is_pointer
            && file.starts_with(root)
            && !crate::skipped::is_excluded(file)
            && crate::skipped::leave_out(file, crate::skipped::POINTER)
        {
            pointers.push((Keep::Pointer, crate::engine::relative(root, file)));
        }
        !is_pointer
    });
    pointers.sort();
    for note in crate::keep::summary("skipped", &pointers) {
        crate::crash::say_once(&format!("warning: {}", crate::style::visible_lines(&note)));
    }
}

pub(crate) fn is_file_of(top: &Path, file: &Path) -> bool {
    file.symlink_metadata().is_ok_and(|found| found.is_file())
        && !file
            .ancestors()
            .skip(1)
            .take_while(|folder| *folder != top)
            .any(Path::is_symlink)
}

pub(crate) fn staged_files(top: &Path) -> Result<Vec<PathBuf>> {
    files(
        top,
        &["diff", "-z", "--cached", "--name-only", "--diff-filter=d"],
    )
}

pub(crate) fn changed(top: &Path, base: &str) -> Result<HashSet<PathBuf>> {
    let mut files: Vec<PathBuf> = match compare(top, base, Form::Files)? {
        Compared::With(items) => items
            .as_chunks()
            .0
            .iter()
            .map(|[status, name]| (status, top.join(name)))
            .filter(|(status, path)| status.as_os_str() != "D" || is_out_of_reach(path))
            .map(|(_, path)| path)
            .collect(),
        Compared::NoCommitYet(files) => files,
    };
    let new = untracked(top)?;
    files.extend(new.files);
    files.extend(new.unreadable);
    files.retain(|file| !file.is_symlink());
    Ok(within_reach(files))
}

pub(crate) fn deleted(top: &Path, staged: bool, base: Option<&str>) -> Result<HashSet<PathBuf>> {
    let mut deleted = HashSet::new();
    if staged {
        let args = [
            "diff",
            "-z",
            "--cached",
            "--name-only",
            "--no-renames",
            "--diff-filter=D",
        ];
        deleted.extend(files(top, &args)?);
    }
    if let Some(base) = base
        && let Compared::With(items) = compare(top, base, Form::Files)?
    {
        let items = items.as_chunks().0.iter();
        let gone = items.filter(|[status, _]| status.as_os_str() == "D");
        deleted.extend(gone.map(|[_, name]| top.join(name)));
    }
    Ok(deleted)
}

pub(crate) fn touched(top: &Path, base: &str) -> Result<Vec<PathBuf>> {
    Ok(match compare(top, base, Form::Folders)? {
        Compared::With(items) => items.iter().map(|name| top.join(name)).collect(),
        Compared::NoCommitYet(files) => files,
    })
}

enum Compared {
    With(Vec<PathBuf>),
    NoCommitYet(Vec<PathBuf>),
}

#[derive(Debug, Clone, Copy)]
enum Form {
    Files,
    Folders,
}

fn compare(top: &Path, base: &str, form: Form) -> Result<Compared> {
    if base.starts_with('-') {
        bail!("`{base}` is not a git revision to compare with");
    }
    let found = match form {
        Form::Files => {
            let settled = "--ignore-submodules=dirty";
            let args = ["diff", "-z", "--name-status", settled, "--no-renames"];
            git::look(top, &[args.as_slice(), &[base, "--"]].concat())
        }
        Form::Folders => {
            let args = ["diff", "-z", "--name-only", "--no-renames", base, "--"];
            git::look_into_submodules(top, &args)
        }
    };
    match found {
        Ok(found) => Ok(Compared::With(items(&found.stdout))),
        Err(_)
            if matches!(base, "HEAD" | "@")
                && !git::succeeds(top, &["rev-parse", "-q", "--verify", "HEAD"]) =>
        {
            Ok(Compared::NoCommitYet(files(
                top,
                &["ls-files", "-z", "--cached"],
            )?))
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn untracked(top: &Path) -> Result<Untracked> {
    let found = git::look(top, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let unreadable = String::from_utf8_lossy(&found.stderr)
        .lines()
        .filter_map(|line| line.strip_prefix(UNREADABLE)?.rsplit_once("': "))
        .map(|(folder, _)| nearest(&top.join(folder)))
        .collect();
    Ok(Untracked {
        files: items(&found.stdout)
            .iter()
            .map(|name| top.join(name))
            .collect(),
        unreadable,
    })
}

pub(crate) fn kept(top: &Path) -> Result<Vec<PathBuf>> {
    files(top, &["ls-files", "-z"])
}

fn files(top: &Path, args: &[&str]) -> Result<Vec<PathBuf>> {
    let found = git::look(top, args)?.stdout;
    Ok(items(&found).iter().map(|name| top.join(name)).collect())
}

fn items(found: &[u8]) -> Vec<PathBuf> {
    found
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(git::name)
        .collect()
}

pub(crate) fn within_reach(paths: impl IntoIterator<Item = PathBuf>) -> HashSet<PathBuf> {
    paths
        .into_iter()
        .filter_map(|path| match path.canonicalize() {
            Ok(real) => {
                if real != path {
                    rasp_write::note_followed(&path);
                }
                Some(real)
            }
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
                crate::skipped::unread(closed.unwrap_or(path), &error);
            }
            false
        }
        _ => true,
    }
}

pub(crate) fn is_out_of_reach(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|error| error.kind() == ErrorKind::PermissionDenied)
}
