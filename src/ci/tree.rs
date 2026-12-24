use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use crate::hooks::git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tree {
    pub(super) top: PathBuf,
    pub(super) id: String,
}

const LINK_DIRTY: &str = "a submodule has changes that are not committed";
const HIDDEN: &str = "git is told to ignore changes in some tracked files";

pub(super) fn of(root: &Path) -> Result<Tree> {
    let top = git::toplevel(root)?;
    refuse_hidden_changes(&top)?;
    let index = git::git_path(&top, "index")?;
    let objects = git::git_path(&top, "objects")?;
    let scratch = tempfile::tempdir().context("cannot create a temporary folder")?;
    let copy = scratch.path().join("index");
    if index.is_file() {
        _ = std::fs::copy(&index, &copy).context("cannot copy the git index")?;
    }
    let objects = objects.canonicalize().context("cannot find the git objects")?;
    let own_objects = scratch.path().join("objects");
    std::fs::create_dir(&own_objects)?;
    let run = |args: &[&str]| -> Result<String> {
        let out = git::git(&top)
            .env("GIT_INDEX_FILE", &copy)
            .env("GIT_OBJECT_DIRECTORY", &own_objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alternates(&objects)?)
            .args(args)
            .output()
            .context("cannot run git")?;
        if !out.status.success() {
            bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    drop(run(&[
        "-c",
        "core.safecrlf=false",
        "add",
        "--all",
        "--",
        ":(top)",
        ":(top,exclude,glob)**/.rasp/cache/**",
    ])?);
    let id = run(&["write-tree"])?;
    Ok(Tree { top, id })
}

fn alternates(objects: &Path) -> Result<std::ffi::OsString> {
    let mut paths = vec![objects.to_path_buf()];
    if let Some(more) = std::env::var_os("GIT_ALTERNATE_OBJECT_DIRECTORIES") {
        paths.extend(std::env::split_paths(&more));
    }
    if let Some(quarantine) = std::env::var_os("GIT_OBJECT_DIRECTORY") {
        paths.push(PathBuf::from(quarantine));
    }
    std::env::join_paths(paths).context("the path of the git objects cannot be passed on")
}

fn refuse_hidden_changes(top: &Path) -> Result<()> {
    let listed = git::output(top, &["ls-files", "-z", "-v", "-s"])?;
    let mut has_links = false;
    for line in listed.split(|byte| *byte == 0).filter(|line| !line.is_empty()) {
        if !matches!(line.first(), Some(b'H' | b'M')) {
            bail!("{HIDDEN}");
        }
        has_links |= line.get(2..).is_some_and(|mode| mode.starts_with(b"160000"));
    }
    if has_links {
        let status = git::text(
            top,
            &["status", "--porcelain=v2", "--ignore-submodules=none"],
        )?;
        let is_dirty = status.lines().any(|line| {
            line.split(' ')
                .nth(2)
                .is_some_and(|state| state.starts_with('S') && state.contains(['M', 'U']))
        });
        if is_dirty {
            bail!("{LINK_DIRTY}");
        }
    }
    Ok(())
}

pub(super) fn of_commit(top: &Path, revision: &str) -> Option<String> {
    git::text(top, &["rev-parse", "--verify", "-q", &format!("{revision}^{{tree}}")]).ok()
}

pub(super) fn commit(top: &Path, revision: &str) -> Option<String> {
    git::text(top, &["rev-parse", "--verify", "-q", &format!("{revision}^{{commit}}")]).ok()
}
