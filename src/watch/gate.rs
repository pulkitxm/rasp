use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::tree::{self, Stamp};
use super::writers;
use crate::hooks::git;

const MOST_NAMED: usize = 50;
const MOST_QUESTIONS: usize = 3;
const LIST: [&str; 4] = ["ls-files", "-z", "-v", "--"];
const EDITED: [&str; 4] = ["ls-files", "-z", "-m", "--"];

#[derive(Debug, Default)]
pub(super) struct Gate {
    judged: Mutex<BTreeMap<PathBuf, Judged>>,
}

#[derive(Debug, Default)]
struct Judged {
    index: Option<Stamp>,
    edited: BTreeMap<PathBuf, Option<Stamp>>,
}

#[derive(Debug, Default)]
pub(super) struct Untouched {
    pub(super) later: BTreeSet<PathBuf>,
    pub(super) by_git: BTreeSet<PathBuf>,
    pub(super) failed: BTreeSet<PathBuf>,
    pub(super) moved_here: BTreeSet<PathBuf>,
}

impl Untouched {
    pub(super) fn holds(&self, path: &Path) -> bool {
        self.later.contains(path) || self.by_git.contains(path) || self.moved_here.contains(path)
    }
}

fn top(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|folder| folder.join(".git").exists())
}

fn git_dir(top: &Path) -> PathBuf {
    let dir = top.join(".git");
    rasp_write::read_to_string(&dir)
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
    let answer = git::look(dunce::simplified(top), &args).ok()?.stdout;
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
    let mut by_git = BTreeSet::new();
    let mut unmerged = BTreeSet::new();
    let edited = || ask(top, &EDITED, &names);
    let (edited, listed) = rasp_write::both(edited, || ask(top, &LIST, &names));
    for line in listed? {
        let (Some(tag), Some(name)) = (line.first(), line.get(2..)) else {
            return None;
        };
        let path = top.join(git::name(name));
        if *tag == b'S' || tag.is_ascii_lowercase() || !files.contains(&path) {
            continue;
        }
        if *tag == b'M' {
            _ = unmerged.insert(path);
        } else {
            _ = by_git.insert(path);
        }
    }
    for name in edited.flatten()? {
        _ = by_git.remove(&top.join(git::name(&name)));
    }
    by_git.extend(unmerged);
    Some(by_git)
}

fn by_repository(files: BTreeSet<PathBuf>) -> BTreeMap<Option<PathBuf>, BTreeSet<PathBuf>> {
    let mut tops: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
    let mut found: BTreeMap<Option<PathBuf>, BTreeSet<PathBuf>> = BTreeMap::new();
    for file in files {
        let folder = file.parent().unwrap_or(&file).to_path_buf();
        let top = tops
            .entry(folder)
            .or_insert_with(|| top(&file).map(Path::to_path_buf));
        _ = found.entry(top.clone()).or_default().insert(file);
    }
    found
}

impl Gate {
    pub(super) fn admit(&self, files: &BTreeSet<PathBuf>) -> (BTreeSet<PathBuf>, Untouched) {
        let mut now = BTreeSet::new();
        let mut untouched = Untouched::default();
        for (top, files) in by_repository(files.clone()) {
            let Some(top) = top else {
                now.extend(files);
                continue;
            };
            let by_git = if is_locked(&top) {
                BTreeSet::new()
            } else {
                self.written_by_git(&top, &files)
            };
            if is_locked(&top) {
                untouched.later.extend(files);
            } else {
                now.extend(&files - &by_git);
                untouched.by_git.extend(by_git);
            }
        }
        for file in writers::not_done(&now) {
            _ = now.remove(&file);
            _ = untouched.later.insert(file);
        }
        (now, untouched)
    }

    fn judged<T>(&self, top: &Path, index: Option<Stamp>, use_it: impl Fn(&mut Judged) -> T) -> T {
        let mut judged = self.judged.lock().unwrap_or_else(PoisonError::into_inner);
        let known = judged.entry(top.to_path_buf()).or_default();
        if !Stamp::are_same(known.index, index) {
            *known = Judged {
                index,
                edited: BTreeMap::new(),
            };
        }
        let answer = use_it(known);
        drop(judged);
        answer
    }

    fn written_by_git(&self, top: &Path, files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let index = git_dir(top).join("index");
        let mut by_git = BTreeSet::new();
        for _ in 0..MOST_QUESTIONS {
            let before = tree::stamp(&index);
            by_git = self.written_by(before, top, files);
            if Stamp::are_same(before, tree::stamp(&index)) {
                break;
            }
            drop(self.judged(top, None, |known| std::mem::take(&mut known.edited)));
        }
        by_git
    }

    fn written_by(
        &self,
        index: Option<Stamp>,
        top: &Path,
        files: &BTreeSet<PathBuf>,
    ) -> BTreeSet<PathBuf> {
        let stamps: BTreeMap<&PathBuf, Option<Stamp>> =
            files.iter().map(|file| (file, tree::stamp(file))).collect();
        let is_new = |known: &Judged, file: &PathBuf, stamp: Option<Stamp>| {
            let before = known.edited.get(file);
            before.is_none_or(|before| !Stamp::are_same(*before, stamp))
        };
        let new: BTreeSet<PathBuf> = self.judged(top, index, |known| {
            stamps
                .iter()
                .filter(|(file, stamp)| is_new(known, file, **stamp))
                .map(|(file, _)| (*file).clone())
                .collect()
        });
        if new.is_empty() {
            return new;
        }
        let by_git = written_by_git(top, &new).unwrap_or_default();
        self.judged(top, index, |known| {
            let edited = stamps.iter().filter(|(file, _)| !by_git.contains(**file));
            known
                .edited
                .extend(edited.map(|(file, stamp)| ((*file).clone(), *stamp)));
        });
        by_git
    }

    pub(super) fn ready(waiting: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let mut ready: BTreeSet<PathBuf> = by_repository(waiting.clone())
            .into_iter()
            .filter(|(top, _)| !top.as_deref().is_some_and(is_locked))
            .flat_map(|(_, files)| files)
            .collect();
        for file in writers::being_written(&ready) {
            _ = ready.remove(&file);
        }
        ready
    }

    pub(super) fn lock_above(waiting: &BTreeSet<PathBuf>) -> Option<PathBuf> {
        by_repository(waiting.clone())
            .into_keys()
            .flatten()
            .find(|top| is_locked(top))
            .map(|top| git_dir(&top).join("index.lock"))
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
        std::fs::File::options()
            .write(true)
            .open(&same)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(9))
            .unwrap();
        for _ in 0..2 {
            let (now, untouched) = gate.admit(&files);
            assert_eq!(now, BTreeSet::from([edited.clone(), new.clone()]));
            assert_eq!(
                untouched.by_git,
                BTreeSet::from([same.clone(), both.clone()])
            );
            assert_eq!(untouched.later, BTreeSet::new());
        }
        git(&top, &["update-index", "--skip-worktree", "b [1]"]);
        assert!(gate.admit(&files).0.contains(&same));
        std::fs::write(top.join(".git/index.lock"), "").unwrap();
        assert!(Gate::ready(&files).is_empty());
        assert_eq!(Gate::lock_above(&files), Some(top.join(".git/index.lock")));
        assert_eq!(gate.admit(&files).1.later, files);
        std::fs::remove_file(top.join(".git/index.lock")).unwrap();
        assert_eq!(Gate::ready(&files), files);
        git(&top, &["checkout", "-q", "--", "a"]);
        std::thread::sleep(std::time::Duration::from_millis(400));
        let (now, untouched) = gate.admit(&BTreeSet::from([edited.clone()]));
        assert!(now.is_empty() && untouched.by_git.contains(&edited));
    }

    #[cfg(unix)]
    #[test]
    fn a_saved_file_starts_no_program_that_git_settings_name() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let top = folder.path().canonicalize().unwrap();
        let file = save(top.join("a"), "1\n");
        drop(save(top.join(".gitattributes"), "a filter=other\n"));
        git(&top, &["init", "-q", "-b", "main"]);
        git(&top, &["add", "-A"]);
        git(&top, &["commit", "-qm", "one"]);
        let mark = top.join(".git/mark");
        let program = top.join(".git/program");
        let text = format!("#!/bin/sh\necho ran $# >> '{}'\ncat\n", mark.display());
        std::fs::write(&program, text).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        for key in ["filter.other.clean", "core.fsmonitor"] {
            git(&top, &["config", key, program.to_str().unwrap()]);
        }
        std::fs::write(&file, "2\n").unwrap();
        let before = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        let edited = std::fs::File::options().write(true).open(&file).unwrap();
        edited.set_modified(before).unwrap();
        git(&top, &["ls-files", "-m"]);
        let ran = std::fs::read_to_string(&mark).unwrap();
        assert!(ran.contains("ran 0") && ran.contains("ran 2"), "{ran}");
        std::fs::remove_file(&mark).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let (now, _) = Gate::default().admit(&BTreeSet::from([file.clone()]));
        assert!(!mark.exists());
        assert_eq!(now, BTreeSet::from([file]));
    }
}
