use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use crate::hooks::git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Tree {
    pub(super) top: PathBuf,
    pub(super) id: String,
}

const LINK_DIRTY: &str = "a submodule or a nested repository has changes that are not committed";
const HIDDEN: &str = "git is told to ignore changes in some tracked files";

pub(super) fn of(root: &Path) -> Result<Tree> {
    let top = git::toplevel(root)?;
    refuse_hidden_changes(&top)?;
    let index = git::git_path(&top, "index")?;
    let objects = git::git_path(&top, "objects")?;
    let scratch = tempfile::tempdir().context("cannot create a temporary folder")?;
    let copy = scratch.path().join("index");
    if index.is_file() {
        let written = std::fs::metadata(&index)?.modified()?;
        _ = std::fs::copy(&index, &copy).context("cannot copy the git index")?;
        std::fs::File::options()
            .write(true)
            .open(&copy)?
            .set_modified(written)?;
    }
    let objects = objects
        .canonicalize()
        .context("cannot find the git objects")?;
    let own_objects = scratch.path().join("objects");
    std::fs::create_dir_all(&own_objects)?;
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
    refuse_changed_links(&top, &run(&["ls-files", "-s", "-z"])?)?;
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
    let listed = git::output(top, &["ls-files", "-z", "-v"])?;
    let hides = listed
        .split(|byte| *byte == 0)
        .any(|line| !matches!(line.first(), None | Some(b'H' | b'M')));
    if hides {
        bail!("{HIDDEN}");
    }
    Ok(())
}

fn refuse_changed_links(top: &Path, listed: &str) -> Result<()> {
    let links = listed
        .split('\0')
        .filter(|line| line.starts_with("160000"))
        .filter_map(|line| Some(top.join(line.split_once('\t')?.1)))
        .filter(|link| link.join(".git").exists());
    for link in links {
        let status = git::text(
            &link,
            &["status", "--porcelain", "--ignore-submodules=none"],
        )?;
        if !status.is_empty() {
            bail!("{LINK_DIRTY}");
        }
    }
    Ok(())
}

pub(super) fn commit(top: &Path, revision: &str) -> Option<String> {
    git::text(
        top,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("{revision}^{{commit}}"),
        ],
    )
    .ok()
}
