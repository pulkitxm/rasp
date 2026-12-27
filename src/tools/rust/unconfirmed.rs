use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use rasp_write::once_a_file_is_free;
use serde::{Deserialize, Serialize};

use super::{Workspace, canonical, private_target};

const PREFIX: &str = ".rasp-unconfirmed-";
const SUFFIX: &str = ".jsonl";

pub(super) const LEFT: &str = "an earlier run of rasp was stopped before clippy confirmed its fix in this file; `rasp lint --fix` takes it out";

#[derive(Serialize, Deserialize)]
struct Trial {
    path: PathBuf,
    before: String,
    after: String,
}

pub(super) struct Journal {
    folder: PathBuf,
    root: PathBuf,
    open: Option<(PathBuf, File)>,
}

impl Journal {
    pub(super) fn of(root: &Path, workspace: &Workspace) -> Self {
        let folder = private_target(root, &workspace.root, &workspace.target);
        Self::within(
            folder.unwrap_or_else(|| workspace.target.clone()),
            &workspace.root,
        )
    }

    fn within(folder: PathBuf, root: &Path) -> Self {
        Self {
            folder,
            root: canonical(root),
            open: None,
        }
    }

    pub(super) fn note(&mut self, path: &Path, before: &str, after: &str) -> io::Result<()> {
        let path = canonical(path);
        let trial = Trial {
            path: path.strip_prefix(&self.root).unwrap_or(&path).to_path_buf(),
            before: before.to_owned(),
            after: after.to_owned(),
        };
        self.append(&trial).map_err(|error| {
            let folder = self.folder.display();
            io::Error::new(
                error.kind(),
                format!(
                    "its fix was not tried, because rasp could not note it in {folder}: {error}"
                ),
            )
        })
    }

    fn append(&mut self, trial: &Trial) -> io::Result<()> {
        let mut line = serde_json::to_vec(trial)?;
        line.push(b'\n');
        if self.open.is_none() {
            self.open = Some(self.start()?);
        }
        if let Some((_, file)) = &mut self.open {
            file.write_all(&line)?;
            file.sync_data()?;
        }
        Ok(())
    }

    fn start(&self) -> io::Result<(PathBuf, File)> {
        std::fs::create_dir_all(&self.folder)?;
        loop {
            let staged = once_a_file_is_free(|| {
                tempfile::Builder::new()
                    .prefix(PREFIX)
                    .suffix(SUFFIX)
                    .make_in(&self.folder, create)
            })?;
            drop(staged.as_file().lock());
            match staged.keep() {
                Ok((file, path)) if path.try_exists()? => return Ok((path, file)),
                Err(kept) if kept.error.kind() != io::ErrorKind::NotFound => {
                    return Err(kept.error);
                }
                _ => {}
            }
        }
    }

    pub(super) fn close(&mut self) {
        if let Some((path, file)) = self.open.take() {
            discard(&path, file);
        }
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        self.close();
    }
}

fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    _ = options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    let options = std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn discard(path: &Path, file: File) {
    drop(file.set_len(0));
    let is_removed = std::fs::remove_file(path).is_ok();
    drop(file);
    if !is_removed {
        drop(std::fs::remove_file(path));
    }
}

#[derive(PartialEq, Eq)]
enum State {
    Before,
    Tried,
    Changed,
}

impl Trial {
    fn state(&self, path: &Path) -> io::Result<State> {
        match once_a_file_is_free(|| std::fs::read(path)) {
            Ok(now) if now == self.before.as_bytes() => Ok(State::Before),
            Ok(now) if now == self.after.as_bytes() => Ok(State::Tried),
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(State::Changed),
        }
    }
}

struct Abandoned {
    path: PathBuf,
    file: File,
    trials: Vec<Trial>,
}

fn abandoned(folders: &[PathBuf]) -> impl Iterator<Item = Abandoned> {
    let entries = folders
        .iter()
        .filter_map(|folder| once_a_file_is_free(|| std::fs::read_dir(folder)).ok())
        .flatten()
        .flatten();
    entries
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_str();
            name.is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX))
        })
        .filter_map(|entry| taken(entry.path()))
}

fn taken(path: PathBuf) -> Option<Abandoned> {
    let open = || OpenOptions::new().read(true).write(true).open(&path);
    let mut file = once_a_file_is_free(open).ok()?;
    file.try_lock().ok()?;
    let mut text = Vec::new();
    _ = io::copy(&mut file, &mut text).ok()?;
    let trials: Vec<Trial> = text
        .split_inclusive(|byte| *byte == b'\n')
        .map_while(|line| serde_json::from_slice(line.strip_suffix(b"\n")?).ok())
        .collect();
    Some(Abandoned { path, file, trials })
}

fn folders(root: &Path, workspace: &Workspace) -> Vec<PathBuf> {
    std::iter::once(workspace.target.clone())
        .chain(crate::cache::known_cargo_target(root, &workspace.root))
        .collect()
}

#[derive(Default)]
pub(super) struct Restored {
    pub(super) files: Vec<PathBuf>,
    pub(super) changed: Vec<PathBuf>,
    pub(super) failed: Vec<(PathBuf, io::Error)>,
}

pub(super) fn restore(root: &Path, workspace: &Workspace) -> Restored {
    restore_in(&folders(root, workspace), &workspace.root)
}

fn restore_in(folders: &[PathBuf], root: &Path) -> Restored {
    let mut restored = Restored::default();
    for Abandoned { path, file, trials } in abandoned(folders) {
        let known = restored.failed.len();
        for trial in trials {
            let source = root.join(&trial.path);
            match trial.state(&source) {
                Ok(State::Before) => {}
                Ok(State::Changed) => restored.changed.push(source),
                Ok(State::Tried) => {
                    match crate::write::update(&source, &trial.after, &trial.before) {
                        Ok(()) => restored.files.push(source),
                        Err(error) => restored.failed.push((source, error)),
                    }
                }
                Err(error) => restored.failed.push((source, error)),
            }
        }
        if restored.failed.len() == known {
            discard(&path, file);
        } else {
            drop(file.unlock());
        }
    }
    restored
}

pub(super) fn left(root: &Path, workspace: &Workspace) -> Vec<PathBuf> {
    left_in(&folders(root, workspace), &workspace.root)
}

fn left_in(folders: &[PathBuf], root: &Path) -> Vec<PathBuf> {
    abandoned(folders)
        .flat_map(|Abandoned { file, trials, .. }| {
            drop(file.unlock());
            trials
        })
        .filter_map(|trial| {
            let path = root.join(&trial.path);
            let is_left = trial.state(&path).is_ok_and(|state| state == State::Tried);
            is_left.then_some(path)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Journal, PREFIX, left_in, restore_in};

    fn journals(folder: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                let name = path.file_name().unwrap().to_str().unwrap();
                name.starts_with(PREFIX)
            })
            .collect()
    }

    fn stopped(folder: &Path, trials: &[(&str, &str, &str)]) -> Vec<u8> {
        let mut journal = Journal::within(folder.join("target"), folder);
        for (name, before, after) in trials {
            std::fs::write(folder.join(name), after).unwrap();
            journal.note(&folder.join(name), before, after).unwrap();
        }
        let (path, file) = journal.open.take().unwrap();
        file.unlock().unwrap();
        std::fs::read(path).unwrap()
    }

    #[test]
    fn only_a_fix_that_is_still_in_place_is_taken_out() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        let target = [folder.join("target")];
        let names = ["tried.rs", "saved.rs", "back.rs", "gone.rs"];
        drop(stopped(
            &folder,
            &names.map(|name| (name, "// \u{e9}\r\nold", "// \u{e9}\r\nnew")),
        ));
        let [tried, saved, back, gone] = names.map(|name| folder.join(name));
        std::fs::write(&saved, "mine").unwrap();
        std::fs::write(&back, "// \u{e9}\r\nold").unwrap();
        std::fs::remove_file(&gone).unwrap();
        assert_eq!(left_in(&target, &folder), [tried.as_path()]);
        assert_eq!(journals(&target[0]).len(), 1);
        let restored = restore_in(&target, &folder);
        assert_eq!(restored.files, [tried.as_path()]);
        assert_eq!(restored.changed, [saved.as_path(), gone.as_path()]);
        assert_eq!(restored.failed.len(), 0);
        let old = "// \u{e9}\r\nold";
        for (path, wanted) in [(&tried, old), (&saved, "mine"), (&back, old)] {
            assert_eq!(std::fs::read_to_string(path).unwrap(), wanted);
        }
        assert_eq!(journals(&target[0]).len(), 0);
    }

    #[test]
    fn a_running_rasp_keeps_its_own_trials() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        let target = [folder.join("target")];
        let path = folder.join("a.rs");
        std::fs::write(&path, "new").unwrap();
        let mut journal = Journal::within(target[0].clone(), &folder);
        journal.note(&path, "old", "new").unwrap();
        assert_eq!(left_in(&target, &folder).len(), 0);
        assert_eq!(restore_in(&target, &folder).files.len(), 0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        journal.close();
        assert_eq!(journals(&target[0]).len(), 0);
    }

    #[test]
    fn a_journal_cut_at_any_byte_gives_only_whole_trials() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        let trials = [("a.rs", "old\n", "new\n"), ("b.rs", "old\n", "new\n")];
        let whole = stopped(&folder, &trials);
        let target = [folder.join("target")];
        let journal = journals(&target[0]).remove(0);
        let ends: Vec<usize> = whole
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'\n')
            .map(|(at, _)| at + 1)
            .collect();
        assert_eq!(ends.len(), 2);
        for end in 0..=whole.len() {
            std::fs::write(&journal, &whole[..end]).unwrap();
            let count = ends.iter().filter(|line| **line <= end).count();
            assert_eq!(left_in(&target, &folder).len(), count, "{end}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_starts_meanwhile_hides_no_journal() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        drop(stopped(&folder, &[("a.rs", "old", "new")]));
        let target = [folder.join("target")];
        let is_done = std::sync::atomic::AtomicBool::new(false);
        let found = std::thread::scope(|scope| {
            let start = || {
                while !is_done.load(std::sync::atomic::Ordering::Relaxed) {
                    _ = std::process::Command::new("true").status().unwrap();
                }
            };
            let starting = [start; 4].map(|start| scope.spawn(start));
            let found = (0..3000)
                .filter(|_| left_in(&target, &folder).len() == 1)
                .count();
            is_done.store(true, std::sync::atomic::Ordering::Relaxed);
            for thread in starting {
                thread.join().unwrap();
            }
            found
        });
        assert_eq!(found, 3000);
    }

    #[test]
    fn a_journal_that_was_cut_before_its_first_trial_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        let whole = stopped(&folder, &[("a.rs", "old", "new")]);
        let target = [folder.join("target")];
        let journal = journals(&target[0]).remove(0);
        for end in [0, 1, whole.len() - 1] {
            std::fs::write(&journal, &whole[..end]).unwrap();
            let restored = restore_in(&target, &folder);
            assert_eq!(restored.files.len() + restored.changed.len(), 0, "{end}");
            assert_eq!(restored.failed.len(), 0, "{end}");
            assert_eq!(journals(&target[0]).len(), 0, "{end}");
        }
        assert_eq!(std::fs::read_to_string(folder.join("a.rs")).unwrap(), "new");
    }

    #[test]
    fn a_journal_that_just_starts_is_never_taken_away() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dunce::canonicalize(dir.path()).unwrap();
        let target = [folder.join("target")];
        std::thread::scope(|scope| {
            let starting = scope.spawn(|| {
                for _ in 0..500 {
                    let journal = Journal::within(target[0].clone(), &folder);
                    let (path, file) = journal.start().unwrap();
                    assert!(path.exists());
                    super::discard(&path, file);
                }
            });
            while !starting.is_finished() {
                drop(restore_in(&target, &folder));
            }
        });
        assert_eq!(journals(&target[0]).len(), 0);
    }

    #[test]
    fn a_project_that_was_copied_restores_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let [one, two] = ["one", "two"].map(|name| base.join(name));
        std::fs::create_dir_all(&one).unwrap();
        drop(stopped(&one, &[("a.rs", "old", "new")]));
        std::fs::rename(&one, &two).unwrap();
        std::fs::create_dir_all(&one).unwrap();
        std::fs::write(one.join("a.rs"), "new").unwrap();
        let restored = restore_in(&[two.join("target")], &two);
        assert_eq!(restored.files, [two.join("a.rs")]);
        assert_eq!(std::fs::read_to_string(one.join("a.rs")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(two.join("a.rs")).unwrap(), "old");
    }
}
