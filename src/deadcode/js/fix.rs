#![expect(
    clippy::excessive_nesting,
    reason = "AST, glob and graph walks mirror nested node shapes"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context as _, Result};

use super::super::report::{Issue, Kind};
use crate::write::Seen;

#[derive(Debug, Clone)]
pub(crate) struct Removal {
    pub(crate) path: PathBuf,
    pub(crate) digest: u128,
    pub(crate) kind: Kind,
    pub(crate) range: (u32, u32),
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) files: Vec<(PathBuf, Seen)>,
    pub(crate) exports: Vec<Removal>,
    pub(crate) dependencies: Vec<(PathBuf, String, String)>,
    pub(crate) kept: Vec<&'static str>,
}

#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub(crate) exports: usize,
    pub(crate) dependencies: usize,
    pub(crate) files: usize,
    pub(crate) left: Vec<String>,
    pub(crate) kept: usize,
}

fn is_specifier(text: &str, start: usize, end: usize) -> bool {
    text.get(start..end)
        .is_some_and(|cut| !cut.starts_with("export"))
}

impl Plan {
    pub(crate) fn retain(&mut self, issues: &[Issue]) {
        let kinds: BTreeSet<Kind> = issues.iter().map(|i| i.kind).collect();
        if !kinds.contains(&Kind::Files) {
            self.files.clear();
        }
        self.exports.retain(|r| kinds.contains(&r.kind));
        let shown = |section: &str| {
            (section == "dependencies" && kinds.contains(&Kind::Dependencies))
                || (section == "devDependencies" && kinds.contains(&Kind::DevDependencies))
        };
        self.dependencies.retain(|(_, section, _)| shown(section));
        self.kept.retain(|section| shown(section));
    }

    pub(crate) fn apply(&self, types: &BTreeSet<String>, remove_files: bool) -> Result<Applied> {
        let wants = |key: &str| types.is_empty() || types.contains(key);
        let mut applied = Applied {
            kept: self.kept.iter().filter(|section| wants(section)).count(),
            ..Applied::default()
        };
        if wants("exports") || wants("types") {
            let mut by_file: BTreeMap<(&PathBuf, u128), Vec<(u32, u32)>> = BTreeMap::new();
            for removal in &self.exports {
                let key = match removal.kind {
                    Kind::Types | Kind::NsTypes => "types",
                    _ => "exports",
                };
                if wants(key) {
                    by_file
                        .entry((&removal.path, removal.digest))
                        .or_default()
                        .push(removal.range);
                }
            }
            let empty = regex::Regex::new(r"(?m)^\s*export\s+(type\s+)?\{\s*,?\s*\};?[ \t]*\n?")?;
            let dangling = regex::Regex::new(r"(export\s+(?:type\s+)?\{[^}]*?),(\s*)\}")?;
            for ((path, digest), mut ranges) in by_file {
                let source = std::fs::read_to_string(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                if crate::cache::content(source.as_bytes()) != digest {
                    anyhow::bail!(
                        "{} changed while rasp was running, so it was left alone; run rasp again",
                        path.display()
                    );
                }
                if crate::keep::leaves_alone(path, &source, crate::keep::Change::Content) {
                    continue;
                }
                ranges.sort_unstable();
                ranges.dedup();
                let mut out = source.clone();
                for (start, end) in ranges.into_iter().rev() {
                    let (start, mut end) = (start as usize, end as usize);
                    let tail = out.get(end..).unwrap_or("");
                    if is_specifier(&out, start, end) {
                        let skip = tail.len() - tail.trim_start_matches([' ', '\t']).len();
                        if out.get(end + skip..).is_some_and(|t| t.starts_with(',')) {
                            end += skip + 1;
                            let rest = out.get(end..).unwrap_or("");
                            end += rest.len() - rest.trim_start_matches([' ', '\t', '\n']).len();
                        }
                    }
                    if let (Some(head), Some(rest)) = (out.get(..start), out.get(end..)) {
                        out = format!("{head}{rest}");
                        applied.exports += 1;
                    }
                }
                let out = dangling
                    .replace_all(&empty.replace_all(&out, ""), "$1$2}")
                    .into_owned();
                if out != source {
                    crate::engine::overwrite(path, &source, out, crate::keep::Change::Content)
                        .with_context(|| format!("cannot write {}", path.display()))?;
                }
            }
        }
        let wants_deps = wants("dependencies") || wants("devDependencies");
        if wants_deps {
            let mut by_file: BTreeMap<&PathBuf, Vec<(&str, &str)>> = BTreeMap::new();
            for (path, section, name) in &self.dependencies {
                if wants(section) {
                    by_file.entry(path).or_default().push((section, name));
                }
            }
            for (path, removals) in by_file {
                let bytes = std::fs::read(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                let source = crate::engine::text_of(&bytes)
                    .with_context(|| format!("{} is not UTF-8", path.display()))?;
                if crate::keep::leaves_alone(path, source, crate::keep::Change::Content) {
                    continue;
                }
                let mut value: serde_json::Value = serde_json::from_str(source)?;
                for (section, name) in removals {
                    if let Some(map) = value
                        .get_mut(section)
                        .and_then(serde_json::Value::as_object_mut)
                        && map.shift_remove(name).is_some()
                    {
                        applied.dependencies += 1;
                    }
                }
                let indent = source
                    .lines()
                    .nth(1)
                    .map(|l| l.len() - l.trim_start().len())
                    .filter(|n| *n > 0)
                    .unwrap_or(2);
                let tabs = source.lines().nth(1).is_some_and(|l| l.starts_with('\t'));
                let indent_bytes = if tabs {
                    b"\t".to_vec()
                } else {
                    b" ".repeat(indent)
                };
                let mut buffer = Vec::with_capacity(source.len());
                let formatter = serde_json::ser::PrettyFormatter::with_indent(&indent_bytes);
                let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
                serde::Serialize::serialize(&value, &mut serializer)?;
                crate::engine::rewrite(path, &bytes, &String::from_utf8(buffer)?)
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
        }
        if remove_files && wants("files") {
            self.remove_files(&mut applied);
        }
        Ok(applied)
    }

    fn remove_files(&self, applied: &mut Applied) {
        for (file, seen) in &self.files {
            let bytes = std::fs::read(file).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            if crate::keep::leaves_alone(file, &text, crate::keep::Change::Content) {
                continue;
            }
            match seen.remove(file) {
                Ok(()) => applied.files += 1,
                Err(error) => applied.left.push(format!("{} ({error})", file.display())),
            }
        }
    }
}
