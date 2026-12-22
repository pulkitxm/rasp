use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

pub const ENGINE_LIMIT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crash {
    pub engine: String,
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub engine: &'static str,
    pub path: PathBuf,
    pub optional: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earlier {
    pub crashes: Vec<Crash>,
    pub kept: Vec<(String, PathBuf, String)>,
}

#[derive(Debug, Default)]
struct Known {
    crashes: Vec<Crash>,
    stopped: Vec<String>,
    kept: BTreeMap<(String, PathBuf), String>,
}

static KNOWN: OnceLock<Known> = OnceLock::new();
static TOLD: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
static KEPT: Mutex<Vec<(&'static str, PathBuf, String)>> = Mutex::new(Vec::new());

thread_local! {
    static WORK: RefCell<Vec<Work>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug)]
#[must_use = "the file is only named while this is alive"]
pub struct Working(());

impl Drop for Working {
    fn drop(&mut self) {
        drop(WORK.try_with(|work| {
            if let Ok(mut work) = work.try_borrow_mut() {
                drop(work.pop());
            }
        }));
    }
}

fn start(engine: &'static str, path: &Path, optional: bool) -> Working {
    drop(WORK.try_with(|work| {
        if let Ok(mut work) = work.try_borrow_mut() {
            work.push(Work {
                engine,
                path: path.to_path_buf(),
                optional,
            });
        }
    }));
    Working(())
}

pub fn working(engine: &'static str, path: &Path) -> Working {
    start(engine, path, true)
}

pub fn reading(engine: &'static str, path: &Path) -> Working {
    start(engine, path, false)
}

#[must_use]
pub fn current() -> Option<Work> {
    WORK.try_with(|work| work.try_borrow().ok()?.last().cloned())
        .ok()
        .flatten()
}

pub fn recall(earlier: Earlier) {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for crash in &earlier.crashes {
        *counts.entry(&crash.engine).or_default() += 1;
    }
    let stopped = counts
        .into_iter()
        .filter(|(_, count)| *count >= ENGINE_LIMIT)
        .map(|(engine, _)| engine.to_owned())
        .collect();
    drop(KNOWN.set(Known {
        crashes: earlier.crashes,
        stopped,
        kept: earlier
            .kept
            .into_iter()
            .map(|(what, path, value)| ((what, path), value))
            .collect(),
    }));
}

#[must_use]
pub fn crashes() -> &'static [Crash] {
    KNOWN.get().map_or(&[], |known| &known.crashes)
}

#[must_use]
pub fn stopped() -> &'static [String] {
    KNOWN.get().map_or(&[], |known| &known.stopped)
}

#[must_use]
pub fn left_out(engine: &str, path: &Path) -> Option<String> {
    let known = KNOWN.get()?;
    if let Some(crash) = known
        .crashes
        .iter()
        .find(|crash| crash.engine == engine && crash.path == path)
    {
        return Some(format!("{engine} crashed: {}", crash.reason));
    }
    known
        .stopped
        .iter()
        .any(|stopped| stopped == engine)
        .then(|| format!("{engine} crashed on {ENGINE_LIMIT} other files, so it was stopped"))
}

pub fn tell(engine: &str, path: &Path) {
    TOLD.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((engine.to_owned(), path.to_path_buf()));
}

#[must_use]
pub fn untold() -> Vec<&'static Crash> {
    let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    crashes()
        .iter()
        .filter(|crash| {
            !told
                .iter()
                .any(|(engine, path)| *engine == crash.engine && *path == crash.path)
        })
        .collect()
}

pub fn keep(what: &'static str, path: &Path, value: String) {
    KEPT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((what, path.to_path_buf(), value));
}

#[must_use]
pub fn kept(what: &str, path: &Path) -> Option<&'static str> {
    let known = KNOWN.get().filter(|known| !known.kept.is_empty())?;
    known
        .kept
        .get(&(what.to_owned(), path.to_path_buf()))
        .map(String::as_str)
}

#[must_use]
pub fn all_kept() -> Vec<(String, PathBuf, String)> {
    let mut all = KNOWN
        .get()
        .map(|known| known.kept.clone())
        .unwrap_or_default();
    for (what, path, value) in KEPT.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        drop(all.insert(((*what).to_owned(), path.clone()), value.clone()));
    }
    all.into_iter()
        .map(|((what, path), value)| (what, path, value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_innermost_work_is_the_current_one() {
        assert_eq!(current(), None);
        let outer = working("fmt", Path::new("a.md"));
        {
            let _inner = reading("ruff", Path::new("b.py"));
            let work = current().unwrap();
            assert_eq!((work.engine, work.optional), ("ruff", false));
        }
        assert_eq!(current().unwrap().path, Path::new("a.md"));
        drop(outer);
        assert_eq!(current(), None);
    }

    #[test]
    fn a_crash_leaves_out_one_file_and_ten_stop_the_engine() {
        let crash = |engine: &str, path: String| Crash {
            engine: engine.to_owned(),
            path: path.into(),
            reason: "boom".to_owned(),
        };
        let mut crashes: Vec<Crash> = (0..ENGINE_LIMIT)
            .map(|n| crash("ruff", format!("{n}.py")))
            .collect();
        crashes.push(crash("sqruff", "a.sql".to_owned()));
        keep("fmt", Path::new("new"), "3".to_owned());
        recall(Earlier {
            crashes,
            kept: vec![("fmt".to_owned(), "old".into(), "2".to_owned())],
        });
        assert_eq!(
            left_out("sqruff", Path::new("a.sql")).unwrap(),
            "sqruff crashed: boom"
        );
        assert_eq!(left_out("sqruff", Path::new("b.sql")), None);
        assert_eq!(left_out("fmt", Path::new("a.sql")), None);
        assert!(left_out("ruff", Path::new("other.py")).is_some());
        assert_eq!(stopped(), ["ruff"]);
        assert_eq!(kept("fmt", Path::new("old")), Some("2"));
        assert_eq!(kept("spell", Path::new("old")), None);
        assert_eq!(all_kept().len(), 2);
    }
}
