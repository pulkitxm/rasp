use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::config::Tree;
use crate::engine;

const SHOWN: usize = 3;
const LOOKED_AT: usize = 5_000;
const EXCLUDE: &str = "`files.exclude`";
pub(crate) const RUFF: &str = "the settings of ruff";
pub(crate) const OXLINT: &str = "the settings of oxlint";

static NOTHING: Mutex<Option<Nothing>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    IgnoreFile(String),
    Config(Option<String>),
    Settings(&'static str),
}

impl Cause {
    fn shown(&self) -> String {
        match self {
            Self::IgnoreFile(file) => file.clone(),
            Self::Config(Some(file)) => format!("{EXCLUDE} in {file}"),
            Self::Config(None) => EXCLUDE.to_owned(),
            Self::Settings(tool) => (*tool).to_owned(),
        }
    }

    fn file(&self) -> Option<&str> {
        match self {
            Self::IgnoreFile(file) | Self::Config(Some(file)) => Some(file),
            Self::Config(None) | Self::Settings(_) => None,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Nothing {
    left_out_by: Vec<String>,
    message: String,
}

impl Nothing {
    fn new(causes: &BTreeSet<Cause>) -> Self {
        let named: Vec<String> = causes.iter().map(Cause::shown).collect();
        let shown = named.get(..named.len().min(SHOWN)).unwrap_or(&named);
        let message = match (shown, named.len().saturating_sub(SHOWN)) {
            ([], _) => "no file was checked".to_owned(),
            (shown, 0) => {
                let (last, before) = shown.split_last().unwrap_or((&named[0], &[]));
                let before = before.join(", ");
                let and = if before.is_empty() { "" } else { " and " };
                format!("no file was checked: left out by {before}{and}{last}")
            }
            (shown, more) => format!(
                "no file was checked: left out by {} and {more} more",
                shown.join(", ")
            ),
        };
        Self {
            left_out_by: causes
                .iter()
                .filter_map(|cause| cause.file().map(str::to_owned))
                .collect(),
            message,
        }
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

pub(crate) struct Place<'a> {
    pub(crate) root: &'a Path,
    pub(crate) tree: &'a Tree,
    pub(crate) config: Option<&'a Path>,
    pub(crate) paths: &'a [PathBuf],
    pub(crate) only: Option<&'a HashSet<PathBuf>>,
}

pub(crate) struct Reader<'a> {
    pub(crate) follows_rasp: bool,
    pub(crate) wants: &'a (dyn Fn(&Path) -> bool + Sync),
    pub(crate) listed: &'a (dyn Fn(&Path, bool) -> Option<PathBuf> + Sync),
    pub(crate) passed_over: &'a (dyn Fn(&Path) -> Option<&'static str> + Sync),
}

pub(crate) fn nothing() -> Option<Nothing> {
    NOTHING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub(super) fn start_afresh() {
    *NOTHING.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(crate) fn note(place: &Place<'_>, readers: &[Reader<'_>]) {
    let mut causes = BTreeSet::new();
    for reader in readers {
        causes.append(&mut place.causes(reader));
    }
    *NOTHING.lock().unwrap_or_else(PoisonError::into_inner) = Some(Nothing::new(&causes));
}

impl Place<'_> {
    fn causes(&self, reader: &Reader<'_>) -> BTreeSet<Cause> {
        let within: Vec<PathBuf> = self.only.into_iter().flatten().cloned().collect();
        if self.only.is_some() && within.is_empty() {
            return BTreeSet::new();
        }
        let found = Mutex::new((BTreeSet::new(), LOOKED_AT));
        let blame = |path: &Path, is_dir: bool, by: Cause| {
            let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
            let (causes, left) = &mut *found;
            if !causes.contains(&by) && self.holds_wanted(reader, path, is_dir, left) {
                _ = causes.insert(by);
            }
        };
        let file = |path: &Path| Cause::IgnoreFile(engine::relative(self.root, path));
        let ignored = |path: &Path, is_dir: bool, by: &Path| blame(path, is_dir, file(by));
        let passes_by = |folder: &Path| {
            let by = (reader.listed)(folder, true);
            if let Some(by) = &by {
                blame(folder, true, file(by));
            }
            by.is_some()
        };
        let whole = [self.root.to_path_buf()];
        let starts = if self.paths.is_empty() {
            &whole
        } else {
            self.paths
        };
        let kept = engine::walk_again(
            starts,
            &within,
            reader.follows_rasp,
            self.vendored(),
            &passes_by,
            &ignored,
        );
        for path in kept.iter().filter(|path| (reader.wants)(path)) {
            if let Some(by) = self.excluded(reader, path) {
                blame(path, false, by);
            } else if let Some(by) = (reader.listed)(path, false) {
                blame(path, false, file(&by));
            } else if let Some(tool) = (reader.passed_over)(path) {
                blame(path, false, Cause::Settings(tool));
            }
        }
        let (causes, _) = found.into_inner().unwrap_or_else(PoisonError::into_inner);
        causes
    }

    fn vendored(&self) -> bool {
        self.tree
            .home(self.root)
            .is_ok_and(|home| home.config.files.vendored)
    }

    fn excluded(&self, reader: &Reader<'_>, path: &Path) -> Option<Cause> {
        if !reader.follows_rasp {
            return None;
        }
        let home = self.tree.home(path.parent().unwrap_or(self.root)).ok()?;
        home.excludes(path).then(|| {
            let file = home.excluding_file(path).or(self.config);
            Cause::Config(file.map(|file| engine::relative(self.root, file)))
        })
    }

    fn holds_wanted(
        &self,
        reader: &Reader<'_>,
        path: &Path,
        is_dir: bool,
        left: &mut usize,
    ) -> bool {
        if !is_dir {
            return (reader.wants)(path);
        }
        let mut folders = vec![path.to_path_buf()];
        while let Some(folder) = folders.pop() {
            if folder.file_name().is_some_and(|name| name == ".git")
                || engine::is_pruned_dir(self.root, &folder, self.vendored())
            {
                continue;
            }
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                if *left == 0 {
                    return true;
                }
                *left -= 1;
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                    Ok(kind) if engine::is_regular_file(kind) && (reader.wants)(&entry.path()) => {
                        return true;
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Cause, Nothing, RUFF};

    fn said(causes: &[Cause]) -> (String, Vec<String>) {
        let nothing = Nothing::new(&causes.iter().cloned().collect::<BTreeSet<_>>());
        (nothing.message, nothing.left_out_by)
    }

    #[test]
    fn the_line_names_up_to_three_causes_and_counts_the_rest() {
        let file = |name: &str| Cause::IgnoreFile(name.to_owned());
        let config = Cause::Config(Some("rasp.toml".to_owned()));
        assert_eq!(said(&[]), ("no file was checked".to_owned(), Vec::new()));
        assert_eq!(
            said(&[file(".gitignore")]),
            (
                "no file was checked: left out by .gitignore".to_owned(),
                vec![".gitignore".to_owned()]
            )
        );
        assert_eq!(
            said(&[config.clone(), file("a/.gitignore"), Cause::Settings(RUFF)]),
            (
                "no file was checked: left out by a/.gitignore, `files.exclude` in rasp.toml and the settings of ruff"
                    .to_owned(),
                vec!["a/.gitignore".to_owned(), "rasp.toml".to_owned()]
            )
        );
        let many = [file("a"), file("b"), file("c"), file("d"), config];
        assert_eq!(
            said(&many).0,
            "no file was checked: left out by a, b, c and 2 more"
        );
        assert_eq!(said(&many).1, ["a", "b", "c", "d", "rasp.toml"]);
    }
}
