use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use serde_yaml_ng::{Mapping, Value};

use crate::constraint::{Constraint, PackageVersion};

type Release = (
    String,
    HashMap<String, String>,
    HashMap<String, Option<usize>>,
);

#[derive(Default, serde::Deserialize)]
struct Content {
    base: Option<usize>,
    #[serde(default)]
    entries: String,
    #[serde(default)]
    rest: Mapping,
}

#[derive(Default, serde::Deserialize)]
struct Data {
    #[cfg(test)]
    rules: Vec<String>,
    packages: HashMap<String, Vec<Release>>,
    files: Vec<Content>,
}

static DATA: LazyLock<Data> =
    LazyLock::new(|| serde_json::from_str(include_str!("sets.json")).unwrap_or_default());

#[derive(Clone, Copy, Debug)]
pub(crate) struct LintSet {
    releases: &'static [Release],
    release: usize,
    content: usize,
}

fn package_file(uri: &str) -> Option<(&str, &str)> {
    uri.strip_prefix("package:")?.split_once('/')
}

pub(crate) fn find(package: &str, file: &str, constraint: &Constraint) -> Vec<LintSet> {
    let Some(releases) = DATA.packages.get(package) else {
        return Vec::new();
    };
    let mut known = HashSet::new();
    (0..releases.len())
        .rev()
        .filter(|&index| {
            PackageVersion::parse(&releases[index].0)
                .is_some_and(|version| constraint.allows(&version))
        })
        .filter_map(|release| LintSet::new(releases, release, file))
        .filter(|set| known.insert(set.identity(package)))
        .collect()
}

impl LintSet {
    fn new(releases: &'static [Release], release: usize, file: &str) -> Option<Self> {
        let content = releases[..=release]
            .iter()
            .rev()
            .find_map(|(_, _, changed)| changed.get(file))?;
        content.map(|content| Self {
            releases,
            release,
            content,
        })
    }

    pub(crate) fn beside(self, file: &str) -> Option<Self> {
        Self::new(self.releases, self.release, file)
    }

    pub(crate) fn is_from(self, package: &str) -> bool {
        DATA.packages
            .get(package)
            .is_some_and(|releases| std::ptr::eq(releases.as_slice(), self.releases))
    }

    pub(crate) fn needs(self, package: &str) -> Option<Constraint> {
        Constraint::parse(self.releases[self.release].1.get(package)?)
    }

    fn rest(self) -> Option<&'static Mapping> {
        DATA.files.get(self.content).map(|content| &content.rest)
    }

    fn includes(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.rest()
            .and_then(|rest| rest.get("include"))
            .and_then(Value::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(package_file)
    }

    fn identity(self, package: &str) -> Vec<String> {
        let mut identity = Vec::new();
        let mut open = vec![self];
        while let Some(set) = open.pop() {
            let content = set.content.to_string();
            if identity.contains(&content) {
                continue;
            }
            identity.push(content);
            for (name, file) in set.includes() {
                if name == package {
                    open.extend(set.beside(file));
                } else {
                    identity.extend(set.releases[set.release].1.get(name).cloned());
                }
            }
        }
        identity
    }

    pub(crate) fn options(self) -> Mapping {
        let mut chain = Vec::new();
        let mut next = DATA.files.get(self.content);
        let mut options = self.rest().cloned().unwrap_or_default();
        while let Some(content) = next {
            chain.push(content.entries.as_str());
            next = content.base.and_then(|base| DATA.files.get(base));
        }
        let mut entries = BTreeMap::new();
        for entry in chain.iter().rev().flat_map(|text| text.split_whitespace()) {
            if let Some(name) = entry.strip_prefix('-') {
                _ = entries.remove(name);
            } else {
                let (name, value) = entry.split_once('=').unwrap_or((entry, ""));
                _ = entries.insert(name, value);
            }
        }
        let is_list = entries
            .iter()
            .all(|(name, value)| name.starts_with('!') || value.is_empty());
        let mut names = Vec::new();
        let mut rules = Mapping::new();
        let mut errors = Mapping::new();
        for (name, value) in entries {
            let setting = match value {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => Value::from(value),
            };
            if let Some(name) = name.strip_prefix('!') {
                _ = errors.insert(name.into(), setting);
            } else if is_list {
                names.push(Value::from(name));
            } else {
                _ = rules.insert(name.into(), setting);
            }
        }
        let rules = if is_list { names.into() } else { rules.into() };
        _ = options.insert(
            "linter".into(),
            Mapping::from_iter([("rules".into(), rules)]).into(),
        );
        if !errors.is_empty()
            && let Value::Mapping(analyzer) = options
                .entry("analyzer".into())
                .or_insert_with(|| Mapping::new().into())
        {
            _ = analyzer.insert("errors".into(), errors.into());
        }
        options
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_lists_hold_every_rule_of_rasp() {
        assert_eq!(super::DATA.rules, crate::lint::RULES);
    }

    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_include_of_a_set_is_known() {
        assert_eq!(DATA.packages.len(), 13);
        let any = Constraint::default();
        let mut broken = BTreeSet::new();
        for (package, releases) in &DATA.packages {
            let files: HashSet<&String> = releases
                .iter()
                .flat_map(|(_, _, files)| files.keys())
                .collect();
            for set in files.iter().flat_map(|file| find(package, file, &any)) {
                for (name, file) in set.includes() {
                    let is_found = if set.is_from(name) {
                        set.beside(file).is_some()
                    } else {
                        !find(name, file, &set.needs(name).unwrap_or_default()).is_empty()
                    };
                    if !is_found {
                        let version = &set.releases[set.release].0;
                        _ = broken.insert(format!("{package} {version}"));
                    }
                }
            }
        }
        assert_eq!(broken, BTreeSet::from(["lint 0.1.1".to_owned()]));
    }
}
