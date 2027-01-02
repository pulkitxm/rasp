use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};

use super::config::ANY_BRANCH;
use super::record::Book;
use super::repo::{Repo, git, told};
use crate::child::{Leftover, Session};
use crate::pipeline::{self, Loaded, exec};
use crate::style::{visible, visible_lines};

const LONGEST_FETCH: Duration = Duration::from_secs(120);
const LOOK_EVERY: Duration = Duration::from_millis(50);

pub(super) const INSTALLED: &str = "node_modules";

struct Checkout<'a> {
    repo: &'a Repo,
    folder: PathBuf,
    notes: Option<Leftover>,
    _leftover: Leftover,
    _place: tempfile::TempDir,
}

fn notes_of(checkout: &Path) -> Option<Leftover> {
    let text = std::fs::read_to_string(checkout.join(".git")).ok()?;
    let folder = checkout.join(text.strip_prefix("gitdir:")?.trim());
    let is_of_a_worktree = folder
        .parent()
        .is_some_and(|parent| parent.ends_with("worktrees"));
    is_of_a_worktree.then(|| Leftover::of_a_child(&folder))
}

impl Checkout<'_> {
    fn new<'a>(repo: &'a Repo, commit: &str) -> Result<Checkout<'a>> {
        drop(told(&repo.top, &["worktree", "prune"]));
        let place = crate::child::private_temp_folder().context("cannot create a folder")?;
        let leftover = Leftover::of_a_child(place.path());
        let real = dunce::canonicalize(place.path()).unwrap_or_else(|_| place.path().into());
        let folder = real.join("checkout");
        let shown = folder.to_string_lossy().into_owned();
        let mut checkout = Checkout {
            repo,
            folder,
            notes: None,
            _leftover: leftover,
            _place: place,
        };
        drop(told(
            &repo.top,
            &["worktree", "add", "--quiet", "--detach", &shown, commit],
        )?);
        checkout.notes = notes_of(&checkout.folder);
        if checkout.folder.join(".gitmodules").is_file() {
            let args = ["submodule", "update", "--quiet", "--init", "--recursive"];
            drop(told(&checkout.folder, &args)?);
        }
        Ok(checkout)
    }
}

impl Drop for Checkout<'_> {
    fn drop(&mut self) {
        let shown = self.folder.to_string_lossy().into_owned();
        let args = ["worktree", "remove", "--force", "--force", &shown];
        if told(&self.repo.top, &args).is_err() {
            drop(std::fs::remove_dir_all(&self.folder));
            drop(told(&self.repo.top, &["worktree", "prune"]));
        }
    }
}

fn wait(
    command: Command,
    errors: Option<Stdio>,
    limit: Option<Duration>,
) -> Result<Option<ExitStatus>> {
    let own = crate::child::in_own_session(&command);
    let is_own = own.is_some() || cfg!(windows);
    let mut command = own.unwrap_or(command);
    if let Some(errors) = errors {
        _ = command.stdout(Stdio::null()).stderr(errors);
    }
    let mut child = Session::start(command.stdin(Stdio::null()), is_own)?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            child.leave();
            return Ok(Some(status));
        }
        if limit.is_some_and(|limit| started.elapsed() > limit) {
            _ = child.end();
            return Ok(None);
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

fn fetch(repo: &Repo, remote: &str, branch: &str) -> Result<()> {
    let heard = tempfile::NamedTempFile::new()?;
    let _leftover = Leftover::of_a_child(heard.path());
    let refs = format!("+refs/heads/{branch}:refs/remotes/{remote}/{branch}");
    let mut command = git(&repo.top);
    _ = command
        .env("GIT_HTTP_LOW_SPEED_LIMIT", "1000")
        .env("GIT_HTTP_LOW_SPEED_TIME", "30")
        .args(["fetch", "--quiet", "--no-tags", "--", remote, &refs]);
    let errors = Stdio::from(heard.reopen()?);
    match wait(command, Some(errors), Some(LONGEST_FETCH))? {
        Some(status) if status.success() => Ok(()),
        Some(_) => {
            let said = std::fs::read(heard.path()).unwrap_or_default();
            bail!("{}", String::from_utf8_lossy(&said).trim().to_owned())
        }
        None => bail!("git fetch took longer than {} s", LONGEST_FETCH.as_secs()),
    }
}

pub(super) fn deploy_a_checkout(
    loaded: &Loaded,
    repo: &Repo,
    name: &str,
    commit: &str,
    by: &str,
    more: &[OsString],
) -> Result<ExitCode> {
    let checkout = Checkout::new(repo, commit)?;
    let top = repo.top.canonicalize().unwrap_or_else(|_| repo.top.clone());
    let inside = loaded
        .root
        .strip_prefix(&top)
        .unwrap_or_else(|_| Path::new(""));
    let folder = checkout.folder.join(inside);
    if !folder.is_dir() {
        bail!("{} is not in commit {commit}", inside.display());
    }
    let mut command = crate::child::rasp().context("cannot locate the rasp binary")?;
    for variable in crate::hooks::git::LOCAL_VARIABLES {
        _ = command.env_remove(variable);
    }
    let outer = std::env::var(exec::RUNNING).unwrap_or_default();
    _ = command
        .args(["deploy", name])
        .arg("--env-from")
        .arg(loaded.env_root.as_ref().unwrap_or(&loaded.root))
        .args(more)
        .env(exec::RUNNING, format!("{outer}checkout\n"))
        .env(super::BY, by)
        .current_dir(&folder);
    let status = wait(command, None, None)?;
    let code = status.and_then(|status| status.code()).unwrap_or(1);
    let has = |place: &Path| place.join(INSTALLED).is_dir();
    if code != 0 && has(&loaded.root) && !has(&folder) {
        let now = if more.iter().any(|argument| argument == "--instead-of") {
            format!(
                "; to go back now, undo the bad commits with `git revert` and run `rasp deploy {name}`"
            )
        } else {
            String::new()
        };
        writeln!(
            pipeline::stdout(),
            "the clean checkout has no {INSTALLED}, and no task in `before` installs them; add one{now}"
        )?;
    }
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}

fn say(text: &str) -> Result<()> {
    let mut out = pipeline::stdout();
    let now = jiff::Zoned::now().strftime("%H:%M:%S").to_string();
    writeln!(out, "{now} {}", visible_lines(text))?;
    out.flush()?;
    Ok(())
}

pub(super) fn follow(
    loaded: &Loaded,
    repo: &Repo,
    name: &str,
    every: Duration,
    by: &str,
) -> Result<ExitCode> {
    let branch = loaded
        .config
        .deploy
        .get(name)
        .map(|deployment| deployment.branch.clone())
        .context("the deployment is gone")?;
    if branch == ANY_BRANCH {
        bail!("--follow needs one branch to look at, and [deploy.{name}] has `branch = \"*\"`");
    }
    let remote = repo.remote_of(&branch);
    if told(&repo.top, &["remote", "get-url", &remote]).is_err() {
        bail!(
            "--follow looks at the branch {branch} of {remote}, and there is no such remote; add it with `git remote add {remote} ADDRESS`"
        );
    }
    let book = Book::of(&loaded.root, repo, name);
    say(&format!(
        "following {branch} of {remote} for {name}, every {} s; stop with ctrl-c",
        every.as_secs()
    ))?;
    let mut is_reachable = true;
    let mut tried = None;
    loop {
        match fetch(repo, &remote, &branch) {
            Ok(()) => {
                if !is_reachable {
                    say(&format!("{remote} answers again"))?;
                }
                is_reachable = true;
            }
            Err(error) => {
                if is_reachable {
                    say(&format!(
                        "cannot fetch {branch}, and tries again every {} s: {error:#}",
                        every.as_secs()
                    ))?;
                }
                is_reachable = false;
            }
        }
        if is_reachable
            && let Some(tip) = repo.commit(&format!("refs/remotes/{remote}/{branch}"))
            && tried.as_ref() != Some(&tip.id)
        {
            if book.read()?.is_new(repo, &tip.id) {
                say(&format!("new on {branch}: {}", visible(&tip.shown())))?;
                let more = ["--if-new".into()];
                match deploy_a_checkout(loaded, repo, name, &tip.id, by, &more) {
                    Ok(code) if code == ExitCode::SUCCESS => {}
                    Ok(_) => say(&format!(
                        "{} is not tried again; the next commit on {branch} is",
                        tip.short()
                    ))?,
                    Err(error) => say(&format!("cannot deploy {}: {error:#}", tip.short()))?,
                }
            }
            tried = Some(tip.id);
        }
        std::thread::sleep(every);
    }
}
