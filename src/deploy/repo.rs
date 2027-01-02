use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};

use crate::hooks::git::LOCAL_VARIABLES;

pub(crate) struct Repo {
    pub(crate) top: PathBuf,
    pub(crate) common: PathBuf,
}

#[derive(Debug, Clone)]
pub(crate) struct Commit {
    pub(crate) id: String,
    pub(crate) subject: String,
}

impl Commit {
    pub(crate) fn short(&self) -> &str {
        short(&self.id)
    }

    pub(crate) fn shown(&self) -> String {
        format!("{} {}", self.short(), self.subject)
    }
}

pub(crate) fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

pub(crate) fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    for name in LOCAL_VARIABLES {
        _ = command.env_remove(name);
    }
    _ = command
        .current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["-c", "core.hooksPath=/dev/null"])
        .stdin(Stdio::null());
    command
}

pub(crate) fn told(dir: &Path, args: &[&str]) -> Result<String> {
    let out = git(dir).args(args).output().context("cannot run git")?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn line(dir: &Path, args: &[&str]) -> Option<String> {
    let text = told(dir, args).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

impl Repo {
    pub(crate) fn of(root: &Path) -> Result<Self> {
        let top = told(root, &["rev-parse", "--show-toplevel"]).map_err(|error| {
            if format!("{error:#}").contains("not a git repository") {
                anyhow::anyhow!(
                    "a deployment needs a git repository, so that it is known which commit is out; make one with `git init` and commit the project"
                )
            } else {
                error.context("cannot find the git repository of this project")
            }
        })?;
        let top = top.trim_end_matches(['\r', '\n']);
        let common = line(root, &["rev-parse", "--git-common-dir"])
            .context("cannot find the folder of the git repository")?;
        let common = root.join(common);
        Ok(Self {
            top: PathBuf::from(top),
            common: common.canonicalize().unwrap_or(common),
        })
    }

    pub(crate) fn commit(&self, name: &str) -> Option<Commit> {
        let wanted = format!("{name}^{{commit}}");
        let id = line(
            &self.top,
            &["rev-parse", "--verify", "-q", "--end-of-options", &wanted],
        )?;
        let subject = line(&self.top, &["log", "-1", "--format=%s", &id]).unwrap_or_default();
        Some(Commit { id, subject })
    }

    pub(crate) fn branch(&self) -> Option<String> {
        line(&self.top, &["symbolic-ref", "--short", "-q", "HEAD"])
    }

    pub(crate) fn contains(&self, newer: &str, older: &str) -> bool {
        newer == older || told(&self.top, &["merge-base", "--is-ancestor", older, newer]).is_ok()
    }

    pub(crate) fn remote_of(&self, branch: &str) -> String {
        line(&self.top, &["config", &format!("branch.{branch}.remote")])
            .filter(|remote| remote != ".")
            .unwrap_or_else(|| "origin".to_owned())
    }

    pub(crate) fn has_branch(&self, branch: &str) -> bool {
        let remote = format!("refs/remotes/{}/{branch}", self.remote_of(branch));
        [remote, format!("refs/heads/{branch}")]
            .iter()
            .any(|name| self.commit(name).is_some())
    }

    pub(crate) fn is_in(&self, branch: &str, commit: &str) -> bool {
        let remote = format!("refs/remotes/{}/{branch}", self.remote_of(branch));
        [remote, format!("refs/heads/{branch}")]
            .iter()
            .filter_map(|name| self.commit(name))
            .any(|tip| self.contains(&tip.id, commit))
    }

    pub(crate) fn changed(&self, with_new_files: bool) -> Result<Vec<String>> {
        let new_files = if with_new_files {
            "--untracked-files=normal"
        } else {
            "--untracked-files=no"
        };
        let text = told(&self.top, &["status", "--porcelain", "-z", new_files])?;
        let mut fields = text.split_terminator('\0');
        let mut files = Vec::new();
        while let Some(field) = fields.next() {
            let (state, file) = field.split_at_checked(3).unwrap_or((field, ""));
            files.push(file.to_owned());
            if state.starts_with(['R', 'C']) {
                _ = fields.next();
            }
        }
        Ok(files)
    }

    pub(crate) fn new_files_in(&self, folder: &str) -> Result<Vec<String>> {
        let folder = format!(":(top,literal){folder}");
        let args = ["ls-files", "--others", "--exclude-standard", "-z", "--"];
        let text = told(&self.top, &[args.as_slice(), &[&folder]].concat())?;
        Ok(text.split_terminator('\0').map(str::to_owned).collect())
    }

    pub(crate) fn count_between(&self, older: &str, newer: &str) -> Option<usize> {
        let range = format!("{older}..{newer}");
        line(&self.top, &["rev-list", "--count", &range])?
            .parse()
            .ok()
    }
}
