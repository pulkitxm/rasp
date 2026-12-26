use std::io;
use std::path::{Component, Path};

use rasp_write::{name, once_a_file_is_free};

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
        drop(once_a_file_is_free(|| {
            found = (Vec::new(), Vec::new());
            for entry in self.build() {
                match entry {
                    Ok(entry) => found.0.push(entry),
                    Err(error) => found.1.push(error),
                }
            }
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
        if !start.is_dir() {
            return false;
        }
        let mut ignore = self.build_ignore().add_parents(start).0.add_child(start).0;
        let mut path = start.to_path_buf();
        let mut parts = inside.components().peekable();
        while let Some(Component::Normal(part)) = parts.next() {
            path.push(part);
            let is_last = parts.peek().is_none();
            if ignore.leaves_out(&path, is_dir || !is_last) {
                return true;
            }
            if !is_last {
                ignore = ignore.add_child(&path).0;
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
            for file in files {
                let is_found = found.iter().any(|entry| entry.path() == root.join(file));
                let is_left_out = walk.leaves_out(root, Path::new(file), false);
                assert_eq!(is_left_out, !is_found, "{file}, hidden: {hidden}");
            }
        }
    }
}
