use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use regex::Regex;

use super::report::Finding;

const GENERATES_CODE: &[&str] = &[
    "askama", "html", "in", "j2", "jinja", "lalrpop", "stpl", "tera", "txt", "xml",
];
const SECTIONS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Debug)]
struct Dependency {
    key: String,
    section: String,
    target: Option<String>,
    line: usize,
}

fn manifest_root(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    let mut found = None;
    while let Some(current) = dir {
        let manifest = current.join("Cargo.toml");
        if manifest.is_file() {
            let text = crate::deadcode::read_text(&manifest).unwrap_or_default();
            if text.contains("[workspace]") {
                return Some(current.to_path_buf());
            }
            if found.is_none() {
                found = Some(current.to_path_buf());
            }
        }
        dir = current.parent();
    }
    found
}

fn members(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some((_, doc)) = crate::deadcode::read_toml(&root.join("Cargo.toml")) else {
        return out;
    };
    if doc.contains_key("package") {
        out.push(root.to_path_buf());
    }
    let workspace = doc.get("workspace").and_then(toml::Value::as_table);
    let excluded: Vec<PathBuf> = workspace
        .and_then(|w| w.get("exclude"))
        .and_then(toml::Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .filter_map(toml::Value::as_str)
                .map(|s| root.join(s))
                .collect()
        });
    for pattern in workspace
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
    {
        if pattern.contains('*') {
            let regex = super::glob::compile(pattern);
            let base = root.join(super::glob::base_dir(pattern));
            let Ok(read) = std::fs::read_dir(&base) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for dir in dirs {
                let rel = dir
                    .strip_prefix(root)
                    .unwrap_or(&dir)
                    .to_string_lossy()
                    .replace('\\', "/");
                if regex.as_ref().is_some_and(|r| r.is_match(&rel))
                    && dir.join("Cargo.toml").is_file()
                {
                    out.push(dir);
                }
            }
        } else if root.join(pattern).join("Cargo.toml").is_file() {
            out.push(root.join(pattern));
        }
    }
    out.retain(|m| !excluded.iter().any(|e| m.starts_with(e)));
    out.sort();
    out.dedup();
    out
}

fn line_of(text: &str, section_header: &str, key: &str) -> usize {
    let mut in_section = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == section_header;
            if let Some(rest) =
                trimmed.strip_prefix(section_header.strip_suffix(']').unwrap_or(section_header))
                && rest
                    .strip_prefix('.')
                    .is_some_and(|r| r.trim_end_matches(']') == key)
            {
                return index + 1;
            }
            continue;
        }
        if in_section {
            let name = trimmed
                .split(['=', ' ', '.'])
                .next()
                .unwrap_or("")
                .trim_matches('"');
            if name == key {
                return index + 1;
            }
        }
    }
    1
}

fn dependencies(text: &str) -> Vec<Dependency> {
    let Ok(doc) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut push = |table: &toml::Table, section: &str, target: Option<&str>| {
        for key in table.keys() {
            let header = target.map_or_else(
                || format!("[{section}]"),
                |t| format!("[target.{t}.{section}]"),
            );
            out.push(Dependency {
                key: key.clone(),
                section: section.to_owned(),
                target: target.map(str::to_owned),
                line: line_of(text, &header, key),
            });
        }
    };
    for section in SECTIONS {
        if let Some(table) = doc.get(*section).and_then(toml::Value::as_table) {
            push(table, section, None);
        }
    }
    if let Some(targets) = doc.get("target").and_then(toml::Value::as_table) {
        for (target, value) in targets {
            for section in SECTIONS {
                if let Some(table) = value.get(*section).and_then(toml::Value::as_table) {
                    push(table, section, Some(target));
                }
            }
        }
    }
    out
}

fn ignored(text: &str) -> BTreeSet<String> {
    let Ok(doc) = text.parse::<toml::Table>() else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for table in ["package", "workspace"] {
        for tool in ["cargo-machete", "cargo-udeps", "cargo-shear"] {
            let list = doc
                .get(table)
                .and_then(|p| p.get("metadata"))
                .and_then(|m| m.get(tool))
                .and_then(|t| t.get("ignored"))
                .and_then(toml::Value::as_array);
            out.extend(
                list.into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned),
            );
        }
    }
    out
}

fn lib_name(key: &str) -> String {
    key.replace('-', "_")
}

fn sources(dir: &Path, nested: &[PathBuf], wanted: &[&str], ignores: bool) -> String {
    let mut text = String::new();
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(ignores)
        .filter_entry(|e| e.file_name() != "target" && e.file_name() != ".git")
        .build();
    for entry in walker.filter_map(|entry| {
        entry
            .map_err(|error| crate::skipped::walk_error(&error))
            .ok()
    }) {
        let path = entry.path();
        if nested
            .iter()
            .any(|n| n != dir && n.starts_with(dir) && path.starts_with(n))
        {
            continue;
        }
        if path
            .extension()
            .is_none_or(|e| !wanted.iter().any(|own| e == *own))
            || path.is_dir()
        {
            continue;
        }
        if crate::skipped::is_broken_link(path) {
            crate::skipped::report(path, &"its code was not read: it is a broken link");
        } else if let Some(bytes) = crate::engine::read_bytes(path) {
            text.push_str(&crate::deadcode::decode_words(path, bytes));
            text.push('\n');
        }
    }
    text
}

fn imported_crates(code: &str) -> BTreeSet<&str> {
    static USE: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?m)(?:^|[;{}\]])[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+([^;]+);").ok()
    });
    let mut found = BTreeSet::new();
    let statements = USE.as_ref().into_iter().flat_map(|regex| {
        let captures = regex.captures_iter(code);
        captures.filter_map(|capture| capture.get(1).map(|tree| tree.as_str()))
    });
    for tree in statements {
        add_first_names(tree, &mut found);
    }
    found
}

fn add_first_names<'c>(tree: &'c str, found: &mut BTreeSet<&'c str>) {
    let tree = tree.trim_start().trim_start_matches("::").trim_start();
    let Some(group) = tree.strip_prefix('{') else {
        let end = tree
            .find(|char: char| !(char.is_alphanumeric() || char == '_'))
            .unwrap_or(tree.len());
        _ = found.insert(tree.get(..end).unwrap_or_default());
        return;
    };
    let mut depth = 0_usize;
    let mut start = 0;
    for (at, char) in group.char_indices() {
        match char {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            ',' | '}' if depth == 0 => {
                add_first_names(group.get(start..at).unwrap_or_default(), found);
                start = at + 1;
            }
            _ => {}
        }
    }
}

pub(crate) fn analyze(start: &Path, cwd: &Path) -> Result<Vec<Finding>> {
    let Some(root) = manifest_root(start) else {
        return Ok(Vec::new());
    };
    let root_text = crate::deadcode::read_text(root.join("Cargo.toml")).unwrap_or_default();
    let workspace_ignored = ignored(&root_text);
    let packages = members(&root);
    let mut findings = Vec::new();
    for dir in &packages {
        let manifest = dir.join("Cargo.toml");
        let Some((text, _)) = crate::deadcode::read_toml(&manifest) else {
            continue;
        };
        let deps = dependencies(&text);
        if deps.is_empty() {
            continue;
        }
        let skip = ignored(&text);
        let code = sources(dir, &packages, &["rs"], true);
        let idents: BTreeMap<String, String> = deps
            .iter()
            .map(|d| (d.key.clone(), lib_name(&d.key)))
            .collect();
        let alternation = idents
            .values()
            .map(|i| regex::escape(i))
            .collect::<Vec<_>>()
            .join("|");
        let path_use = Regex::new(&format!(r"(?:^|[^A-Za-z0-9_:$])({alternation})\s*::"))?;
        let extern_use = Regex::new(&format!(r"\bextern\s+crate\s+({alternation})\b"))?;
        let mut used: BTreeSet<&str> = imported_crates(&code);
        for regex in [&path_use, &extern_use] {
            for capture in regex.captures_iter(&code) {
                if let Some(m) = capture.get(1) {
                    _ = used.insert(m.as_str());
                }
            }
        }
        let rel = manifest
            .strip_prefix(cwd)
            .unwrap_or(&manifest)
            .to_string_lossy()
            .replace('\\', "/");
        let mut reported = BTreeSet::new();
        for dep in &deps {
            let ident = idents.get(&dep.key).map_or("", String::as_str);
            if used.contains(ident)
                || skip.contains(&dep.key)
                || workspace_ignored.contains(&dep.key)
            {
                continue;
            }
            if !reported.insert((dep.key.clone(), dep.section.clone(), dep.target.clone())) {
                continue;
            }
            let section = dep.target.as_ref().map_or_else(
                || dep.section.clone(),
                |t| format!("target.{t}.{}", dep.section),
            );
            findings.push(Finding {
                lang: "rust",
                file: rel.clone(),
                line: dep.line,
                col: None,
                last_line: dep.line,
                code: "unused-dependency".to_owned(),
                kind: dep.section.clone(),
                name: dep.key.clone(),
                message: format!("unused dependency '{}' in [{section}]", dep.key),
                confidence: None,
            });
        }
    }
    Ok(findings)
}

fn declared(manifest: &toml_edit::DocumentMut) -> BTreeSet<String> {
    let known = [
        "alloc", "core", "crate", "rust", "self", "std", "super", "test",
    ];
    dependencies(&manifest.to_string())
        .into_iter()
        .map(|dependency| lib_name(&dependency.key))
        .chain(known.map(str::to_owned))
        .collect()
}

fn shared_dependencies(dir: &Path) -> toml::Table {
    dir.ancestors()
        .filter_map(|above| crate::engine::read_text(above.join("Cargo.toml")).ok())
        .filter_map(|text| text.parse::<toml::Table>().ok())
        .find_map(|manifest| {
            let shared = manifest.get("workspace")?.get("dependencies")?;
            shared.as_table().cloned()
        })
        .unwrap_or_default()
}

static PATH_START: std::sync::LazyLock<Option<Regex>> =
    std::sync::LazyLock::new(|| Regex::new(r"(?:^|[^A-Za-z0-9_:$])([a-z][a-z0-9_]*)\s*::").ok());

fn macro_paths(root: &Path) -> BTreeSet<String> {
    static ABSOLUTE: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?:^|[^A-Za-z0-9_>:])::([a-z][a-z0-9_]*)\s*::").ok()
    });
    let code = sources(root, &[], &["rs"], false);
    let found = ABSOLUTE.as_ref().into_iter();
    found
        .flat_map(|regex| regex.captures_iter(&code))
        .filter_map(|found| found.get(1))
        .map(|name| name.as_str().to_owned())
        .collect()
}

fn pages_above(dir: &Path, code: &str) -> String {
    static PAGE: std::sync::LazyLock<Option<Regex>> =
        std::sync::LazyLock::new(|| Regex::new(r#""(?:\.\./){2,}([^"]*\.md)""#).ok());
    let names: BTreeSet<&str> = PAGE
        .as_ref()
        .into_iter()
        .flat_map(|regex| regex.captures_iter(code))
        .filter_map(|found| found.get(1))
        .map(|name| name.as_str())
        .collect();
    let pages = names
        .into_iter()
        .flat_map(|name| dir.ancestors().skip(1).map(move |above| above.join(name)))
        .filter_map(|path| crate::engine::read_text(path).ok());
    pages.collect::<Vec<_>>().join("\n")
}

struct Package {
    words: BTreeSet<String>,
    imported: BTreeSet<String>,
    features: BTreeSet<String>,
    has_hidden_code: bool,
    declared: BTreeSet<String>,
    shared: toml::Table,
}

impl Package {
    fn read(dir: &Path, manifest: &toml_edit::DocumentMut) -> Self {
        static INCLUDED: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| {
            Regex::new(r#"\binclude!\s*[(\[{]\s*"[^".]*\.rs"\s*[)\]}]"#).ok()
        });
        static HIDING: std::sync::LazyLock<Option<Regex>> = std::sync::LazyLock::new(|| {
            Regex::new(r"\binclude(?:_[a-z]+)?!|#\s*\[\s*path\s*=").ok()
        });
        static HARMLESS: std::sync::LazyLock<Option<Regex>> =
            std::sync::LazyLock::new(|| Regex::new(r"\binclude_(?:str|bytes)!").ok());
        let mut code = sources(dir, &[], &["rs"], false);
        let has_hidden_code = INCLUDED.as_ref().is_none_or(|included| {
            let count = |regex: &Option<Regex>| {
                regex
                    .as_ref()
                    .map_or(0, |regex| regex.find_iter(&code).count())
            };
            count(&HIDING) > included.find_iter(&code).count() + count(&HARMLESS)
        }) || manifest.to_string().contains("\"../")
            && manifest.to_string().contains(".rs\"");
        let imported: BTreeSet<String> = imported_crates(&code)
            .into_iter()
            .chain(PATH_START.as_ref().into_iter().flat_map(|regex| {
                let captures = regex.captures_iter(&code);
                captures.filter_map(|found| found.get(1).map(|name| name.as_str()))
            }))
            .map(str::to_owned)
            .collect();
        if code.contains(".md\"") {
            code.push_str(&sources(dir, &[], &["md"], false));
            code.push_str(&pages_above(dir, &code));
        }
        let others = sources(dir, &[], GENERATES_CODE, false);
        let paths = PATH_START.as_ref().into_iter();
        let generated = paths
            .flat_map(|regex| regex.captures_iter(&others))
            .filter_map(|found| found.get(1))
            .map(|name| name.as_str());
        let words = code
            .split(|char: char| !(char.is_alphanumeric() || char == '_'))
            .chain(generated)
            .map(|word| word.replace('_', ""))
            .collect();
        let features = manifest
            .get("features")
            .and_then(toml_edit::Item::as_table_like)
            .into_iter()
            .flat_map(|table| table.iter())
            .filter_map(|(_, list)| list.as_array())
            .flat_map(toml_edit::Array::iter)
            .filter_map(toml_edit::Value::as_str)
            .map(|entry| entry.strip_prefix("dep:").unwrap_or(entry))
            .map(|entry| entry.split(['?', '/']).next().unwrap_or(entry).to_owned())
            .collect();
        Self {
            words,
            imported,
            features,
            has_hidden_code,
            declared: declared(manifest),
            shared: shared_dependencies(dir),
        }
    }

    fn is_unknown(&self, part: &str) -> bool {
        self.imported.contains(part) && !self.declared.contains(part)
    }

    fn has_macro_crate(&self, name: &str) -> bool {
        let first = |name: &str| name.split(['-', '_']).next().map(str::to_owned);
        self.declared.iter().any(|other| {
            (other.contains("derive") || other.contains("macro"))
                && *other != lib_name(name)
                && first(other) == first(name)
        })
    }

    fn may_have_another_name(&self, name: &str) -> bool {
        let parts: Vec<&str> = name.split(['-', '_']).collect();
        (0..parts.len()).any(|start| {
            (start + 1..=parts.len())
                .filter_map(|end| parts.get(start..end))
                .any(|part| self.is_unknown(&part.join("_")))
        })
    }

    fn reason(
        &self,
        name: &str,
        entry: &toml_edit::Item,
        macros: &BTreeSet<String>,
    ) -> Option<&'static str> {
        let table = entry.as_table_like();
        let shared = self.shared.get(name).filter(|_| {
            let inherits = table.and_then(|table| table.get("workspace"));
            inherits.is_some_and(|value| value.as_bool() == Some(true))
        });
        let has = |key: &str| {
            table.is_some_and(|table| table.contains_key(key))
                || shared.is_some_and(|entry| entry.get(key).is_some())
        };
        if self.features.contains(name) || has("optional") {
            Some("a feature of the package names it")
        } else if is_pinned(entry) || shared.is_some_and(|entry| is_pinned_text(version_of(entry)))
        {
            Some("its version is pinned, which may be on purpose")
        } else if self.has_macro_crate(name) || name == "wasm-bindgen-futures" {
            Some("a macro crate for it may write its name")
        } else if has("features") || has("default-features") {
            Some("it may be there to choose its features")
        } else if self.has_hidden_code {
            Some("the package includes code that rasp does not read")
        } else if self.words.contains(&name.replace(['-', '_'], "")) {
            Some("its name appears in the code")
        } else if macros.contains(&lib_name(name)) {
            Some("a macro in the workspace may write its name")
        } else if self.may_have_another_name(name) {
            Some("the code uses a crate with a similar name")
        } else if name.ends_with("-sys") || name.ends_with("-src") {
            Some("it may be there only to be linked")
        } else {
            None
        }
    }
}

fn version_of(entry: &toml::Value) -> &str {
    let version = entry.get("version").unwrap_or(entry);
    version.as_str().unwrap_or_default()
}

fn is_pinned_text(version: &str) -> bool {
    version.starts_with('=') || version.contains('<')
}

fn is_pinned(entry: &toml_edit::Item) -> bool {
    let table = entry.as_table_like();
    let version = table.map_or(Some(entry), |table| table.get("version"));
    let version = version.and_then(toml_edit::Item::as_str);
    is_pinned_text(version.unwrap_or_default())
}

pub(crate) struct Fixed {
    pub(crate) removed: usize,
    pub(crate) kept: Vec<String>,
}

pub(crate) fn fix(findings: &[Finding], cwd: &Path) -> Result<Fixed> {
    let mut by_file: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
    for finding in findings.iter().filter(|f| f.lang == "rust") {
        by_file
            .entry(finding.file.as_str())
            .or_default()
            .push(finding);
    }
    let mut fixed = Fixed {
        removed: 0,
        kept: Vec::new(),
    };
    let mut known: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for (file, list) in by_file {
        let path = cwd.join(file);
        let folder = path.parent().unwrap_or(cwd);
        let root = manifest_root(folder).unwrap_or_else(|| folder.to_path_buf());
        let macros = known
            .entry(root)
            .or_insert_with_key(|root| macro_paths(root));
        let text = crate::engine::read_text(&path)?;
        let mut doc: toml_edit::DocumentMut = text.parse()?;
        let package = Package::read(folder, &doc);
        let mut changed = false;
        for finding in list {
            let section = finding
                .message
                .rsplit('[')
                .next()
                .unwrap_or("")
                .trim_end_matches(']');
            let mut item: Option<&mut toml_edit::Item> = Some(doc.as_item_mut());
            for part in split_section(section) {
                item = item.and_then(|i| i.get_mut(part.as_str()));
            }
            if let Some(table) = item.and_then(toml_edit::Item::as_table_like_mut)
                && let Some(entry) = table.get(&finding.name)
            {
                if let Some(reason) = package.reason(&finding.name, entry, macros) {
                    fixed
                        .kept
                        .push(format!("{} in {file}, because {reason}", finding.name));
                } else {
                    drop(table.remove(&finding.name));
                    fixed.removed += 1;
                    changed = true;
                }
            }
        }
        if changed {
            crate::write::replace(&path, doc.to_string())?;
        }
    }
    Ok(fixed)
}

fn split_section(section: &str) -> Vec<String> {
    if let Some(rest) = section.strip_prefix("target.")
        && let Some(kind) = SECTIONS.iter().find(|s| rest.ends_with(&format!(".{s}")))
    {
        let target = rest.get(..rest.len() - kind.len() - 1).unwrap_or(rest);
        return vec!["target".to_owned(), target.to_owned(), (*kind).to_owned()];
    }
    vec![section.to_owned()]
}
