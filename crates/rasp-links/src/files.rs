use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use url::Url;

use crate::charset;
use crate::extract::Kind;
use crate::fragments::{self, Targets};
use crate::settings::Fragments;
use crate::{Seen, Why};

const README: &str = "README.md";
const AS_TEXT: &str = "plain=1";

type Known = Mutex<HashMap<PathBuf, Arc<Option<Targets>>>>;

#[derive(Debug)]
pub(crate) struct Files {
    pub(crate) endings: Vec<String>,
    pub(crate) indexes: Option<Vec<String>>,
    pub(crate) fragments: Fragments,
    pub(crate) wiki: Option<HashMap<OsString, PathBuf>>,
    known: Known,
}

pub(crate) fn names_below(folder: &Path) -> HashMap<OsString, PathBuf> {
    let mut found = HashMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in rasp_write::own_folder(&folder) {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            }
            _ = found.insert(entry.file_name(), entry.path());
        }
    }
    found
}

fn looks_at(path: PathBuf, seen: &mut BTreeSet<Seen>) -> bool {
    let is_there = path.is_file();
    _ = seen.insert(Seen {
        path,
        is_read: false,
        is_there,
    });
    is_there
}

impl Files {
    pub(crate) fn new(
        endings: Vec<String>,
        indexes: Option<Vec<String>>,
        fragments: Fragments,
        wiki: Option<HashMap<OsString, PathBuf>>,
    ) -> Self {
        Self {
            endings,
            indexes,
            fragments,
            wiki,
            known: Known::default(),
        }
    }

    pub(crate) fn check(&self, url: &Url, seen: &mut BTreeSet<Seen>) -> Result<(), Why> {
        let path = url.to_file_path().map_err(|()| Why::NoFile)?;
        let path = self.find(path, seen)?;
        if !fragments::is_asked(url, self.fragments) || url.query() == Some(AS_TEXT) {
            return Ok(());
        }
        let page = if path.is_dir() {
            path.join(README)
        } else {
            path
        };
        let is_there = page.is_file();
        _ = seen.insert(Seen {
            path: page.clone(),
            is_read: true,
            is_there,
        });
        if !is_there {
            return Err(Why::NoAnchor);
        }
        let targets = self.targets(page);
        let holds = |targets: &Targets| targets.hold(url, self.fragments);
        if targets.as_ref().as_ref().is_none_or(holds) {
            Ok(())
        } else {
            Err(Why::NoAnchor)
        }
    }

    fn targets(&self, page: PathBuf) -> Arc<Option<Targets>> {
        let known = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(targets) = known().get(&page) {
            return Arc::clone(targets);
        }
        let is_mdx = page.extension().is_some_and(|end| end == "mdx");
        let targets = rasp_write::own_file(&page).and_then(|bytes| {
            let text = charset::text(&bytes, None);
            Targets::read(Kind::of(&page), &text, is_mdx)
        });
        let targets = Arc::new(targets);
        Arc::clone(known().entry(page).or_insert(targets))
    }

    fn find(&self, path: PathBuf, seen: &mut BTreeSet<Seen>) -> Result<PathBuf, Why> {
        let found = rasp_write::metadata(&path);
        _ = seen.insert(Seen {
            path: path.clone(),
            is_read: false,
            is_there: found.is_ok(),
        });
        match found {
            Ok(found) if found.is_dir() => self.index(&path, seen),
            Ok(_) => Ok(path),
            Err(error) if rasp_write::is_absent(&error) => self
                .with_ending(&path, seen)
                .or_else(|| self.named(&path))
                .ok_or(Why::NoFile),
            Err(error) if error.kind() == ErrorKind::PermissionDenied => Err(Why::Other(
                "Cannot read the file: permission denied".to_owned(),
            )),
            Err(error) => Err(Why::Other(format!("Cannot read the file: {error}"))),
        }
    }

    fn index(&self, folder: &Path, seen: &mut BTreeSet<Seen>) -> Result<PathBuf, Why> {
        let found = match &self.indexes {
            None => Some(folder.to_owned()),
            Some(names) => names.iter().find_map(|name| {
                if name == "." {
                    return Some(folder.to_owned());
                }
                let page = folder.join(name);
                looks_at(page.clone(), seen).then_some(page)
            }),
        };
        match found {
            Some(page) if page == *folder => Ok(self.with_ending(folder, seen).unwrap_or(page)),
            Some(page) => Ok(page),
            None => Err(Why::NoIndex),
        }
    }

    fn with_ending(&self, path: &Path, seen: &mut BTreeSet<Seen>) -> Option<PathBuf> {
        self.endings.iter().find_map(|ending| {
            let page = path.with_extension(ending);
            looks_at(page.clone(), seen).then_some(page)
        })
    }

    fn named(&self, path: &Path) -> Option<PathBuf> {
        let names = self.wiki.as_ref()?;
        self.endings.iter().find_map(|ending| {
            let page = path.with_extension(ending);
            names.get(page.file_name()?).cloned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANCHORS: Fragments = Fragments {
        anchors: true,
        text: false,
    };

    struct Folder(tempfile::TempDir);

    impl Folder {
        fn with(files: &[(&str, &str)]) -> Self {
            let folder = tempfile::tempdir().unwrap();
            for (name, text) in files {
                let path = folder.path().join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            Self(folder)
        }

        fn check(&self, files: &Files, link: &str) -> String {
            let base = Url::from_directory_path(self.0.path()).unwrap();
            let url = base.join(link).unwrap();
            match files.check(&url, &mut BTreeSet::new()) {
                Ok(()) => "fine".to_owned(),
                Err(why) => why.to_string(),
            }
        }
    }

    fn files(endings: &[&str], indexes: Option<&[&str]>) -> Files {
        let owned = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        Files::new(owned(endings), indexes.map(owned), ANCHORS, None)
    }

    const FINE: &str = "fine";
    const NO_FILE: &str = "File not found. Check if file exists and path is correct";
    const NO_ANCHOR: &str = "Cannot find fragment";

    #[test]
    fn files_folders_and_anchors_are_looked_up() {
        let folder = Folder::with(&[
            ("a b.md", "# One\n"),
            ("sub/README.md", "# Two\n"),
            ("sub/x.txt", ""),
            ("empty/x.txt", ""),
        ]);
        let files = files(&[], None);
        for (link, wanted) in [
            ("a%20b.md", FINE),
            ("a%20b.md#one", FINE),
            ("a%20b.md#two", NO_ANCHOR),
            ("a%20b.md?plain=1#L3", FINE),
            ("a%20b.md/x", NO_FILE),
            ("c.md", NO_FILE),
            ("sub", FINE),
            ("sub#two", FINE),
            ("sub#one", NO_ANCHOR),
            ("empty#x", NO_ANCHOR),
            ("sub/x.txt#L3", FINE),
            ("c.md?x#y", NO_FILE),
        ] {
            assert_eq!(folder.check(&files, link), wanted, "{link}");
        }
    }

    #[test]
    fn endings_and_index_files_are_tried() {
        let folder = Folder::with(&[
            ("a.html", "<p id=x>"),
            ("guide.md", "# G\n"),
            ("guide/index.html", "<p id=i>"),
            ("bare/x", ""),
        ]);
        let with_endings = files(&["md", "html"], None);
        for (link, wanted) in [
            ("a", FINE),
            ("a#x", FINE),
            ("a#y", NO_ANCHOR),
            ("guide#g", FINE),
            ("b", NO_FILE),
        ] {
            assert_eq!(folder.check(&with_endings, link), wanted, "{link}");
        }
        let with_index = files(&[], Some(&["index.html"]));
        assert_eq!(folder.check(&with_index, "guide#i"), FINE);
        assert_eq!(
            folder.check(&with_index, "bare"),
            "Cannot find index file within directory"
        );
        assert_eq!(
            folder.check(&files(&[], Some(&["index.html", "."])), "bare"),
            FINE
        );
    }

    #[test]
    fn what_was_looked_at_is_told() {
        let folder = Folder::with(&[("a.md", "")]);
        let url = Url::from_directory_path(folder.0.path())
            .unwrap()
            .join("a#b");
        let mut seen = BTreeSet::new();
        assert!(
            files(&["md"], None)
                .check(&url.unwrap(), &mut seen)
                .is_err()
        );
        let seen: Vec<_> = seen
            .into_iter()
            .map(|seen| {
                let name = seen
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                (name, seen.is_read, seen.is_there)
            })
            .collect();
        let wanted = [
            ("a", false, false),
            ("a.md", false, true),
            ("a.md", true, true),
        ];
        assert_eq!(
            seen,
            wanted.map(|(name, read, there)| (name.to_owned(), read, there))
        );
    }
}
