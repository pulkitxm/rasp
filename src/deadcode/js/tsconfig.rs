use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use super::super::glob::{Patterns, absolute};

#[derive(Debug, Default, Clone)]
struct Options {
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    files: Option<Vec<String>>,
    out: Option<String>,
    source: Option<String>,
}

fn read(path: &Path) -> Option<Json> {
    let text = crate::skipped::text(path)?;
    parsed(path, &text)
}

pub(super) fn parsed(path: &Path, text: &str) -> Option<Json> {
    let value = crate::deep_json::from_str(text);
    if value.is_err() && holds_only_comments(text) {
        return None;
    }
    crate::skipped::parsed(path, text, value)
}

fn holds_only_comments(text: &str) -> bool {
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let after = if let Some(line) = rest.strip_prefix("//") {
            line.split_once('\n').map_or("", |(_, after)| after)
        } else if let Some((_, after)) = rest
            .strip_prefix("/*")
            .and_then(|comment| comment.split_once("*/"))
        {
            after
        } else {
            return false;
        };
        rest = after.trim_start();
    }
    true
}

fn extended(dir: &Path, specifier: &str) -> Option<PathBuf> {
    let found = |path: PathBuf| {
        [
            path.clone(),
            PathBuf::from(format!("{}.json", path.display())),
            path.join("tsconfig.json"),
        ]
        .into_iter()
        .find(|candidate| rasp_write::is_there(candidate))
    };
    if specifier.starts_with('.') || Path::new(specifier).is_absolute() {
        return found(dir.join(specifier));
    }
    dir.ancestors()
        .find_map(|parent| found(parent.join("node_modules").join(specifier)))
}

fn parents(value: &Json) -> Vec<&str> {
    match value.get("extends") {
        Some(Json::String(one)) => vec![one.as_str()],
        Some(Json::Array(many)) => many.iter().filter_map(Json::as_str).collect(),
        _ => Vec::new(),
    }
}

pub(super) fn chain(path: &Path) -> Vec<Json> {
    let real = |path: &Path| dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut paths = vec![real(path)];
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(path) = paths.get(at).cloned() {
        at += 1;
        let text = crate::skipped::text(&path).unwrap_or_default();
        let Ok(value) = crate::deep_json::from_str::<Json>(text.trim_start_matches('\u{feff}'))
        else {
            continue;
        };
        let dir = path.parent().unwrap_or(&path);
        for parent in parents(&value) {
            if let Some(parent) = extended(dir, parent).map(|path| real(&path))
                && !paths.contains(&parent)
            {
                paths.push(parent);
            }
        }
        out.push(value);
    }
    out
}

pub(super) fn forbids_unused_names(path: &Path) -> bool {
    chain(path)
        .iter()
        .find_map(|config| config.pointer("/compilerOptions/noUnusedLocals"))
        .and_then(Json::as_bool)
        .unwrap_or_default()
}

fn load(path: &Path, seen: &mut HashSet<PathBuf>) -> Options {
    let mut options = Options::default();
    let path = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (Some(value), Some(dir), true) = (read(&path), path.parent(), seen.insert(path.clone()))
    else {
        return options;
    };
    for parent in parents(&value) {
        if let Some(parent) = extended(dir, parent) {
            let inherited = load(&parent, seen);
            options.include = inherited.include.or(options.include);
            options.exclude = inherited.exclude.or(options.exclude);
            options.files = inherited.files.or(options.files);
            options.out = inherited.out.or(options.out);
            options.source = inherited.source.or(options.source);
        }
    }
    let list = |key: &str| {
        value.get(key).and_then(Json::as_array).map(|items| {
            items
                .iter()
                .filter_map(Json::as_str)
                .map(|item| absolute(dir, item))
                .collect::<Vec<_>>()
        })
    };
    options.include = list("include").or(options.include);
    options.exclude = list("exclude").or(options.exclude);
    options.files = list("files").or(options.files);
    let folder = |pointer: &str| {
        let folder = value.pointer(pointer).and_then(Json::as_str)?;
        Some(absolute(dir, folder))
    };
    options.out = folder("/compilerOptions/outDir").or(options.out);
    options.source = folder("/compilerOptions/rootDir").or(options.source);
    options
}

pub(crate) fn included(root: &Path, dir: &Path) -> Option<Patterns> {
    let path = dir.join("tsconfig.json");
    if !rasp_write::is_there(&path) {
        return None;
    }
    let options = load(&path, &mut HashSet::new());
    let mut set = Patterns::default();
    let mut add = |sign: &str, path: &str| {
        let rel = super::rel_path(root, Path::new(path));
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        if name.contains(['*', '?', '.']) {
            set.add(&format!("{sign}{rel}"));
        } else {
            let rel = if rel.is_empty() {
                rel
            } else {
                format!("{rel}/")
            };
            set.add(&format!("{sign}{rel}**/*"));
        }
    };
    options.files.iter().flatten().for_each(|p| add("", p));
    if options.include.is_none() && options.files.is_none() {
        add("", &format!("{}/**/*", dir.display()));
    }
    options.include.iter().flatten().for_each(|p| add("", p));
    options.exclude.iter().flatten().for_each(|p| add("!", p));
    options
        .out
        .iter()
        .filter(|p| Path::new(p) != dir)
        .for_each(|p| add("!", p));
    Some(set)
}

pub(crate) fn folders(dir: &Path) -> Option<(String, Option<String>)> {
    let options = load(&dir.join("tsconfig.json"), &mut HashSet::new());
    let rel = |path: String| {
        let path = match path.split_once("${configDir}") {
            Some((_, rest)) => absolute(dir, rest.trim_start_matches(['/', '\\'])),
            None => path,
        };
        super::rel_path(dir, Path::new(&path))
    };
    let out = rel(options.out?);
    let source = options.source.map(rel).filter(|path| *path != out);
    (!Path::new(&out).is_absolute()).then_some((out, source))
}
