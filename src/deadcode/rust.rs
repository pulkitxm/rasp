mod sources;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context as _, Result};
use regex::Regex;

use self::sources::Sources;
use super::report::Finding;

pub(super) const NOT_DOWNLOADED: &str = " (a guess, its crate is not downloaded)";
pub(super) const WRITTEN_BY_BUILD: &str =
    " (a guess, rasp does not read the code that the build script writes)";
const SECTIONS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Debug)]
struct Dependency {
    key: String,
    section: String,
    target: Option<String>,
    place: Place,
}

#[derive(Debug, Clone)]
enum Place {
    Renamed,
    Folder(PathBuf),
    Repository,
    Registry,
}

fn place(key: &str, spec: &toml::Value, dir: &Path, root: (&Path, &toml::Table)) -> Place {
    let has = |name: &str| spec.get(name).is_some();
    if spec.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        let shared = root.1.get("workspace").and_then(|w| w.get("dependencies"));
        let spec = shared.and_then(|shared| shared.get(key));
        return spec.map_or(Place::Registry, |spec| {
            place(key, spec, root.0, (root.0, &toml::Table::new()))
        });
    }
    if has("package") {
        return Place::Renamed;
    }
    if let Some(path) = spec.get("path").and_then(toml::Value::as_str) {
        return Place::Folder(dir.join(path));
    }
    if has("git") {
        Place::Repository
    } else {
        Place::Registry
    }
}

fn name_in(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(folder.join("Cargo.toml")).ok()?;
    let doc = text.parse::<toml::Table>().ok()?;
    let name = |table: &str| doc.get(table)?.get("name")?.as_str().map(lib_name);
    name("lib").or_else(|| name("package"))
}

fn downloaded(root: &Path) -> Vec<PathBuf> {
    let listed = |folder: &Path| -> Vec<PathBuf> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect()
    };
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let home = home.or_else(|| std::env::home_dir().map(|home| home.join(".cargo")));
    let indexes = home.map_or_default(|home| listed(&home.join("registry/src")));
    indexes
        .iter()
        .flat_map(|index| listed(index))
        .chain(listed(&root.join("vendor")))
        .collect()
}

fn is_version_of(package: &str, folder: &Path) -> bool {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    name.strip_prefix(package).is_some_and(|rest| {
        let version = rest.strip_prefix('-');
        rest.is_empty()
            || version.is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
    })
}

fn library_names(dependency: &Dependency, crates: &[PathBuf]) -> BTreeSet<String> {
    match &dependency.place {
        Place::Renamed => BTreeSet::from([lib_name(&dependency.key)]),
        Place::Folder(folder) => name_in(folder).into_iter().collect(),
        Place::Repository => BTreeSet::new(),
        Place::Registry => crates
            .iter()
            .filter(|folder| is_version_of(&dependency.key, folder))
            .filter_map(|folder| name_in(folder))
            .collect(),
    }
}

pub(crate) fn manifest_root(start: &Path) -> Option<PathBuf> {
    let own = start
        .ancestors()
        .find(|folder| rasp_write::is_there(&folder.join("Cargo.toml")))?;
    let above = workspace_around(own)
        .filter(|root| root == own || members(root).iter().any(|member| member == own));
    Some(above.unwrap_or_else(|| own.to_path_buf()))
}

fn workspace_around(package: &Path) -> Option<PathBuf> {
    let root = package.ancestors().find(|folder| {
        let manifest = folder.join("Cargo.toml");
        rasp_write::is_there(&manifest)
            && crate::skipped::text(&manifest).is_some_and(|text| text.contains("[workspace]"))
    })?;
    let text = crate::skipped::text(&root.join("Cargo.toml"))?;
    let doc = text.parse::<toml::Table>().unwrap_or_default();
    let is_left_out = excluded(root, &doc)
        .iter()
        .any(|left_out| package.starts_with(left_out));
    (!is_left_out).then(|| root.to_path_buf())
}

fn excluded(root: &Path, doc: &toml::Table) -> Vec<PathBuf> {
    let listed = doc
        .get("workspace")
        .and_then(|workspace| workspace.get("exclude"))
        .and_then(toml::Value::as_array);
    let names = listed.into_iter().flatten().filter_map(toml::Value::as_str);
    names.map(|name| root.join(name)).collect()
}

fn folders_in(folder: &Path, follows_links: bool) -> Vec<PathBuf> {
    let found = rasp_write::own_folder(folder);
    let mut folders: Vec<PathBuf> = found
        .iter()
        .filter(|entry| {
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            is_folder || follows_links && entry.path().is_dir()
        })
        .map(std::fs::DirEntry::path)
        .filter(|path| !path.ends_with("target") && !path.ends_with(".git"))
        .collect();
    folders.sort();
    folders
}

fn folders_of(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let parts = pattern.split('/');
    let parts = parts.filter(|part| !matches!(*part, "" | "."));
    let mut folders = vec![root.to_path_buf()];
    for part in parts {
        if part == "**" {
            let mut found = Vec::new();
            while let Some(folder) = folders.pop() {
                folders.extend(folders_in(&folder, false));
                found.push(folder);
            }
            folders = found;
        } else if part.contains(['*', '?', '[']) {
            let Some(names) = super::glob::compile(part) else {
                return Vec::new();
            };
            let inside = folders.iter().flat_map(|folder| folders_in(folder, true));
            let is_named = |folder: &PathBuf| {
                let name = folder.file_name().unwrap_or_default();
                names.is_match(&name.to_string_lossy())
            };
            folders = inside.filter(is_named).collect();
        } else {
            folders = folders.iter().map(|folder| folder.join(part)).collect();
        }
    }
    folders
}

fn members(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let manifest = root.join("Cargo.toml");
    let Some(text) = crate::skipped::text(&manifest) else {
        return out;
    };
    let Some(doc) = crate::skipped::parsed(&manifest, &text, text.parse::<toml::Table>()) else {
        return out;
    };
    if doc.contains_key("package") {
        out.push(root.to_path_buf());
    }
    let workspace = doc.get("workspace").and_then(toml::Value::as_table);
    let excluded = excluded(root, &doc);
    for pattern in workspace
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
    {
        let folders = folders_of(root, pattern).into_iter();
        out.extend(folders.filter(|folder| rasp_write::is_there(&folder.join("Cargo.toml"))));
    }
    out.retain(|m| !excluded.iter().any(|e| m.starts_with(e)));
    out.sort();
    out.dedup();
    out
}

fn line_of(
    text: &str,
    document: Option<&toml_edit::Document<&str>>,
    dependency: &Dependency,
) -> usize {
    let start = || {
        let mut table: &dyn toml_edit::TableLike = document?.as_table();
        if let Some(target) = &dependency.target {
            table = table.get("target")?.as_table_like()?;
            table = table.get(target)?.as_table_like()?;
        }
        table = table.get(&dependency.section)?.as_table_like()?;
        let (key, _) = table.get_key_value(&dependency.key)?;
        Some(key.span()?.start)
    };
    let before = text.get(..start().unwrap_or(0)).unwrap_or_default();
    before.matches('\n').count() + 1
}

fn dependencies(manifest: &Path, text: &str, root: (&Path, &toml::Table)) -> Vec<Dependency> {
    let Some(doc) = crate::skipped::parsed(manifest, text, text.parse::<toml::Table>()) else {
        return Vec::new();
    };
    let dir = manifest.parent().unwrap_or(manifest);
    let mut out = Vec::new();
    let mut push = |table: &toml::Table, section: &str, target: Option<&str>| {
        for (key, spec) in table {
            out.push(Dependency {
                key: key.clone(),
                section: section.to_owned(),
                target: target.map(str::to_owned),
                place: place(key, spec, dir, root),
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

const GAP: &str = r"(?:\s|//[^\n]*\n|/\*(?s:.*?)\*/)";

static GROUPS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(&format!(r"\buse{GAP}*(?:::{GAP}*)?\{{")).ok());
static TOKENS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(&format!("{GAP}|[A-Za-z_][A-Za-z0-9_]*|::|[{{}},;]")).ok());

fn grouped_uses(code: &str) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    let (Some(groups), Some(tokens)) = (GROUPS.as_ref(), TOKENS.as_ref()) else {
        return found;
    };
    for group in groups.find_iter(code) {
        let mut roots = vec![true];
        let mut starts = true;
        for token in tokens.find_iter(code.get(group.end()..).unwrap_or("")) {
            match token.as_str() {
                "{" => roots.push(starts && roots.last() == Some(&true)),
                "}" => {
                    _ = roots.pop();
                    starts = false;
                    if roots.is_empty() {
                        break;
                    }
                }
                "," => starts = true,
                ";" | "use" => break,
                "::" => {}
                word if word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') => {
                    if starts && roots.last() == Some(&true) {
                        _ = found.insert(word);
                    }
                    starts = word == "r";
                }
                _ => {}
            }
            if token.as_str() == "{" {
                starts = true;
            }
        }
    }
    found
}

fn named_by_features(text: &str) -> BTreeSet<String> {
    let doc = text.parse::<toml::Table>().unwrap_or_default();
    let Some(features) = doc.get("features").and_then(toml::Value::as_table) else {
        return BTreeSet::new();
    };
    let named = features
        .values()
        .filter_map(toml::Value::as_array)
        .flatten()
        .filter_map(toml::Value::as_str);
    named
        .filter_map(|name| {
            if let Some(dependency) = name.strip_prefix("dep:") {
                return Some(dependency.to_owned());
            }
            match name.split_once('/') {
                Some((dependency, _)) => Some(dependency.trim_end_matches('?').to_owned()),
                None => (!features.contains_key(name)).then(|| name.to_owned()),
            }
        })
        .collect()
}

fn lib_name(key: &str) -> String {
    key.replace('-', "_")
}

static WRITTEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"\binclude!\s*[(\[{]\s*concat!\s*[(\[{]\s*env!\s*\(\s*"OUT_DIR"|\binclude_proto!\s*[(\[{]"#,
    )
    .ok()
});

fn path_use(names: &str) -> String {
    format!(r"(?:^|[^A-Za-z0-9_:$]|(?:^|[^A-Za-z0-9_>:]|->):: *)({names})\s*(?:::|(?-u:\b)as\s)")
}

fn used_in<'c>(code: &'c str, names: &str) -> Result<BTreeSet<&'c str>> {
    let path_use = Regex::new(&path_use(names))?;
    let string_use = Regex::new(&format!(r#"=\s*"({names})""#))?;
    let item_use = Regex::new(&format!(
        r"\b(?:use|crate){GAP}+(?:::{GAP}*)?(?:r#)?({names})\b"
    ))?;
    let mut used = BTreeSet::new();
    for regex in [&path_use, &item_use, &string_use] {
        for capture in regex.captures_iter(code) {
            if let Some(m) = capture.get(1) {
                _ = used.insert(m.as_str());
            }
        }
    }
    Ok(used)
}

fn any_of<'n>(names: impl Iterator<Item = &'n String>) -> String {
    let names: Vec<String> = names.map(|name| regex::escape(name)).collect();
    names.join("|")
}

fn written_out_by(name: &str) -> Option<&str> {
    ["_derive", "_derives", "_macro", "_macros"]
        .iter()
        .find_map(|ending| name.strip_suffix(ending))
}

#[derive(Debug, Default)]
pub(crate) struct Analysis {
    pub(crate) findings: Vec<Finding>,
    pub(crate) without_code: Vec<PathBuf>,
    pub(crate) manifests: Vec<PathBuf>,
    pub(crate) walked: Vec<PathBuf>,
    pub(crate) looked_at: Vec<PathBuf>,
}

pub(crate) fn analyze(start: &Path, cwd: &Path) -> Result<Analysis> {
    let Some(root) = manifest_root(start) else {
        return Ok(Analysis::default());
    };
    let shared = workspace_around(&root).unwrap_or_else(|| root.clone());
    let root_text = crate::skipped::text(&shared.join("Cargo.toml")).unwrap_or_default();
    let workspace_ignored = ignored(&root_text);
    let root_doc = root_text.parse::<toml::Table>().unwrap_or_default();
    let packages = members(&root);
    let mut crates: Option<Vec<PathBuf>> = None;
    let mut findings = Vec::new();
    let mut without_code = Vec::new();
    let mut manifests = Vec::new();
    let mut walked = Vec::new();
    for dir in &packages {
        let manifest = dir.join("Cargo.toml");
        let Some(text) = crate::skipped::text(&manifest) else {
            continue;
        };
        let deps = dependencies(&manifest, &text, (&shared, &root_doc));
        if deps.is_empty() {
            continue;
        }
        let skip = ignored(&text);
        let code = Sources::of(dir, &text, &packages, &mut manifests);
        walked.push(dir.clone());
        if code.is_empty() && crate::skipped::unread_so_far().is_empty() {
            without_code.push(dir.clone());
            continue;
        }
        let idents: BTreeMap<String, String> = deps
            .iter()
            .map(|d| (d.key.clone(), lib_name(&d.key)))
            .collect();
        let mut used = used_in(&code, &any_of(idents.values()))?;
        let grouped = grouped_uses(&code);
        used.extend(&grouped);
        let written_out: Vec<&str> = idents
            .values()
            .filter(|ident| used.contains(ident.as_str()))
            .filter_map(|ident| written_out_by(ident))
            .collect();
        used.extend(written_out);
        let is_written = WRITTEN.as_ref().is_some_and(|it| it.is_match(&code));
        let features = named_by_features(&text);
        let rel = manifest
            .strip_prefix(cwd)
            .unwrap_or(&manifest)
            .to_string_lossy()
            .replace('\\', "/");
        let mut reported = BTreeSet::new();
        let mut document = None;
        for dep in &deps {
            let ident = idents.get(&dep.key).map_or("", String::as_str);
            if used.contains(ident)
                || features.contains(&dep.key)
                || skip.contains(&dep.key)
                || workspace_ignored.contains(&dep.key)
            {
                continue;
            }
            if !reported.insert((dep.key.clone(), dep.section.clone(), dep.target.clone())) {
                continue;
            }
            let crates = match dep.place {
                Place::Registry => crates.get_or_insert_with(|| downloaded(&shared)).as_slice(),
                _ => &[],
            };
            let names = library_names(dep, crates);
            let others: Vec<&String> = names.iter().filter(|name| *name != ident).collect();
            if !others.is_empty() {
                let is_grouped = others.iter().any(|name| grouped.contains(name.as_str()));
                if is_grouped || !used_in(&code, &any_of(others.into_iter()))?.is_empty() {
                    continue;
                }
            }
            let is_guess = is_written || names.is_empty();
            let doubt = match dep.place {
                _ if is_written => WRITTEN_BY_BUILD,
                _ if !is_guess => "",
                Place::Registry => NOT_DOWNLOADED,
                _ => " (a guess, the name of its library is not known)",
            };
            let document =
                document.get_or_insert_with(|| toml_edit::Document::parse(text.as_str()).ok());
            let line = line_of(&text, document.as_ref(), dep);
            let section = dep.target.as_ref().map_or_else(
                || dep.section.clone(),
                |t| format!("target.{t}.{}", dep.section),
            );
            findings.push(Finding {
                lang: "rust",
                file: rel.clone(),
                line,
                col: None,
                last_line: line,
                code: "unused-dependency".to_owned(),
                kind: dep.section.clone(),
                name: dep.key.clone(),
                message: format!("unused dependency '{}' in [{section}]{doubt}", dep.key),
                confidence: None,
                is_guess,
            });
        }
    }
    Ok(Analysis {
        findings,
        without_code,
        manifests,
        walked,
        looked_at: packages,
    })
}

pub(crate) fn fix(
    findings: &[Finding],
    roots: &[PathBuf],
    cwd: &Path,
    unsaved: &mut Vec<String>,
) -> Result<usize> {
    let mut by_file: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
    for finding in findings.iter().filter(|finding| !finding.is_guess) {
        by_file
            .entry(finding.file.as_str())
            .or_default()
            .push(finding);
    }
    let mut fixes = Vec::new();
    for (file, list) in by_file {
        let mut removed = 0;
        let path = cwd.join(file);
        let bytes = rasp_write::read(&path)?;
        let text = crate::engine::text_of(&bytes)?;
        if crate::keep::leaves_alone(&path, text, crate::keep::Change::Content) {
            continue;
        }
        let mut doc: toml_edit::DocumentMut = text.parse()?;
        for finding in list {
            let section = finding.message.rsplit('[').next().unwrap_or("");
            let section = section.split(']').next().unwrap_or("");
            let mut item: Option<&mut toml_edit::Item> = Some(doc.as_item_mut());
            for part in split_section(section) {
                item = item.and_then(|i| i.get_mut(part.as_str()));
            }
            if let Some(table) = item.and_then(toml_edit::Item::as_table_like_mut)
                && table.remove(&finding.name).is_some()
            {
                removed += 1;
            }
        }
        let fix = crate::engine::rewritten(&path, &bytes, &doc.to_string())
            .with_context(|| format!("cannot read {}", path.display()))?;
        fixes.push((fix, removed));
    }
    let manifests: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| manifest_root(root))
        .flat_map(|root| members(&root))
        .map(|dir| dir.join("Cargo.toml"))
        .collect();
    let manifests = manifests.iter().map(PathBuf::as_path);
    Ok(super::save(fixes, manifests, unsaved))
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

#[cfg(test)]
mod tests {
    use regex::Regex;
    use regex_syntax::hir::Look;

    use super::path_use;

    #[test]
    fn a_path_is_found_without_a_word_boundary_that_is_slow_in_text_with_accents() {
        let pattern = path_use("serde|regex");
        let looks = regex_syntax::parse(&pattern).unwrap();
        let looks = looks.properties().look_set();
        assert!(looks.contains(Look::WordAscii), "{pattern}");
        assert!(!looks.contains_word_unicode(), "{pattern}");
        let path = Regex::new(&pattern).unwrap();
        for (code, found) in [
            ("// \u{e9}\nserde::de()", true),
            ("use serde as s; // \u{e9}", true),
            ("use serde\u{a0}as s;", true),
            ("use ::serde as s;", true),
            ("serdeas s", false),
            ("serde\u{e9}as s", false),
            ("my_serde::de()", false),
            ("a::serde::de()", false),
            ("serde.de() as u8", false),
        ] {
            assert_eq!(path.is_match(code), found, "{code}");
        }
    }
}
