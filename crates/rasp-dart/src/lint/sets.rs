use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use serde_yaml_ng::{Mapping, Value};

use crate::constraint::{Constraint, PackageVersion};

pub(crate) type Published = (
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
    packages: HashMap<String, Vec<Published>>,
    files: Vec<Content>,
}

static DATA: LazyLock<Data> =
    LazyLock::new(|| serde_json::from_str(include_str!("sets.json")).unwrap_or_default());

#[derive(Clone, Copy, Debug)]
pub(crate) struct Release {
    all: &'static [Published],
    index: usize,
}

pub(crate) type SetKey = (*const Published, usize, usize);

#[derive(Clone, Copy, Debug)]
pub(crate) struct LintSet {
    release: Release,
    content: usize,
}

pub(crate) fn is_known(package: &str) -> bool {
    DATA.packages.contains_key(package)
}

pub(crate) fn has(package: &str, file: &str) -> bool {
    let releases = DATA.packages.get(package).into_iter().flatten();
    releases
        .into_iter()
        .any(|(_, _, changed)| matches!(changed.get(file), Some(Some(_))))
}

pub(crate) fn can_need(package: &str, other: &str) -> bool {
    let releases = DATA.packages.get(package);
    releases
        .into_iter()
        .flatten()
        .any(|(_, needs, _)| needs.contains_key(other))
}

pub(crate) fn kinds(package: &str, is_allowed: impl Fn(Release) -> bool) -> Vec<Vec<Release>> {
    let all = DATA.packages.get(package).map_or(&[][..], Vec::as_slice);
    let mut files = BTreeMap::new();
    let mut known = HashMap::new();
    let mut kinds: Vec<Vec<Release>> = Vec::new();
    let mut contents = Vec::new();
    for (_, needs, changed) in all {
        files.extend(changed);
        let needs: BTreeMap<_, _> = needs.iter().collect();
        contents.push((files.clone(), needs));
    }
    for (index, content) in contents.iter().enumerate().rev() {
        let release = Release { all, index };
        if !is_allowed(release) {
            continue;
        }
        let kind = *known.entry(content).or_insert(kinds.len());
        match kinds.get_mut(kind) {
            Some(releases) => releases.push(release),
            None => kinds.push(vec![release]),
        }
    }
    kinds
}

pub(crate) fn reach(package: &str) -> (HashSet<&'static str>, bool) {
    let mut rules = HashSet::new();
    let mut has_style = false;
    let releases = DATA.packages.get(package).into_iter().flatten();
    let contents = releases.flat_map(|(_, _, files)| files.values().flatten());
    for &content in contents.collect::<HashSet<_>>() {
        let mut next = DATA.files.get(content);
        while let Some(content) = next {
            has_style |= content.rest.contains_key("formatter");
            rules.extend(content.entries.split_whitespace().map(|entry| {
                let name = entry.trim_start_matches(['-', '!']);
                name.split_once('=').map_or(name, |(name, _)| name)
            }));
            next = content.base.and_then(|base| DATA.files.get(base));
        }
    }
    (rules, has_style)
}

impl Release {
    pub(crate) fn is_allowed(self, constraint: &Constraint) -> bool {
        PackageVersion::parse(&self.all[self.index].0)
            .is_some_and(|version| constraint.allows(&version))
    }

    pub(crate) fn needs(self, package: &str) -> Option<Constraint> {
        Constraint::parse(self.all[self.index].1.get(package)?)
    }

    pub(crate) fn file(self, file: &str) -> Option<LintSet> {
        let content = self.all[..=self.index]
            .iter()
            .rev()
            .find_map(|(_, _, changed)| changed.get(file))?;
        content.map(|content| LintSet {
            release: self,
            content,
        })
    }
}

impl LintSet {
    pub(crate) fn beside(self, file: &str) -> Option<Self> {
        self.release.file(file)
    }

    pub(crate) fn is_from(self, package: &str) -> bool {
        DATA.packages
            .get(package)
            .is_some_and(|releases| std::ptr::eq(releases.as_slice(), self.release.all))
    }

    fn rest(self) -> Option<&'static Mapping> {
        DATA.files.get(self.content).map(|content| &content.rest)
    }

    pub(crate) fn key(self) -> SetKey {
        (self.release.all.as_ptr(), self.release.index, self.content)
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

    fn package_file(uri: &str) -> Option<(&str, &str)> {
        uri.strip_prefix("package:")?.split_once('/')
    }

    #[test]
    fn every_include_of_a_set_is_known() {
        assert_eq!(DATA.packages.len(), 13);
        let mut broken = BTreeSet::new();
        for (package, releases) in &DATA.packages {
            let files: HashSet<&String> = releases
                .iter()
                .flat_map(|(_, _, files)| files.keys())
                .collect();
            let all = kinds(package, |_| true).into_iter().flatten();
            for set in
                all.flat_map(|release| files.iter().filter_map(move |file| release.file(file)))
            {
                let includes = set.rest().and_then(|rest| rest.get("include"));
                let includes = includes.and_then(Value::as_sequence).into_iter().flatten();
                let includes = includes.filter_map(Value::as_str).filter_map(package_file);
                for (name, file) in includes {
                    let is_found = if set.is_from(name) {
                        set.beside(file).is_some()
                    } else {
                        let needed = set.release.needs(name).unwrap_or_default();
                        kinds(name, |release| release.is_allowed(&needed))
                            .iter()
                            .flatten()
                            .any(|release| release.file(file).is_some())
                    };
                    if !is_found {
                        let version = &set.release.all[set.release.index].0;
                        _ = broken.insert(format!("{package} {version}"));
                    }
                }
            }
        }
        assert_eq!(Vec::from_iter(broken), ["lint 0.1.0", "lint 0.1.1"]);
    }
}
