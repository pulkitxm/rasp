use std::path::Path;

use rustc_hash::{FxHashMap, FxHashSet};

use super::options::Severity;
use super::report::Violation;
use crate::format::json5::{JsonObject, JsonResult, JsonValue, parse_json5};

#[derive(Debug, Default)]
pub struct Baseline {
    files: FxHashMap<String, Vec<Known>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Known {
    rule: String,
    line: usize,
    character: usize,
    is_error: bool,
    key: (String, String),
}

impl Baseline {
    pub fn read(path: &Path) -> Result<Self, String> {
        rasp_write::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| Self::parse(&text))
    }

    pub fn parse(text: &str) -> JsonResult<Self> {
        let mut files: FxHashMap<String, Vec<Known>> = FxHashMap::default();
        for entry in parse_json5(text)?.as_array()? {
            let entry = entry.as_object()?;
            let violation = member(&entry, "violation")?.as_object()?;
            let location = member(&violation, "location")?.as_object()?;
            let Some(file) = location.get("file") else {
                continue;
            };
            let number = |name: &str| -> JsonResult<usize> {
                location.get(name).map_or(Ok(0), |value| {
                    value
                        .as_integer()
                        .map(|number| usize::try_from(number).unwrap_or(0))
                })
            };
            files.entry(file.as_string()?).or_default().push(Known {
                rule: member(&violation, "ruleIdentifier")?.as_string()?,
                line: number("line")?,
                character: number("character")?,
                is_error: member(&violation, "severity")?.as_string()? == Severity::Error.name(),
                key: (
                    member(&entry, "text")?.as_string()?,
                    member(&violation, "reason")?.as_string()?,
                ),
            });
        }
        Ok(Self { files })
    }

    pub fn without_known(
        &self,
        path: &str,
        source: &str,
        violations: Vec<Violation>,
    ) -> Vec<Violation> {
        let Some(known) = self.files.get(path) else {
            return violations;
        };
        let lines: Vec<&str> = source.lines().collect();
        let found: Vec<Known> = violations
            .iter()
            .map(|violation| Known::new(violation, &lines))
            .collect();
        let (known_set, found_set): (FxHashSet<&Known>, FxHashSet<&Known>) =
            (known.iter().collect(), found.iter().collect());
        let counted = |items: &[Known], others: &FxHashSet<&Known>| {
            let mut counts: FxHashMap<(String, (String, String)), usize> = FxHashMap::default();
            for item in items.iter().filter(|item| !others.contains(item)) {
                *counts
                    .entry((item.rule.clone(), item.key.clone()))
                    .or_default() += 1;
            }
            counts
        };
        let (new, old) = (counted(&found, &known_set), counted(known, &found_set));
        violations
            .into_iter()
            .zip(&found)
            .filter(|(_, item)| {
                let key = (item.rule.clone(), item.key.clone());
                !known_set.contains(item) && new.get(&key) > old.get(&key)
            })
            .map(|(violation, _)| violation)
            .collect()
    }
}

impl Known {
    fn new(violation: &Violation, lines: &[&str]) -> Self {
        let line = violation.location.line;
        let text = if line > 1 {
            lines.get(line - 1).copied().unwrap_or_default()
        } else {
            ""
        };
        Self {
            rule: violation.rule.to_string(),
            line,
            character: violation.location.character.unwrap_or(0),
            is_error: violation.severity == Severity::Error,
            key: (text.to_owned(), violation.reason.clone()),
        }
    }
}

fn member<'o, 'a>(object: &'o JsonObject<'a>, name: &str) -> JsonResult<&'o JsonValue<'a>> {
    object
        .get(name)
        .ok_or_else(|| format!("an entry of the baseline has no {name}"))
}
