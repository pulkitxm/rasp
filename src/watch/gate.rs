use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::tree::{self, Stamp};
use super::writers;
use crate::hooks::git;

const MOST_NAMED: usize = 50;

#[derive(Debug, Default)]
pub(super) struct Gate {
    judged: Mutex<BTreeMap<PathBuf, Judged>>,
    ours: Mutex<BTreeMap<PathBuf, Stamp>>,
}

#[derive(Debug, Default)]
struct Judged {
    index: Option<Stamp>,
    edited: BTreeSet<PathBuf>,
}

#[derive(Debug, Default)]
pub(super) struct Untouched {
    pub(super) later: BTreeSet<PathBuf>,
    pub(super) by_git: BTreeSet<PathBuf>,
}

impl Untouched {
    pub(super) fn holds(&self, path: &Path) -> bool {
        self.later.contains(path) || self.by_git.contains(path)
    }
}

fn top(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
}

fn git_dir(top: &Path) -> PathBuf {
    let dir = top.join(".git");
    std::fs::read_to_string(&dir)
        .ok()
        .and_then(|text| Some(top.join(text.strip_prefix("gitdir:")?.trim())))
        .unwrap_or(dir)
}

fn is_locked(top: &Path) -> bool {
    git_dir(top).join("index.lock").exists()
}

fn ask(top: &Path, question: &[&str], names: &[&Path]) -> Option<Vec<Vec<u8>>> {
    let args: Vec<OsString> = question
        .iter()
        .map(OsString::from)
        .chain(names.iter().map(|name| name.as_os_str().to_owned()))
        .collect();
    let answer = git::output(dunce::simplified(top), &args).ok()?;
    Some(
        answer
            .split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(<[u8]>::to_vec)
            .collect(),
    )
}

fn written_by_git(top: &Path, files: &BTreeSet<PathBuf>) -> Option<BTreeSet<PathBuf>> {
    let mut names: Vec<&Path> = files
        .iter()
        .filter_map(|file| file.strip_prefix(top).ok())
        .collect();
    if names.len() > MOST_NAMED {
        names.clear();
    }
    let mut tracked: BTreeSet<PathBuf> = ask(top, &["ls-files", "-z", "-v", "--"], &names)?
        .iter()
        .filter(|line| !line.starts_with(b"S") && !line.first().is_some_and(u8::is_ascii_lowercase))
        .filter_map(|line| line.get(2..))
        .map(|name| top.join(git::name(name)))
        .filter(|path| files.contains(path))
        .collect();
    if tracked.is_empty() {
        return Some(tracked);
    }
    let changed = ask(top, &["diff-files", "-z", "--name-status", "--"], &names)?;
    let mut unmerged = BTreeSet::new();
    for pair in changed.chunks(2) {
        let [status, name] = pair else {
            return None;
        };
        let path = top.join(git::name(name));
        if status == b"U" {
            _ = unmerged.insert(path);
        } else {
            _ = tracked.remove(&path);
        }
    }
    tracked.extend(unmerged.intersection(files).cloned());
    Some(tracked)
}

impl Gate {
    pub(super) fn open_for(&self, files: &BTreeSet<PathBuf>) -> (BTreeSet<PathBuf>, Untouched) {
        let mut now = BTreeSet::new();
        let mut untouched = Untouched::default();
        let mut by_repository: BTreeMap<&Path, BTreeSet<PathBuf>> = BTreeMap::new();
        for file in files {
            if writers::is_open(file) && !self.is_our_own(file) {
                _ = untouched.later.insert(file.clone());
            } else if let Some(top) = top(file) {
                _ = by_repository.entry(top).or_default().insert(file.clone());
            } else {
                _ = now.insert(file.clone());
            }
        }
        for (top, files) in by_repository {
            if is_locked(top) {
                untouched.later.extend(files);
                continue;
            }
            let (edited, by_git) = self.judge(top, &files);
            now.extend(edited);
            untouched.by_git.extend(by_git);
        }
        (now, untouched)
    }

    fn judged<T>(&self, top: &Path, index: Option<Stamp>, use_it: impl Fn(&mut Judged) -> T) -> T {
        let mut judged = self.judged.lock().unwrap_or_else(PoisonError::into_inner);
        let known = judged.entry(top.to_path_buf()).or_default();
        if !Stamp::are_same(known.index, index) {
            *known = Judged {
                index,
                edited: BTreeSet::new(),
            };
        }
        let answer = use_it(known);
        drop(judged);
        answer
    }

    fn judge(
        &self,
        top: &Path,
        files: &BTreeSet<PathBuf>,
    ) -> (BTreeSet<PathBuf>, BTreeSet<PathBuf>) {
        let index = tree::stamp(&git_dir(top).join("index"));
        let new = self.judged(top, index, |known| files - &known.edited);
        let by_git = if new.is_empty() {
            new
        } else {
            written_by_git(top, &new).unwrap_or_default()
        };
        let edited = files - &by_git;
        self.judged(top, index, |known| {
            known.edited.extend(edited.iter().cloned());
        });
        (edited, by_git)
    }

    fn is_our_own(&self, file: &Path) -> bool {
        let ours = self.ours.lock().unwrap_or_else(PoisonError::into_inner);
        ours.get(file)
            .is_some_and(|ours| Stamp::are_same(Some(*ours), tree::stamp(file)))
    }

    pub(super) fn has_written(&self, files: &BTreeSet<PathBuf>) {
        if writers::TELLS_THE_END {
            return;
        }
        let ours = files
            .iter()
            .filter_map(|file| Some((file.clone(), tree::stamp(file)?)));
        *self.ours.lock().unwrap_or_else(PoisonError::into_inner) = ours.collect();
    }

    pub(super) fn opens_for(path: &Path) -> bool {
        !writers::is_open(path) && !top(path).is_some_and(is_locked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(top: &Path, args: &[&str]) {
        let output = std::process::Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(["-c", "core.autocrlf=false"])
            .args(args)
            .current_dir(top)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(
            output.status.success() || args[0] == "merge",
            "{args:?} {output:?}"
        );
    }

    fn save(path: PathBuf, text: &str) -> PathBuf {
        std::fs::write(&path, text).unwrap();
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(before).unwrap();
        path
    }

    #[test]
    fn only_edited_files_are_written_and_none_while_git_works() {
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path().canonicalize().unwrap();
        let [edited, same, new, both] =
            ["a", "b [1]", "c", "d"].map(|name| save(top.join(name), "1\n"));
        git(&top, &["init", "-q", "-b", "main"]);
        git(&top, &["add", "a", "b [1]", "d"]);
        git(&top, &["commit", "-qm", "one"]);
        git(&top, &["checkout", "-qb", "side"]);
        drop(save(both.clone(), "two\n"));
        git(&top, &["commit", "-qam", "two"]);
        git(&top, &["checkout", "-q", "main"]);
        drop(save(both.clone(), "three\n"));
        git(&top, &["commit", "-qam", "three"]);
        git(&top, &["merge", "-q", "side"]);
        drop(save(edited.clone(), "22\n"));
        let files = BTreeSet::from([&edited, &same, &new, &both].map(Clone::clone));
        std::thread::sleep(std::time::Duration::from_millis(400));
        let gate = Gate::default();
        for _ in 0..2 {
            let (now, untouched) = gate.open_for(&files);
            assert_eq!(now, BTreeSet::from([edited.clone(), new.clone()]));
            assert_eq!(
                untouched.by_git,
                BTreeSet::from([same.clone(), both.clone()])
            );
            assert_eq!(untouched.later, BTreeSet::new());
        }
        git(&top, &["update-index", "--skip-worktree", "b [1]"]);
        assert!(gate.open_for(&files).0.contains(&same));
        std::fs::write(top.join(".git/index.lock"), "").unwrap();
        assert!(!Gate::opens_for(&edited));
        assert_eq!(gate.open_for(&files).1.later, files);
        std::fs::remove_file(top.join(".git/index.lock")).unwrap();
        assert!(Gate::opens_for(&edited));
        git(&top, &["checkout", "-q", "--", "a"]);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let (now, untouched) = gate.open_for(&BTreeSet::from([edited.clone()]));
        assert!(now.is_empty() && untouched.by_git.contains(&edited));
    }
}
