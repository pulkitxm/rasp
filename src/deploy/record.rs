use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

use super::repo::{Commit, Repo};

const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.');
const KEPT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Release {
    pub(crate) commit: String,
    pub(crate) subject: String,
    pub(crate) since: String,
    pub(crate) run: u64,
    pub(crate) by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) version: Option<String>,
    pub(crate) is_good: bool,
}

impl Release {
    pub(crate) fn shown(&self) -> String {
        format!("{} {}", super::repo::short(&self.commit), self.subject)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Ending {
    Running,
    Passed,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stage {
    Before,
    Command,
    Check,
    Rollback,
}

impl Stage {
    pub(crate) const fn shown(self) -> &'static str {
        match self {
            Self::Before => "what runs before",
            Self::Command => "the command",
            Self::Check => "the check",
            Self::Rollback => "the way back",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Run {
    #[serde(rename = "run")]
    pub(crate) number: u64,
    pub(crate) commit: String,
    pub(crate) subject: String,
    pub(crate) started: String,
    pub(crate) by: String,
    pub(crate) stage: Stage,
    pub(crate) ending: Ending,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct State {
    #[serde(default)]
    pub(crate) runs: u64,
    #[serde(default)]
    pub(crate) out: Option<Release>,
    #[serde(default)]
    pub(crate) releases: Vec<Release>,
    #[serde(default)]
    pub(crate) back_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) broken: Option<String>,
    #[serde(default)]
    pub(crate) last: Option<Run>,
}

pub(crate) fn now() -> String {
    jiff::Timestamp::now()
        .round(jiff::Unit::Second)
        .unwrap_or_else(|_| jiff::Timestamp::now())
        .to_string()
}

impl State {
    pub(crate) fn is_new(&self, repo: &Repo, commit: &str) -> bool {
        let good = self.out.as_ref().filter(|out| out.is_good);
        if self.broke_off().is_some() && good.is_some_and(|out| out.commit == commit) {
            return true;
        }
        let known = good.map(|out| &out.commit).into_iter();
        !known
            .chain(&self.back_from)
            .any(|known| repo.contains(known, commit))
    }

    pub(crate) fn why_not_new(&self, repo: &Repo, commit: &Commit) -> String {
        let shown = commit.shown();
        let back_from = self.back_from.as_deref();
        let good = self.out.as_ref().filter(|out| out.is_good);
        match back_from.filter(|back_from| repo.contains(back_from, &commit.id)) {
            _ if good.is_some_and(|out| repo.contains(&out.commit, &commit.id)) => {
                format!("{shown} is out already")
            }
            Some(back_from) if back_from == commit.id => {
                format!("{shown} was taken back; the next commit is new")
            }
            Some(back_from) => format!(
                "{shown} is older than {}, which was taken back; the next commit is new",
                super::repo::short(back_from)
            ),
            None => format!("{shown} is out already"),
        }
    }

    pub(crate) fn earlier(&self) -> Option<&Release> {
        self.way_back_from(self.out.as_ref().map_or("", |out| &out.commit))
    }

    pub(crate) fn way_back_from(&self, commit: &str) -> Option<&Release> {
        let mut releases = self.releases.iter().rev();
        releases.find(|release| {
            release.commit != commit && self.back_from.as_ref() != Some(&release.commit)
        })
    }

    pub(crate) fn take_back(&mut self, repo: &Repo, bad: Option<&str>) {
        let Some(bad) = bad else {
            self.back_from = None;
            return;
        };
        self.releases.retain(|release| release.commit != bad);
        let known = self.back_from.as_ref();
        if known.is_none_or(|known| !repo.contains(known, bad)) {
            self.back_from = Some(bad.to_owned());
        }
    }

    pub(crate) fn broke_off(&self) -> Option<&str> {
        let last = self
            .last
            .as_ref()
            .filter(|last| last.ending != Ending::Passed && last.stage == Stage::Command);
        self.broken
            .as_deref()
            .or_else(|| last.map(|last| last.commit.as_str()))
    }

    pub(crate) fn way_back(&self) -> Option<&Release> {
        let still_out = self.out.as_ref().filter(|out| out.is_good);
        match (self.broke_off(), still_out) {
            (Some(broken), Some(out)) if out.commit != broken => Some(out),
            _ => self.earlier(),
        }
    }

    pub(crate) fn bad(&self) -> Option<String> {
        self.broke_off()
            .or_else(|| self.out.as_ref().map(|out| out.commit.as_str()))
            .map(str::to_owned)
    }

    pub(crate) fn forget_after(&mut self, commit: &str) {
        let known = self.releases.iter().rposition(|one| one.commit == commit);
        if let Some(at) = known {
            self.releases.truncate(at + 1);
        }
    }

    pub(crate) fn begin(&mut self, commit: &Commit, by: &str, stage: Stage) -> u64 {
        self.runs = self.runs.saturating_add(1);
        self.last = Some(Run {
            number: self.runs,
            commit: commit.id.clone(),
            subject: commit.subject.clone(),
            started: now(),
            by: by.to_owned(),
            stage,
            ending: Ending::Running,
            reason: None,
        });
        self.runs
    }

    pub(crate) const fn reach(&mut self, stage: Stage) {
        if let Some(last) = &mut self.last {
            last.stage = stage;
        }
    }

    pub(crate) fn end(&mut self, ending: Ending, reason: Option<String>) {
        if let Some(last) = &mut self.last {
            last.ending = ending;
            last.reason = reason;
        }
    }

    pub(crate) fn put_out(&mut self, release: Release) {
        if release.is_good {
            self.releases.retain(|known| known.commit != release.commit);
            self.releases.push(release.clone());
            let old = self.releases.len().saturating_sub(KEPT);
            drop(self.releases.drain(..old));
        }
        self.out = Some(release);
        self.broken = None;
    }
}

pub(crate) struct Book {
    file: PathBuf,
    lock: PathBuf,
    pub(crate) id: String,
}

pub(crate) struct Turn {
    _lock: File,
    pub(crate) has_waited: bool,
}

fn title(root: &Path, top: &Path, name: &str) -> String {
    let top = top.canonicalize().unwrap_or_else(|_| top.to_path_buf());
    let inside = root.strip_prefix(&top).unwrap_or_else(|_| Path::new(""));
    let mut title = inside.to_string_lossy().replace('\\', "/");
    if !title.is_empty() {
        title.push('/');
    }
    title.push_str(name);
    utf8_percent_encode(&title, PLAIN).to_string()
}

impl Book {
    pub(crate) fn of(root: &Path, repo: &Repo, name: &str) -> Self {
        let folder = repo.common.join("rasp").join("deploy");
        let title = title(root, &repo.top, name);
        Self {
            file: folder.join(format!("{title}.json")),
            lock: folder.join(format!("{title}.lock")),
            id: format!("deploy {} {title}", repo.common.display()),
        }
    }

    pub(crate) fn read(&self) -> Result<State> {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(State::default());
            }
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", self.file.display()));
            }
        };
        let mut state: State = serde_json::from_str(&text).with_context(|| {
            format!(
                "cannot read {}, where rasp keeps what is out; delete it to start over",
                self.file.display()
            )
        })?;
        if !self.is_taken()
            && let Some(last) = &mut state.last
            && last.ending == Ending::Running
        {
            last.ending = Ending::Stopped;
        }
        Ok(state)
    }

    pub(crate) fn write(&self, state: &State) -> Result<()> {
        let mut text = serde_json::to_string_pretty(state)?;
        text.push('\n');
        crate::write::replace(&self.file, text)
            .with_context(|| format!("cannot write {}", self.file.display()))
    }

    fn open(&self) -> Result<File> {
        if let Some(folder) = self.lock.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("cannot create {}", folder.display()))?;
        }
        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock)
            .with_context(|| format!("cannot open {}", self.lock.display()))
    }

    fn is_taken(&self) -> bool {
        File::open(&self.lock)
            .is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
    }

    pub(crate) fn take_turn(&self, waits: impl FnOnce() -> Result<()>) -> Result<Turn> {
        let lock = self.open()?;
        let mut has_waited = false;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                waits()?;
                has_waited = true;
                lock.lock()
                    .context("cannot wait for the other deployment")?;
            }
            Err(TryLockError::Error(error)) => {
                return Err(error).with_context(|| {
                    format!(
                        "cannot lock {}, so two deployments could overlap",
                        self.lock.display()
                    )
                });
            }
        }
        Ok(Turn {
            _lock: lock,
            has_waited,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Release, State, title};

    fn release(commit: &str, is_good: bool) -> Release {
        Release {
            commit: commit.to_owned(),
            subject: String::new(),
            since: super::now(),
            run: 1,
            by: "hand".to_owned(),
            version: None,
            is_good,
        }
    }

    #[test]
    fn each_folder_of_a_repository_has_its_own_record() {
        let top = Path::new("/nowhere/shop");
        assert_eq!(title(top, top, "site"), "site");
        assert_eq!(
            title(&top.join("apps/web"), top, "site"),
            "apps%2Fweb%2Fsite"
        );
        assert_eq!(
            title(&top.join(r"apps\web"), top, "site"),
            "apps%2Fweb%2Fsite",
            "backslashes"
        );
    }

    #[test]
    fn the_way_back_is_the_last_good_release_before_the_one_that_is_out() {
        let mut state = State::default();
        assert_eq!(state.earlier(), None, "nothing was out");
        state.put_out(release("a", true));
        assert_eq!(state.earlier(), None, "only one");
        state.put_out(release("b", true));
        state.put_out(release("c", false));
        assert_eq!(state.earlier().unwrap().commit, "b");
        state.put_out(release("c", true));
        assert_eq!(state.earlier().unwrap().commit, "b");
        state.back_from = Some("b".to_owned());
        assert_eq!(state.earlier().unwrap().commit, "a", "b was taken back");
        for number in 0..50 {
            state.put_out(release(&format!("n{number}"), true));
        }
        assert_eq!(state.releases.len(), super::KEPT);
    }
}
