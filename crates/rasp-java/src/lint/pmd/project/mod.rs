mod hiding;
mod rules;
mod table;
mod xml;

use std::collections::BTreeMap;

use super::{File, GROUPS, Violation, suppress};
use crate::lint::checkstyle::project::{Options, Pattern, pattern, unquoted};
use crate::token::SyntaxError;
use hiding::Hiding;
use rules::builder;
use table::{ENTRIES, quickstart};

const LISTED: &str = "rulesets/java/quickstart.xml";
const LISTED_OPTIONS: [(&str, &str, &str); 2] = [
    ("AssignmentInOperand", "allowWhile", "true"),
    (
        "AvoidCatchingGenericException",
        "typesThatShouldNotBeCaught",
        "java.lang.Throwable,java.lang.Error",
    ),
];

pub(super) type Check = Box<dyn Fn(&File<'_>, &mut Vec<Violation>) + Send + Sync>;
pub(super) type Build = fn(&mut Options<'_>) -> Check;

#[derive(Debug)]
struct Entry {
    category: &'static str,
    name: &'static str,
    priority: u8,
    target: Option<&'static str>,
    is_deprecated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reference {
    path: String,
    excludes: Vec<String>,
    priority: Option<u8>,
    message: Option<String>,
    name: Option<String>,
    properties: Vec<(String, String)>,
    is_custom: bool,
    is_direct: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ruleset {
    references: Vec<Reference>,
    excludes: Vec<String>,
    includes: Vec<String>,
}

struct Rule {
    name: &'static str,
    priority: u8,
    message: Option<String>,
    hiding: Option<Pattern>,
    places: Option<Hiding>,
    check: Option<Check>,
}

pub struct Config {
    rules: BTreeMap<&'static str, (&'static str, Rule)>,
    excludes: Vec<Pattern>,
    includes: Vec<Pattern>,
    unusable: Vec<(&'static str, &'static str)>,
    is_direct: bool,
}

fn entry(category: &str, name: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|entry| entry.category == category && entry.name == name)
}

fn original(entry: &'static Entry) -> Option<&'static Entry> {
    let mut entry = entry;
    while let Some(target) = entry.target {
        entry = ENTRIES
            .iter()
            .find(|other| other.name == target && other.target.is_none())?;
    }
    Some(entry)
}

fn is_renamed(entry: &'static Entry) -> bool {
    entry.target.is_some()
        && original(entry).is_some_and(|original| original.category == entry.category)
}

fn category(path: &str) -> Option<&str> {
    path.strip_prefix("category/java/")?.strip_suffix(".xml")
}

fn listed(name: &str) -> Option<&'static Entry> {
    let mut named = ENTRIES.iter().filter(|entry| entry.name == name);
    named.find(|entry| entry.target.is_none())
}

impl Config {
    pub fn new(ruleset: &Ruleset) -> Result<Self, Vec<String>> {
        let mut config = Self {
            rules: BTreeMap::new(),
            excludes: Vec::new(),
            includes: Vec::new(),
            unusable: Vec::new(),
            is_direct: ruleset
                .references
                .iter()
                .any(|reference| reference.is_direct),
        };
        let mut missing = Vec::new();
        for reference in &ruleset.references {
            config.add(reference, &mut missing);
        }
        for (patterns, texts) in [
            (&mut config.excludes, &ruleset.excludes),
            (&mut config.includes, &ruleset.includes),
        ] {
            for text in texts {
                match Pattern::new(text) {
                    Some(pattern) => patterns.push(pattern),
                    None => missing.push(text.clone()),
                }
            }
        }
        if missing.is_empty() {
            return Ok(config);
        }
        missing.sort();
        missing.dedup();
        Err(missing)
    }

    fn add(&mut self, reference: &Reference, missing: &mut Vec<String>) {
        let path = reference.path.as_str();
        if reference.is_custom {
            missing.push(reference.name.clone().unwrap_or_default());
            return;
        }
        let all: Option<Vec<&'static Entry>> = if path == LISTED {
            Some(quickstart().filter_map(listed).collect())
        } else {
            category(path).map(|category| {
                let of_category = |entry: &&Entry| entry.category == category;
                ENTRIES.iter().filter(of_category).collect()
            })
        };
        if let Some(entries) = all.filter(|entries| !entries.is_empty()) {
            let reference = &Reference {
                message: None,
                ..reference.clone()
            };
            for entry in entries {
                let is_excluded = reference.excludes.iter().any(|name| name == entry.name);
                let is_wanted = !entry.is_deprecated || reference.is_direct && !is_renamed(entry);
                if !is_excluded && is_wanted && !self.rules.contains_key(entry.name) {
                    self.insert(entry, reference, path == LISTED, missing);
                }
            }
            return;
        }
        let (file, name) = path.rsplit_once('/').unwrap_or(("", path));
        let found = if file == LISTED {
            listed(name).filter(|entry| quickstart().any(|name| name == entry.name))
        } else {
            category(file).and_then(|category| entry(category, name))
        };
        match found {
            Some(found) if reference.name.is_none() => {
                self.insert(found, reference, file == LISTED, missing);
            }
            _ => missing.push(path.to_owned()),
        }
    }

    fn insert(
        &mut self,
        entry: &'static Entry,
        reference: &Reference,
        is_listed: bool,
        missing: &mut Vec<String>,
    ) {
        let Some(original) = original(entry) else {
            missing.push(entry.name.to_owned());
            return;
        };
        let base = LISTED_OPTIONS
            .iter()
            .filter(|(name, _, _)| is_listed && *name == original.name)
            .map(|(_, property, value)| ((*property).to_owned(), (*value).to_owned()));
        let properties: Vec<(String, String)> =
            base.chain(reference.properties.iter().cloned()).collect();
        let (hiding, properties): (Vec<_>, Vec<_>) = properties
            .into_iter()
            .partition(|(name, _)| name == "violationSuppressRegex");
        let (paths, properties): (Vec<_>, Vec<_>) = properties
            .into_iter()
            .partition(|(name, _)| name == "violationSuppressXPath");
        let paths = paths.into_iter().next_back();
        let places = paths.filter(|(_, text)| !text.trim().is_empty());
        let places = places.and_then(|(name, text)| {
            let places = Hiding::parse(original.name, &text);
            if places.is_none() {
                missing.push(format!("{}.{name}", entry.name));
            }
            places
        });
        let hiding: Vec<Pattern> = hiding
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .filter_map(|(name, text)| {
                let pattern = Pattern::new(text);
                if pattern.is_none() {
                    missing.push(format!("{}.{name}", entry.name));
                }
                pattern
            })
            .collect();
        let check = match builder(original.name) {
            Some(build) => {
                let mut options = Options::new(&properties);
                let check = build(&mut options);
                let unknown = options.unknown().into_iter();
                missing.extend(unknown.map(|property| format!("{}.{property}", entry.name)));
                Some(check)
            }
            None => {
                if !super::RULES.contains(&original.name) {
                    missing.push(entry.name.to_owned());
                }
                let names = properties.iter().map(|(name, _)| name);
                missing.extend(names.map(|name| format!("{}.{name}", entry.name)));
                None
            }
        };
        let is_set = |(name, value): &(String, String)| {
            matches!(name.as_str(), "packages" | "classes") && !value.trim().is_empty()
        };
        if original.name == "LoosePackageCoupling" && !properties.iter().any(is_set) {
            self.unusable
                .push((entry.name, "No packages or classes specified"));
        }
        let message = reference.message.clone();
        if !hiding.is_empty() && message.as_ref().is_some_and(|text| text.contains('{')) {
            missing.push(format!("{}.message", entry.name));
        }
        let rule = Rule {
            name: entry.name,
            priority: reference.priority.unwrap_or(original.priority),
            message: message
                .filter(|message| !message.contains('{'))
                .map(|message| unquoted(&message)),
            hiding: hiding.into_iter().last(),
            places,
            check,
        };
        _ = self.rules.insert(entry.name, (original.name, rule));
    }

    #[must_use]
    pub fn unusable(&self) -> &[(&'static str, &'static str)] {
        &self.unusable
    }

    pub fn applies(&self, path: &str) -> bool {
        let any = |patterns: &[Pattern]| patterns.iter().any(|pattern| pattern.is_match(path));
        !any(&self.excludes) || any(&self.includes)
    }

    pub fn check(&self, path: &str, source: &str) -> Result<Vec<Violation>, SyntaxError> {
        _ = pattern::gave_up();
        let found = self.found(path, source)?;
        if pattern::gave_up() {
            return Err(pattern::too_slow());
        }
        Ok(found)
    }

    fn found(&self, path: &str, source: &str) -> Result<Vec<Violation>, SyntaxError> {
        if !self.applies(path) {
            return Ok(Vec::new());
        }
        let source = source
            .strip_prefix(super::BYTE_ORDER_MARK)
            .unwrap_or(source);
        let file = File::for_pmd(path, source)?;
        let mut shared = Vec::new();
        if self.rules.values().any(|(_, rule)| rule.check.is_none()) {
            for rule in GROUPS.iter().copied().flatten() {
                rule(&file, &mut shared);
            }
        }
        let mut all = Vec::new();
        let mut hidden = Vec::new();
        for (original, rule) in self.rules.values() {
            let mut found = Vec::new();
            if let Some(check) = &rule.check {
                check(&file, &mut found);
            } else {
                let of_rule = shared
                    .iter()
                    .filter(|violation| violation.rule == *original);
                found.extend(of_rule.cloned());
            }
            let found = found.into_iter().map(|violation| Violation {
                rule: rule.name,
                priority: rule.priority,
                message: rule.message.clone().unwrap_or(violation.message),
                ..violation
            });
            let is_hidden = |violation: &Violation| {
                let hiding = rule.hiding.as_ref();
                hiding.is_some_and(|hiding| hiding.is_match(&violation.message))
            };
            let (own, mut found): (Vec<Violation>, Vec<Violation>) = found.partition(is_hidden);
            hidden.extend(own);
            if let Some(places) = rule.places.as_ref().filter(|_| !found.is_empty()) {
                let hides = places.hides(&file);
                hidden.extend(found.extract_if(.., |violation| hides(violation.start)));
            }
            all.append(&mut found);
        }
        suppress::filter(&file, &mut all, hidden, self.is_direct);
        all.sort();
        all.dedup();
        Ok(all)
    }
}
