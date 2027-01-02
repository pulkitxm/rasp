use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use rasp_shell_lint::{Files, Report, Settings, Unread, check};

use super::lint_cache::Dependency;

pub(super) const TOO_MANY_PATHS: &str =
    "it has more paths than rasp follows, so the rules that follow values were left out";

pub(super) struct Given<'a> {
    root: &'a Path,
    files: &'a [PathBuf],
    real: OnceLock<HashMap<PathBuf, &'a Path>>,
}

impl<'a> Given<'a> {
    pub(super) const fn new(root: &'a Path, files: &'a [PathBuf]) -> Self {
        Self {
            root,
            files,
            real: OnceLock::new(),
        }
    }

    fn find(&self, path: &Path) -> Option<&'a Path> {
        let real = self.real.get_or_init(|| {
            let files = self.files.iter();
            files
                .filter_map(|file| Some((std::fs::canonicalize(file).ok()?, file.as_path())))
                .collect()
        });
        real.get(&std::fs::canonicalize(path).ok()?).copied()
    }

    pub(super) fn check(&self, name: &str, text: &str, settings: &Settings) -> Checked {
        let read = Read {
            given: self,
            seen: Mutex::default(),
        };
        #[cfg(debug_assertions)]
        let settings = &limited(settings.clone());
        let report = check(name, text, settings, &read).map_err(|error| error.to_string());
        let seen = read
            .seen
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        Checked {
            report,
            sources: seen.into_values().flatten().collect(),
        }
    }
}

#[cfg(debug_assertions)]
fn limited(mut settings: Settings) -> Settings {
    let steps = std::env::var("RASP_MOST_SHELL_STEPS").ok();
    if let Some(steps) = steps.and_then(|steps| steps.parse().ok()) {
        settings.most_steps = steps;
    }
    settings
}

pub(super) struct Checked {
    pub(super) report: Result<Report, String>,
    pub(super) sources: Vec<Dependency>,
}

struct Read<'r, 'a> {
    given: &'r Given<'a>,
    seen: Mutex<BTreeMap<PathBuf, Vec<Dependency>>>,
}

impl Files for Read<'_, '_> {
    fn read(&self, path: &str, external: bool) -> Result<String, Unread> {
        let place = self.given.root.join(path);
        let (read, dependencies) = if place.is_file() {
            let given = self.given.find(&place);
            let mut dependencies = vec![Dependency::real(place.clone())];
            let file = given.or_else(|| external.then_some(place.as_path()));
            let read = file.ok_or(Unread::NotGiven).and_then(|file| {
                let bytes =
                    rasp_write::read(file).map_err(|error| Unread::Missing(error.to_string()))?;
                dependencies.push(Dependency::read(file.to_path_buf(), &bytes));
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            });
            (read, dependencies)
        } else {
            let reason = if place.is_dir() {
                "it is a folder"
            } else {
                "there is no such file"
            };
            let read = Err(Unread::Missing(reason.to_owned()));
            (read, vec![Dependency::real(place.clone())])
        };
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        drop(seen.insert(place, dependencies));
        read
    }
}
