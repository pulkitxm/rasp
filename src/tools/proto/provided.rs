use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use rasp_infra::buf::{COMPILE, Finding, MISSING_IMPORT};
use regex::Regex;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Workspace {
    directories: Vec<PathBuf>,
    modules: Vec<WorkspaceModule>,
    build: Build,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Build {
    roots: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct WorkspaceModule {
    path: Option<PathBuf>,
}

fn import_roots(root: &Path, dir: &Path) -> Vec<PathBuf> {
    dir.ancestors()
        .take_while(|above| above.starts_with(root))
        .flat_map(|above| ["buf.yaml", "buf.work.yaml"].map(|name| (above, above.join(name))))
        .filter_map(|(above, config)| {
            let text = std::fs::read_to_string(config).ok()?;
            let workspace: Workspace = serde_yaml_ng::from_str(&text).ok()?;
            let modules = workspace
                .modules
                .into_iter()
                .filter_map(|module| module.path);
            let folders = workspace
                .directories
                .into_iter()
                .chain(workspace.build.roots)
                .chain(modules);
            Some(folders.map(|folder| above.join(folder)).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}

fn local(root: &Path, path: &Path) -> String {
    let mut plain = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            _ = plain.pop();
        } else {
            plain.push(part);
        }
    }
    crate::engine::relative(root, &plain)
}

fn needs_an_import(message: &str) -> bool {
    [MISSING_IMPORT, "mismatched types"].contains(&message)
        || message.starts_with("cannot find ")
        || message.starts_with("expected ")
}

fn names_a_type(message: &str) -> bool {
    message
        .strip_prefix("cannot find `")
        .and_then(|rest| rest.strip_suffix("` in this scope"))
        .is_some_and(|name| name.chars().any(char::is_lowercase))
}

fn broken_files(findings: &[Finding]) -> BTreeSet<String> {
    findings
        .iter()
        .filter(|found| found.rule == COMPILE)
        .map(|found| found.path.clone())
        .collect()
}

fn missing(findings: &[Finding]) -> impl Iterator<Item = &Finding> {
    findings
        .iter()
        .filter(|found| found.message == MISSING_IMPORT)
}

fn without_a_public_import(root: &Path, findings: &[Finding]) -> BTreeSet<String> {
    missing(findings)
        .filter(|found| {
            let range = &found.range;
            let text = std::fs::read_to_string(root.join(&found.path)).unwrap_or_default();
            let lines: Vec<&str> = text
                .lines()
                .skip(range.start_line.saturating_sub(1))
                .take((range.end_line + 1).saturating_sub(range.start_line))
                .collect();
            let lines = lines.join("\n");
            imports(&lines).any(|(_, is_public)| is_public)
        })
        .map(|found| found.path.clone())
        .collect()
}

fn imports(text: &str) -> impl Iterator<Item = (&str, bool)> {
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
        super::compile(
            r#"(?s)//[^\n]*|/\*.*?\*/|\bimport\s*(?:(public|weak|option)\s*)?["']([^"'\n]+)["']|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#,
        )
    });
    IMPORT.captures_iter(text).filter_map(|import| {
        let is_public = import.get(1).is_some_and(|word| word.as_str() == "public");
        Some((import.get(2)?.as_str(), is_public))
    })
}

struct Imports<'a> {
    root: &'a Path,
    dir: &'a Path,
    roots: Vec<PathBuf>,
    broken: &'a BTreeSet<String>,
    known: HashMap<PathBuf, Option<String>>,
}

impl Imports<'_> {
    fn find(&self, file: &Path, import: &str) -> Option<PathBuf> {
        std::iter::once(self.dir)
            .chain(self.roots.iter().map(PathBuf::as_path))
            .chain(
                file.ancestors()
                    .skip(1)
                    .take_while(|folder| folder.starts_with(self.dir)),
            )
            .map(|folder| folder.join(import))
            .find(|imported| imported.is_file())
    }

    fn sees_a_missing_file(&self, file: &Path, unseen: &BTreeSet<String>) -> bool {
        let read = |file: &Path| std::fs::read_to_string(file).unwrap_or_default();
        let mut left: Vec<PathBuf> = imports(&read(file))
            .filter_map(|(import, _)| self.find(file, import))
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(file) = left.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            if unseen.contains(&local(self.root, &file)) {
                return true;
            }
            left.extend(
                imports(&read(&file))
                    .filter(|(_, is_public)| *is_public)
                    .filter_map(|(import, _)| self.find(&file, import)),
            );
        }
        false
    }

    fn broken(&mut self, file: &Path) -> Option<String> {
        if let Some(found) = self.known.get(file) {
            return found.clone();
        }
        drop(self.known.insert(file.to_path_buf(), None));
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let found = imports(&text).find_map(|(import, _)| {
            let imported = self.find(file, import)?;
            let name = local(self.root, &imported);
            if self.broken.contains(&name) {
                Some(name)
            } else {
                self.broken(&imported)
            }
        });
        drop(self.known.insert(file.to_path_buf(), found.clone()));
        found
    }
}

#[derive(Default)]
pub(super) struct Provided {
    pub(super) missing: BTreeMap<String, usize>,
    pub(super) waiting: BTreeMap<String, String>,
    options: BTreeSet<String>,
    types: BTreeSet<String>,
}

impl Provided {
    pub(super) fn by_the_build(root: &Path, dir: &Path, findings: &[Finding]) -> Self {
        let mut provided = Self::default();
        for found in missing(findings) {
            _ = provided
                .missing
                .entry(found.path.clone())
                .or_insert(found.range.start_line);
        }
        if provided.missing.is_empty() {
            return provided;
        }
        let broken: BTreeSet<String> = provided.missing.keys().cloned().collect();
        let mut imports = Imports {
            root,
            dir,
            roots: import_roots(root, dir),
            broken: &broken,
            known: HashMap::new(),
        };
        let unseen = without_a_public_import(root, findings);
        for file in broken_files(findings).difference(&broken) {
            let path = root.join(file);
            let Some(cause) = imports.broken(&path) else {
                continue;
            };
            _ = provided.options.insert(file.clone());
            if imports.sees_a_missing_file(&path, &unseen) {
                _ = provided.types.insert(file.clone());
            }
            if findings
                .iter()
                .any(|found| found.path == *file && provided.holds(found))
            {
                drop(provided.waiting.insert(file.clone(), cause));
            }
        }
        provided
    }

    pub(super) fn holds(&self, found: &Finding) -> bool {
        let files = if names_a_type(&found.message) {
            &self.types
        } else {
            &self.options
        };
        found.rule == COMPILE
            && needs_an_import(&found.message)
            && (self.missing.contains_key(&found.path) || files.contains(&found.path))
    }
}
