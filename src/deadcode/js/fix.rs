#![expect(
    clippy::excessive_nesting,
    reason = "AST, glob and graph walks mirror nested node shapes"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context as _, Result};

use super::super::report::{Issue, Kind};
use crate::skipped::is_excluded;

#[derive(Debug, Clone)]
pub(crate) struct Removal {
    pub(crate) path: PathBuf,
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) range: (u32, u32),
    pub(crate) together: usize,
}

impl Removal {
    const fn key(&self) -> &'static str {
        key_of(self.kind)
    }
}

const fn key_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Types | Kind::NsTypes => "types",
        _ => "exports",
    }
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) unused: Vec<PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) exports: Vec<Removal>,
    pub(crate) dependencies: Vec<(PathBuf, String, String)>,
    pub(crate) kept: Vec<&'static str>,
    pub(crate) hosts: BTreeMap<String, BTreeSet<String>>,
    pub(crate) analyzed: BTreeSet<PathBuf>,
    pub(crate) unsure: Vec<(Kind, String, PathBuf)>,
}

#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub(crate) exports: usize,
    pub(crate) dependencies: usize,
    pub(crate) files: usize,
    pub(crate) kept: usize,
    pub(crate) shared: usize,
    pub(crate) undecoded: Vec<PathBuf>,
}

fn tidied(source: &str, at: usize, pattern: &regex::Regex, to: &str) -> Option<String> {
    let found = pattern
        .find_iter(source)
        .find(|found| (found.start()..=found.end()).contains(&at))?;
    let new = pattern.replace(found.as_str(), to);
    let head = source.get(..found.start())?;
    Some(format!("{head}{new}{}", source.get(found.end()..)?))
}

fn is_module(source: &str) -> bool {
    static SYNTAX: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
        regex::Regex::new(r"(?m)(?:^|[;}])[ \t]*(?:import|export)\b|\bimport\.meta\b").ok()
    });
    SYNTAX.as_ref().is_none_or(|regex| regex.is_match(source))
}

fn without_empty_exports(path: &Path, mut out: String, specifiers: &[usize]) -> Result<String> {
    let empty = regex::Regex::new(r"(?m)^\s*export\s+(type\s+)?\{\s*,?\s*\};?[ \t]*\n?")?;
    let dangling = regex::Regex::new(r"(export\s+(?:type\s+)?\{[^}]*?),(\s*)\}")?;
    for at in specifiers {
        out = tidied(&out, *at, &empty, "").unwrap_or(out);
        out = tidied(&out, *at, &dangling, "$1$2}").unwrap_or(out);
    }
    if !super::parse::is_component(path) && !is_module(&out) {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("export {};\n");
    }
    Ok(out)
}

impl Plan {
    pub(crate) fn limit(&mut self, types: &BTreeSet<String>) {
        let wants = |key: &str| types.is_empty() || types.contains(key);
        self.exports.retain(|removal| wants(removal.key()));
        self.unsure.retain(|(kind, _, _)| wants(key_of(*kind)));
        self.dependencies.retain(|(_, section, _)| wants(section));
    }

    pub(crate) fn retain(&mut self, issues: &[Issue], root: &Path) {
        let kinds: BTreeSet<Kind> = issues.iter().map(|i| i.kind).collect();
        let files: BTreeSet<(Kind, &str)> =
            issues.iter().map(|i| (i.kind, i.file.as_str())).collect();
        let is_reported =
            |kind, path: &Path| files.contains(&(kind, &*super::rel_path(root, path)));
        self.unused.clone_from(&self.files);
        self.files.retain(|path| is_reported(Kind::Files, path));
        self.exports.retain(|r| is_reported(r.kind, &r.path));
        self.unsure
            .retain(|(kind, _, path)| is_reported(*kind, path));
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
            let mut by_file: BTreeMap<&PathBuf, BTreeMap<(u32, u32), Vec<usize>>> = BTreeMap::new();
            for removal in self.exports.iter().filter(|one| !is_excluded(&one.path)) {
                if wants(removal.key()) {
                    by_file
                        .entry(&removal.path)
                        .or_default()
                        .entry(removal.range)
                        .or_default()
                        .push(removal.together);
                }
            }
            for (path, ranges) in by_file {
                let source = match std::fs::read_to_string(path) {
                    Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                        applied.undecoded.push(path.clone());
                        continue;
                    }
                    source => source.with_context(|| format!("cannot read {}", path.display()))?,
                };
                let (whole, shared): (BTreeMap<_, _>, BTreeMap<_, _>) = ranges
                    .into_iter()
                    .partition(|(_, names)| names.iter().all(|together| *together == names.len()));
                applied.shared += shared.values().map(Vec::len).sum::<usize>();
                let mut out = source.clone();
                let mut specifiers = Vec::new();
                let mut previous = None;
                for ((start, end), names) in whole.into_iter().rev() {
                    let (start, mut end) = (start as usize, end as usize);
                    let tail = out.get(end..).unwrap_or("");
                    let is_specifier = out
                        .get(start..end)
                        .is_some_and(|s| !s.starts_with("export"));
                    if is_specifier {
                        let skip = tail.len() - tail.trim_start_matches([' ', '\t']).len();
                        if out.get(end + skip..).is_some_and(|t| t.starts_with(',')) {
                            end += skip + 1;
                            let rest = out.get(end..).unwrap_or("");
                            end += rest.len() - rest.trim_start_matches([' ', '\t', '\n']).len();
                        }
                    }
                    if let (Some(head), Some(rest)) = (out.get(..start), out.get(end..)) {
                        out = format!("{head}{rest}");
                        applied.exports += names.len();
                        for later in &mut specifiers {
                            *later -= end - start;
                        }
                        let follows = previous.is_some_and(|previous: usize| {
                            let between = out.get(start..previous - (end - start));
                            !between.is_some_and(|text| text.contains('}'))
                        });
                        previous = is_specifier.then_some(start);
                        if is_specifier && !follows {
                            specifiers.push(start);
                        }
                    }
                }
                let out = without_empty_exports(path, out, &specifiers)?;
                if out != source {
                    crate::write::replace(path, out)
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
            for (path, removals) in by_file.into_iter().filter(|(path, _)| !is_excluded(path)) {
                let source = crate::engine::read_text(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                let mut value: serde_json::Value = serde_json::from_str(&source)?;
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
                let mut buffer = Vec::new();
                let formatter = serde_json::ser::PrettyFormatter::with_indent(&indent_bytes);
                let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
                serde::Serialize::serialize(&value, &mut serializer)?;
                buffer.push(b'\n');
                crate::write::replace(path, buffer)
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
        }
        if remove_files && wants("files") {
            for file in self.files.iter().filter(|file| !is_excluded(file)) {
                if std::fs::remove_file(file).is_ok() {
                    applied.files += 1;
                }
            }
        }
        Ok(applied)
    }
}
