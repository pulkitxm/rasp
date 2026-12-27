use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context as _, Result};

use super::super::report::{Issue, Kind};
use super::super::save;
use super::parse;
use crate::write::{Fix, Seen};

#[derive(Debug, Clone)]
pub(crate) struct Removal {
    pub(crate) path: PathBuf,
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) digest: u128,
    pub(crate) kind: Kind,
    pub(crate) ranges: Vec<(u32, u32)>,
    pub(crate) list: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) files: Vec<(PathBuf, Seen)>,
    pub(crate) checked: Vec<PathBuf>,
    pub(crate) exports: Vec<Removal>,
    pub(crate) dependencies: Vec<(PathBuf, String, String)>,
    pub(crate) kept: Vec<(PathBuf, &'static str)>,
}

#[derive(Debug, Default)]
pub(crate) struct Applied {
    pub(crate) exports: usize,
    pub(crate) dependencies: usize,
    pub(crate) files: usize,
    pub(crate) left: Vec<String>,
    pub(crate) unsaved: Vec<String>,
    pub(crate) kept: usize,
}

fn word_after(text: &str, end: usize) -> Option<usize> {
    let mut at = end;
    loop {
        let rest = text.get(at..)?;
        let word = rest.trim_start();
        at += rest.len() - word.len();
        let comment = if word.starts_with("//") {
            word.find('\n')?
        } else if word.starts_with("/*") {
            word.find("*/")? + "*/".len()
        } else {
            return Some(at);
        };
        at += comment;
    }
}

fn comma_after(text: &str, end: usize) -> Option<usize> {
    word_after(text, end).filter(|at| text.get(*at..).is_some_and(|rest| rest.starts_with(',')))
}

fn separates_statements(source: &str, (start, end): (usize, usize)) -> bool {
    let before = source.get(..start).unwrap_or("").trim_end();
    let after = word_after(source, end).and_then(|at| source.get(at..));
    !before.is_empty()
        && !before.ends_with(';')
        && after.is_some_and(|after| after.starts_with(['(', '[', '`', '+', '-', '/', '<']))
}

fn without_names(source: &str, list: (usize, usize), names: &[(usize, usize)]) -> Option<String> {
    static LAST_COMMA: LazyLock<Option<regex::Regex>> =
        LazyLock::new(|| regex::Regex::new(r"^(export\s+(?:type\s+)?\{[^}]*?),(\s*)\}").ok());
    let mut out = source.get(..list.1)?.to_owned();
    for &(start, end) in names.iter().rev() {
        let (mut start, mut end) = (start, end);
        if let Some(comma) = comma_after(&out, end) {
            if out.get(end..comma)?.trim_matches([' ', '\t']).is_empty() {
                let rest = out.get(comma + 1..)?;
                end = out.len() - rest.trim_ascii_start().len();
            } else {
                let _ = out.remove(comma);
            }
        } else {
            let before = out.get(..start)?.trim_ascii_end();
            let line = before.rsplit('\n').next().unwrap_or(before);
            if before.ends_with(',') && !line.contains("//") {
                start = before.len();
            }
        }
        out.replace_range(start..end, "");
    }
    let text = out.get(list.0..)?;
    LAST_COMMA
        .as_ref()
        .map(|comma| comma.replace(text, "$1$2}").into_owned())
}

fn names_nothing(list: &str) -> bool {
    let words = list.strip_prefix("export").unwrap_or(list).trim_start();
    let words = words.strip_prefix("type").unwrap_or(words).trim_start();
    let inside = words
        .trim_end_matches(';')
        .strip_prefix('{')
        .and_then(|words| words.trim_end().strip_suffix('}'));
    inside.is_some_and(|inside| inside.trim().is_empty())
}

fn whole_lines(source: &str, start: usize, end: usize) -> (usize, usize) {
    let before = source.get(..start).unwrap_or("").trim_end();
    let blank = source.get(before.len()..start).unwrap_or("");
    let start = match blank.find('\n') {
        Some(line) => before.len() + line + 1,
        None if before.is_empty() => 0,
        None => return (start, end),
    };
    let rest = source.get(end..).unwrap_or("");
    let rest = rest.trim_start_matches([' ', '\t']);
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
        .unwrap_or(rest);
    (start, source.len() - rest.len())
}

fn without_exports(source: &str, removals: &[&Removal]) -> Option<String> {
    let range = |&(start, end): &(u32, u32)| (start as usize, end as usize);
    let mut edits: Vec<((usize, usize), String)> = Vec::new();
    let mut lists: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for removal in removals {
        let ranges = removal.ranges.iter().map(range);
        match &removal.list {
            Some(list) => lists.entry(range(list)).or_default().extend(ranges),
            None => edits.extend(ranges.map(|range| (range, String::new()))),
        }
    }
    for (list, mut names) in lists {
        names.sort_unstable();
        names.dedup();
        let text = without_names(source, list, &names)?;
        edits.push(if !names_nothing(&text) {
            (list, text)
        } else if separates_statements(source, list) {
            (list, ";".to_owned())
        } else {
            (whole_lines(source, list.0, list.1), String::new())
        });
    }
    edits.sort_unstable();
    edits.dedup();
    let mut out = source.to_owned();
    for ((start, end), text) in edits.into_iter().rev() {
        out = format!("{}{text}{}", out.get(..start)?, out.get(end..)?);
    }
    Some(out)
}

pub(in crate::deadcode) const TYPES: [&str; 5] = [
    "exports",
    "types",
    "dependencies",
    "devDependencies",
    "files",
];

impl Plan {
    pub(crate) fn join(&mut self, other: Self) {
        self.files.extend(other.files);
        self.checked.extend(other.checked);
        self.exports.extend(other.exports);
        self.dependencies.extend(other.dependencies);
        self.kept.extend(other.kept);
    }

    fn save(&self, fixes: Vec<(Fix, usize)>, deletes: bool, unsaved: &mut Vec<String>) -> usize {
        let gone: BTreeSet<_> = self
            .files
            .iter()
            .filter(|(path, _)| deletes && path.symlink_metadata().is_err())
            .map(|(path, _)| path)
            .collect();
        let checked = self.checked.iter().filter(|path| !gone.contains(path));
        save(fixes, checked.map(PathBuf::as_path), unsaved)
    }

    pub(crate) fn retain(&mut self, root: &Path, issues: &[Issue]) {
        let reported: BTreeSet<(Kind, &str)> = issues
            .iter()
            .map(|issue| (issue.kind, issue.file.as_str()))
            .collect();
        let shown: BTreeSet<(Kind, &str, &str)> = issues
            .iter()
            .map(|issue| (issue.kind, issue.file.as_str(), issue.name.as_str()))
            .collect();
        self.files.retain(|(path, _)| {
            let file = super::rel_path(root, path);
            shown.contains(&(Kind::Files, &file, &file))
        });
        self.exports
            .retain(|r| shown.contains(&(r.kind, &r.file, &r.name)));
        self.dependencies.retain(|(path, section, name)| {
            Kind::from_key(section)
                .is_some_and(|kind| shown.contains(&(kind, &super::rel_path(root, path), name)))
        });
        self.kept.retain(|(path, section)| {
            Kind::from_key(section)
                .is_some_and(|kind| reported.contains(&(kind, &super::rel_path(root, path))))
        });
    }

    pub(crate) fn apply(&self, types: &BTreeSet<String>, remove_files: bool) -> Result<Applied> {
        let wants = |key: &str| types.is_empty() || types.contains(key);
        let deletes = remove_files && wants("files");
        let kept = self.kept.iter().filter(|(_, section)| wants(section));
        let mut applied = Applied {
            kept: kept.count(),
            ..Applied::default()
        };
        let mut sources = Vec::new();
        if wants("exports") || wants("types") {
            let mut by_file: BTreeMap<(&PathBuf, u128), Vec<&Removal>> = BTreeMap::new();
            for removal in &self.exports {
                let key = match removal.kind {
                    Kind::Types | Kind::NsTypes => "types",
                    _ => "exports",
                };
                if wants(key) {
                    by_file
                        .entry((&removal.path, removal.digest))
                        .or_default()
                        .push(removal);
                }
            }
            for ((path, digest), removals) in by_file {
                let source = rasp_write::read_to_string(path)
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
                if let Some(mut out) = without_exports(&source, &removals)
                    && out != source
                {
                    if parse::has_module_syntax(path, &source)
                        && !parse::has_module_syntax(path, &out)
                    {
                        let end = if source.contains("\r\n") {
                            "\r\n"
                        } else {
                            "\n"
                        };
                        out.truncate(out.trim_end().len());
                        out.push_str(&["", "", "export {};", ""].join(end));
                    }
                    sources.push((Fix::new(path, source, out), removals.len()));
                }
            }
        }
        let mut manifests = Vec::new();
        let wants_deps = wants("dependencies") || wants("devDependencies");
        if wants_deps {
            let mut by_file: BTreeMap<&PathBuf, Vec<(&str, &str)>> = BTreeMap::new();
            for (path, section, name) in &self.dependencies {
                if wants(section) {
                    by_file.entry(path).or_default().push((section, name));
                }
            }
            for (path, removals) in by_file {
                let mut removed = 0;
                let bytes = rasp_write::read(path)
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
                        removed += 1;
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
                let fix = crate::engine::rewritten(path, &bytes, &String::from_utf8(buffer)?)
                    .with_context(|| format!("{} is not UTF-8", path.display()))?;
                manifests.push((fix, removed));
            }
        }
        if deletes {
            self.remove_files(&mut applied);
        }
        applied.exports = self.save(sources, deletes, &mut applied.unsaved);
        applied.dependencies = self.save(manifests, deletes, &mut applied.unsaved);
        Ok(applied)
    }

    fn remove_files(&self, applied: &mut Applied) {
        for (file, seen) in &self.files {
            let bytes = match rasp_write::read(file) {
                Err(error) if !rasp_write::is_absent(&error) => {
                    applied.left.push(format!("{} ({error})", file.display()));
                    continue;
                }
                read => read.unwrap_or_default(),
            };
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
