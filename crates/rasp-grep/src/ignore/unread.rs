use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf};

use rasp_write::{name, once_a_file_is_free};

use super::dir::Ignore;
use super::walk::MOST_OPEN;
use super::{DirEntry, Error, WalkBuilder};

impl Error {
    pub fn refusal(&self) -> Option<io::Error> {
        match self {
            Error::Partial(errors) => errors.iter().find_map(Error::refusal),
            error => error.io_error().and_then(rasp_write::refusal),
        }
    }

    pub fn name_unread(&self, at: &Path) {
        match self {
            Error::Partial(errors) => errors.iter().for_each(|error| error.name_unread(at)),
            Error::WithPath { path, err } => err.name_unread(path),
            Error::WithDepth { err, .. } | Error::WithLineNumber { err, .. } => err.name_unread(at),
            Error::Io(error) => name(at, error),
            _ => {}
        }
    }
}

impl WalkBuilder {
    pub fn found(&self) -> (Vec<DirEntry>, Vec<Error>) {
        let mut found = (Vec::new(), Vec::new());
        let mut most_open = MOST_OPEN;
        drop(once_a_file_is_free(|| {
            found = (Vec::new(), Vec::new());
            for entry in self.build_with(most_open) {
                match entry {
                    Ok(entry) => found.0.push(entry),
                    Err(error) => found.1.push(error),
                }
            }
            most_open = 1;
            let refused = found.1.iter().find_map(Error::refusal);
            refused.map_or(Ok(()), Err)
        }));
        found
    }

    pub fn own(&self) -> Vec<DirEntry> {
        let (found, errors) = self.found();
        for error in errors {
            error.name_unread(Path::new("."));
        }
        found
    }

    pub fn leaves_out(&self, start: &Path, inside: &Path, is_dir: bool) -> bool {
        self.matcher(start)
            .is_some_and(|mut matcher| matcher.leaves_out(inside, is_dir))
    }

    pub fn matcher(&self, start: &Path) -> Option<Matcher> {
        start.is_dir().then(|| {
            let ignore = self.build_ignore().add_parents(start).0.add_child(start).0;
            Matcher {
                start: start.to_path_buf(),
                folders: HashMap::from([(start.to_path_buf(), Some(ignore))]),
            }
        })
    }
}

#[derive(Debug)]
pub struct Matcher {
    start: PathBuf,
    folders: HashMap<PathBuf, Option<Ignore>>,
}

impl Matcher {
    pub fn leaves_out(&mut self, inside: &Path, is_dir: bool) -> bool {
        let mut folder = self.start.clone();
        let mut parts = inside.components().peekable();
        while let Some(Component::Normal(part)) = parts.next() {
            let Some(Some(ignore)) = self.folders.get(&folder) else {
                return true;
            };
            folder.push(part);
            if parts.peek().is_none() {
                return ignore.leaves_out(&folder, is_dir);
            }
            if !self.folders.contains_key(&folder) {
                let is_walked = !ignore.leaves_out(&folder, true);
                let known = is_walked.then(|| ignore.add_child(&folder).0);
                self.folders.insert(folder.clone(), known);
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{WalkBuilder, tests::TempDir};

    #[test]
    fn a_file_is_left_out_as_a_walk_leaves_it_out() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        for folder in [".git", "in/deep", "out/deep"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join(".gitignore"), "out\n*.log\n").unwrap();
        std::fs::write(root.join("in/.gitignore"), "!b.log\ndeep/c\n").unwrap();
        let files = [
            "a",
            "b.log",
            ".d",
            "in/a",
            "in/a.log",
            "in/b.log",
            "in/deep/a",
            "in/deep/b.log",
            "in/deep/c",
            "out/a",
            "out/deep/a",
        ];
        for file in files {
            std::fs::write(root.join(file), "").unwrap();
        }
        for hidden in [true, false] {
            let mut walk = WalkBuilder::new(root);
            walk.hidden(hidden).git_global(false);
            let found = walk.own();
            let mut matcher = walk.matcher(root).unwrap();
            for file in files {
                let is_found = found.iter().any(|entry| entry.path() == root.join(file));
                let is_left_out = walk.leaves_out(root, Path::new(file), false);
                assert_eq!(is_left_out, !is_found, "{file}, hidden: {hidden}");
                let is_left_out = matcher.leaves_out(Path::new(file), false);
                assert_eq!(is_left_out, !is_found, "{file}, hidden: {hidden}");
            }
        }
    }

    #[test]
    fn a_matcher_reads_every_list_once() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("in/deep")).unwrap();
        std::fs::create_dir(root.join(".git")).unwrap();
        let lists = [root.join(".gitignore"), root.join("in/.gitignore")];
        for (list, text) in lists.iter().zip(["*.log\n", "deep\n"]) {
            std::fs::write(list, text).unwrap();
        }
        let mut walk = WalkBuilder::new(root);
        let mut matcher = walk.git_global(false).matcher(root).unwrap();
        let mut answers = || {
            ["in/a", "in/a.log", "in/deep/a"].map(|file| matcher.leaves_out(Path::new(file), false))
        };
        assert_eq!(answers(), [false, true, true]);
        for list in lists {
            std::fs::remove_file(list).unwrap();
        }
        assert_eq!(answers(), [false, true, true]);
    }
}
