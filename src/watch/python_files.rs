use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use super::depends;
use super::tree::{Delta, shapes_the_walk};
use crate::python;

const CONFIGS: [&str; 3] = ["pyproject.toml", "ruff.toml", ".ruff.toml"];

const SELECTS: [&str; 3] = ["include", "extend-include", "extend"];

#[derive(Debug, Default)]
pub(super) struct PythonFiles {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    generation: u64,
    needed: bool,
    selected: Option<BTreeSet<PathBuf>>,
    asked: Option<SystemTime>,
}

#[derive(Debug)]
pub(super) enum Selection {
    All,
    Unknown(u64),
    Only(BTreeSet<PathBuf>, Option<SystemTime>),
}

fn is_config(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| CONFIGS.iter().any(|config| name == *config))
}

fn may_be_extended(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "toml")
}

fn may_select(config: &Path) -> bool {
    let Ok(text) = rasp_write::read_to_string(config) else {
        return false;
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return true;
    };
    let settings = if config.ends_with("pyproject.toml") {
        table.get("tool").and_then(|tool| tool.get("ruff"))
    } else {
        return SELECTS.iter().any(|key| table.contains_key(*key));
    };
    settings.is_some_and(|ruff| SELECTS.iter().any(|key| ruff.get(key).is_some()))
}

impl PythonFiles {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn follow<'a>(
        &self,
        root: &Path,
        delta: &Delta,
        mut files: impl Iterator<Item = &'a PathBuf>,
    ) {
        if !cfg!(feature = "python") {
            return;
        }
        let configured = delta
            .every()
            .any(|path| depends::is_config(path) || shapes_the_walk(path) || may_be_extended(path));
        let moved = delta
            .created
            .iter()
            .chain(&delta.removed)
            .chain(&delta.unseen)
            .any(|path| python::is_python(path));
        if !configured && !moved {
            return;
        }
        let needed = configured.then(|| {
            files.any(|path| is_config(path) && (path.parent() != Some(root) || may_select(path)))
        });
        let mut state = self.state();
        state.generation += 1;
        state.selected = None;
        state.needed = needed.unwrap_or(state.needed);
    }

    pub(super) fn selection(&self) -> Selection {
        let state = self.state();
        if !state.needed {
            return Selection::All;
        }
        state
            .selected
            .clone()
            .map_or(Selection::Unknown(state.generation), |selected| {
                Selection::Only(selected, state.asked)
            })
    }

    pub(super) fn ask_again(&self) -> Selection {
        let mut state = self.state();
        state.selected = None;
        state.generation += 1;
        Selection::Unknown(state.generation)
    }

    pub(super) fn learn(&self, generation: u64, selected: &BTreeSet<PathBuf>, asked: SystemTime) {
        let mut state = self.state();
        if state.generation == generation {
            state.selected = Some(selected.clone());
            state.asked = Some(asked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> BTreeSet<PathBuf> {
        names
            .iter()
            .map(|name| Path::new("/r").join(name))
            .collect()
    }

    #[test]
    fn only_settings_of_ruff_select_files() {
        let folder = tempfile::tempdir().unwrap();
        for (name, text, selects) in [
            (
                "pyproject.toml",
                "[tool.setuptools.packages.find]\ninclude = [\"a*\"]\n",
                false,
            ),
            ("pyproject.toml", "[tool.ruff]\ninclude = [\"a*\"]\n", true),
            ("pyproject.toml", "[tool.ruff]\nextend = \"b.toml\"\n", true),
            ("ruff.toml", "line-length = 80\n", false),
            ("ruff.toml", "extend-include = [\"*.pyw\"]\n", true),
            ("ruff.toml", "include = [", true),
        ] {
            let config = folder.path().join(name);
            std::fs::write(&config, text).unwrap();
            assert_eq!(may_select(&config), selects, "{text}");
        }
    }

    #[test]
    #[cfg(feature = "python")]
    fn the_selection_is_asked_for_again_when_it_may_have_changed() {
        let python = PythonFiles::default();
        let root = Path::new("/r");
        let files = paths(&["ruff.toml", "in/ruff.toml", "a.py"]);
        assert!(matches!(python.selection(), Selection::All));
        let created = Delta {
            created: files.clone(),
            ..Delta::default()
        };
        python.follow(root, &created, files.iter());
        let Selection::Unknown(first) = python.selection() else {
            panic!("a nested config needs a selection");
        };
        python.learn(first, &paths(&["a.py"]), SystemTime::now());
        let edited = Delta {
            changed: paths(&["a.py"]),
            ..Delta::default()
        };
        python.follow(root, &edited, files.iter());
        assert!(matches!(python.selection(), Selection::Only(..)));
        let added = Delta {
            created: paths(&["b.py"]),
            ..Delta::default()
        };
        python.follow(root, &added, files.iter());
        assert!(matches!(python.selection(), Selection::Unknown(_)));
        python.learn(first, &paths(&["a.py"]), SystemTime::now());
        assert!(matches!(python.selection(), Selection::Unknown(_)));
        let Selection::Unknown(second) = python.selection() else {
            panic!("a new file needs a selection");
        };
        python.learn(second, &paths(&["a.py"]), SystemTime::now());
        let extended = Delta {
            changed: paths(&["base.toml"]),
            ..Delta::default()
        };
        python.follow(root, &extended, files.iter());
        assert!(matches!(python.selection(), Selection::Unknown(_)));
    }
}
