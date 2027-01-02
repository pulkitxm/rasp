use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use anyhow::Result;
use globset::GlobSet;

use crate::config::{Home, RuleSetting, Tree};
use crate::diagnostic::Severity;
use crate::{oxlint, python};

pub(crate) const OF_A_PACK: &str = "RASP_RULES_OF_A_PACK";

const SCRIPTS: &str = "oxlint/";
const PYTHON: &str = "ruff/";

type Levels = BTreeMap<String, Severity>;

#[derive(Debug, Default)]
pub(crate) struct Set {
    levels: Levels,
    scripts: OnceLock<Option<oxlint::Chosen>>,
    python: OnceLock<Option<python::Chosen>>,
}

impl Set {
    fn new(levels: Levels) -> Self {
        Self {
            levels,
            ..Self::default()
        }
    }

    fn of_engine(&self, family: &str) -> Vec<(&str, Severity)> {
        self.levels
            .iter()
            .filter_map(|(id, level)| Some((id.strip_prefix(family)?, *level)))
            .collect()
    }

    pub(crate) fn scripts(&self) -> Option<oxlint::Chosen> {
        let chosen = || {
            let levels = self.of_engine(SCRIPTS);
            (!levels.is_empty()).then(|| oxlint::chosen(&levels))?
        };
        self.scripts.get_or_init(chosen).clone()
    }

    pub(crate) fn python(&self) -> Option<python::Chosen> {
        let chosen = || {
            let levels = self.of_engine(PYTHON);
            (!levels.is_empty()).then(|| python::chosen(&levels))?
        };
        self.python.get_or_init(chosen).clone()
    }
}

#[derive(Debug)]
struct OfHome {
    home: Arc<Home>,
    everywhere: Arc<Set>,
    in_places: Vec<(GlobSet, Levels)>,
    known: Mutex<BTreeMap<Vec<usize>, Arc<Set>>>,
}

impl OfHome {
    fn new(home: Arc<Home>, asked: &Asked) -> Result<Self> {
        let config = &home.config;
        let mut in_places = Vec::new();
        for place in &config.overrides {
            let levels = asked.levels(&place.rules);
            if !levels.is_empty() {
                in_places.push((crate::config::globset(&place.files)?, levels));
            }
        }
        Ok(Self {
            everywhere: Arc::new(Set::new(asked.levels(&config.rules))),
            in_places,
            known: Mutex::default(),
            home,
        })
    }

    fn of(&self, file: &Path) -> Option<Arc<Set>> {
        if self.in_places.is_empty() {
            return (!self.everywhere.levels.is_empty()).then(|| Arc::clone(&self.everywhere));
        }
        let rel = self.home.rel(file);
        let places = self.in_places.iter().enumerate();
        let matched: Vec<usize> = places
            .filter(|(_, (files, _))| files.is_match(&rel))
            .map(|(at, _)| at)
            .collect();
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let set = Arc::clone(known.entry(matched).or_insert_with_key(|matched| {
            let mut levels = self.everywhere.levels.clone();
            for (_, more) in matched.iter().filter_map(|at| self.in_places.get(*at)) {
                levels.extend(more.iter().map(|(id, level)| (id.clone(), *level)));
            }
            Arc::new(Set::new(levels))
        }));
        drop(known);
        (!set.levels.is_empty()).then_some(set)
    }
}

#[derive(Debug, Default)]
struct Asked {
    denies_warnings: bool,
    scripts: Vec<String>,
    python: Vec<String>,
    only_scripts: bool,
    only_python: bool,
}

impl Asked {
    fn of(args: &[OsString]) -> Self {
        let mut asked = Self::default();
        let mut args = args
            .iter()
            .take_while(|arg| *arg != "--")
            .filter_map(|arg| arg.to_str());
        while let Some(arg) = args.next() {
            let (flag, value) = match arg.split_once('=') {
                Some((flag, value)) => (flag, Some(value)),
                None => (arg, None),
            };
            let is_short = |short: &str| arg.starts_with(short) && !arg.starts_with("--");
            let glued = ["-A", "-W", "-D"].into_iter().find(|short| is_short(short));
            let flag = glued.unwrap_or(flag);
            let value = glued
                .and_then(|short| arg.strip_prefix(short))
                .map(|value| value.trim_start_matches('='))
                .filter(|value| !value.is_empty())
                .or(value);
            match flag {
                "-A" | "--allow" | "-W" | "--warn" | "-D" | "--deny" => {
                    let Some(named) = value.or_else(|| args.next()) else {
                        break;
                    };
                    asked.only_scripts |= named == "all" && matches!(flag, "-A" | "--allow");
                    asked.scripts.extend(oxlint::printed(named));
                }
                "--select" | "--extend-select" | "--ignore" | "--extend-ignore" => {
                    let Some(named) = value.or_else(|| args.next()) else {
                        break;
                    };
                    asked.only_python |= flag == "--select";
                    let named = named.split(',').map(|code| code.trim().to_owned());
                    asked.python.extend(named);
                }
                "--deny-warnings" => asked.denies_warnings = true,
                _ => {}
            }
        }
        asked
    }

    fn leaves(&self, id: &str, level: Severity) -> bool {
        let is_on = level != Severity::Off;
        if let Some(rule) = id.strip_prefix(SCRIPTS) {
            let is_named = self.scripts.iter().any(|name| name == rule);
            return !(is_named || self.only_scripts && is_on);
        }
        let Some(code) = id.strip_prefix(PYTHON) else {
            return false;
        };
        let covers = |named: &String| named == "ALL" || code.starts_with(named.as_str());
        !(self.python.iter().any(covers) || self.only_python && is_on)
    }

    fn levels(&self, rules: &BTreeMap<String, RuleSetting>) -> Levels {
        rules
            .iter()
            .filter_map(|(id, setting)| Some((printed(id)?, setting.level()?)))
            .filter(|(id, level)| self.leaves(id, *level))
            .collect()
    }
}

fn printed(id: &str) -> Option<String> {
    if let Some(rule) = id.strip_prefix(SCRIPTS) {
        return Some(format!("{SCRIPTS}{}", oxlint::printed(rule)?));
    }
    id.starts_with(PYTHON).then(|| id.to_owned())
}

pub(crate) fn is_rule(id: &str) -> bool {
    match id.split_once('/') {
        Some(("oxlint", rule)) => oxlint::printed(rule).is_some(),
        Some(("ruff", code)) => python::is_rule(code),
        _ => false,
    }
}

pub(crate) fn unknown(id: &str, place: &str) -> Option<String> {
    let whole = [PYTHON, SCRIPTS]
        .iter()
        .map(|family| format!("{family}{id}"))
        .find(|whole| is_rule(whole));
    if let Some(whole) = whole {
        return Some(format!(
            "unknown rule `{id}`{place} (did you mean `{whole}`?)"
        ));
    }
    let (family, _) = id.split_once('/')?;
    let (engine, table) = match family {
        "ruff" => ("ruff", "[lint.python]"),
        "oxlint" => ("oxlint", "[lint.javascript]"),
        _ => return None,
    };
    let names = match family {
        "ruff" => python::rules(),
        _ => oxlint::rules(),
    };
    let names: Vec<String> = names
        .iter()
        .map(|name| format!("{family}/{name}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let hint = super::closest(id, &names);
    Some(format!(
        "unknown rule `{id}`{place}{hint}; name one rule as `rasp lint` prints it, and set plugins and groups of {engine} in {table}"
    ))
}

#[derive(Debug)]
struct Now {
    root: PathBuf,
    cwd: PathBuf,
    tree: Arc<Tree>,
    asked: Asked,
    homes: Mutex<BTreeMap<PathBuf, Option<Arc<OfHome>>>>,
}

impl Now {
    fn of_home(&self, home: &Arc<Home>) -> Option<Arc<OfHome>> {
        let mut homes = self.homes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = homes.get(home.key()) {
            return known.clone();
        }
        let found = OfHome::new(Arc::clone(home), &self.asked)
            .ok()
            .filter(|found| !found.everywhere.levels.is_empty() || !found.in_places.is_empty())
            .map(Arc::new);
        drop(homes.insert(home.key().to_path_buf(), found.clone()));
        found
    }

    fn whole(&self, file: &Path) -> PathBuf {
        let whole = self.cwd.join(file);
        if whole.starts_with(&self.root) {
            return whole;
        }
        let real = whole.canonicalize().unwrap_or(whole);
        let inside = real.strip_prefix(dunce::simplified(&self.root));
        inside.map_or_else(|_| real.clone(), |inside| self.root.join(inside))
    }

    fn of_folder_with(&self, whole: &Path) -> Option<Arc<OfHome>> {
        self.of_home(&self.tree.home(whole.parent()?).ok()?)
    }

    fn of(&self, file: &Path) -> Option<Arc<Set>> {
        let whole = self.whole(file);
        self.of_folder_with(&whole)?.of(&whole)
    }

    fn sets(&self, files: &mut dyn Iterator<Item = &Path>) -> Vec<Arc<Set>> {
        let mut sets: Vec<Arc<Set>> = Vec::new();
        let mut last: Option<(&Path, Option<Arc<OfHome>>)> = None;
        for file in files {
            let Some(folder) = file.parent() else {
                continue;
            };
            let home = match &last {
                Some((known, home)) if *known == folder => home,
                _ => {
                    let home = self.of_folder_with(&self.whole(file));
                    &last.insert((folder, home)).1
                }
            };
            let set = home.as_ref().and_then(|home| home.of(&self.whole(file)));
            if let Some(set) = set
                && !sets.iter().any(|known| Arc::ptr_eq(known, &set))
            {
                sets.push(set);
            }
        }
        sets
    }

    fn at_root(&self) -> Option<Arc<OfHome>> {
        self.of_home(&self.tree.home(&self.root).ok()?)
    }
}

static NOW: RwLock<Option<Arc<Now>>> = RwLock::new(None);

fn now() -> Option<Arc<Now>> {
    NOW.read().unwrap_or_else(PoisonError::into_inner).clone()
}

pub(crate) fn follow(tree: &Arc<Tree>, root: &Path, cwd: &Path, args: &[OsString]) {
    if std::env::var_os(OF_A_PACK).is_some() {
        return;
    }
    let now = Now {
        root: root.to_path_buf(),
        cwd: cwd.to_path_buf(),
        tree: Arc::clone(tree),
        asked: Asked::of(args),
        homes: Mutex::default(),
    };
    *NOW.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(now));
}

pub(crate) fn of(file: &Path) -> Option<Arc<Set>> {
    now()?.of(file)
}

pub(crate) fn everywhere() -> Option<Arc<Set>> {
    Some(Arc::clone(&now()?.at_root()?.everywhere))
}

pub(crate) fn turned_on(files: &mut dyn Iterator<Item = &Path>) -> Option<Arc<Set>> {
    let sets = now()?.sets(files);
    let all = sets.iter().flat_map(|set| &set.levels);
    let on = all.filter(|(_, level)| **level != Severity::Off);
    Some(Arc::new(Set::new(
        on.map(|(id, level)| (id.clone(), *level)).collect(),
    )))
}

pub(crate) fn denies_warnings() -> bool {
    now().is_some_and(|now| now.asked.denies_warnings)
}

pub(crate) fn level(file: &Path, id: &str) -> Option<Severity> {
    of(file)?.levels.get(id).copied()
}

#[cfg(test)]
mod tests {
    use super::{Asked, Severity};

    fn asked(args: &[&str]) -> Asked {
        Asked::of(&args.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn a_rule_named_on_the_command_line_is_decided_there() {
        let python = asked(&["--select", "F,E501", "a.py"]);
        assert!(!python.leaves("ruff/F401", Severity::Off));
        assert!(python.leaves("ruff/B006", Severity::Off));
        assert!(!python.leaves("ruff/B006", Severity::Warn));
        let more = asked(&["--extend-select=B"]);
        assert!(!more.leaves("ruff/B006", Severity::Off));
        assert!(more.leaves("ruff/F401", Severity::Error));
        let after = asked(&["--", "--select", "F"]);
        assert!(after.leaves("ruff/F401", Severity::Off));
    }

    #[cfg(feature = "js")]
    #[test]
    fn a_script_rule_named_on_the_command_line_is_decided_there() {
        for args in [
            &["-D", "no-debugger"][..],
            &["-Dno-debugger"],
            &["--deny=eslint/no-debugger"],
        ] {
            let scripts = asked(args);
            assert!(!scripts.leaves("oxlint/eslint/no-debugger", Severity::Off));
            assert!(scripts.leaves("oxlint/eslint/no-var", Severity::Error));
        }
        let only = asked(&["-A", "all", "-D", "no-debugger"]);
        assert!(!only.leaves("oxlint/eslint/no-var", Severity::Error));
        assert!(only.leaves("oxlint/eslint/no-var", Severity::Off));
    }
}
