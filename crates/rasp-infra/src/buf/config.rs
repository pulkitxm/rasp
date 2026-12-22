/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::collections::BTreeMap;

use super::path::{ROOT, contains, extension, normalize, parent, relative};
use super::rules::{Selection, Version, select};
use super::yaml::{Table, parse};

const LINT_KEYS: &[&str] = &[
    "use",
    "except",
    "ignore",
    "ignore_only",
    "enum_zero_value_suffix",
    "rpc_allow_same_request_response",
    "rpc_allow_google_protobuf_empty_requests",
    "rpc_allow_google_protobuf_empty_responses",
    "service_suffix",
    "disable_builtin",
];
const BREAKING_KEYS: &[&str] = &[
    "use",
    "except",
    "ignore",
    "ignore_only",
    "ignore_unstable_packages",
    "disable_builtin",
];

#[derive(Debug, Clone)]
pub(super) struct Lint {
    pub(super) rules: Result<Selection, String>,
    pub(super) ignore: Vec<String>,
    pub(super) comment_ignores: bool,
    pub(super) zero_suffix: String,
    pub(super) service_suffix: String,
    pub(super) allows: Allows,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Allows {
    pub(super) same_request_response: bool,
    pub(super) empty_requests: bool,
    pub(super) empty_responses: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Root {
    pub(super) path: String,
    pub(super) includes: Vec<String>,
    pub(super) excludes: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct Module {
    pub(super) dir: String,
    pub(super) name: String,
    pub(super) roots: Vec<Root>,
    pub(super) lint: Option<Lint>,
}

#[derive(Debug, Clone)]
pub(super) struct Config {
    pub(super) version: Version,
    pub(super) modules: Vec<Module>,
    pub(super) deps: Vec<String>,
    pub(super) plugins: usize,
    pub(super) policies: usize,
}

struct Section<'v> {
    table: Table<'v>,
    module: &'v str,
    strict: bool,
    lenient: bool,
}

fn version(table: &Table<'_>, suggested: &str) -> Result<Version, String> {
    match table.text("version")?.as_str() {
        "" => Err(format!(
            "\"version\" is not set. Please add \"version: {suggested}\""
        )),
        "v1beta1" => Ok(Version::V1Beta1),
        "v1" => Ok(Version::V1),
        "v2" => Ok(Version::V2),
        other => Err(format!("unknown file version: \"{other}\"")),
    }
}

fn checked_paths(paths: &[String], name: &str) -> Result<Vec<String>, String> {
    let mut output = Vec::with_capacity(paths.len());
    for path in paths {
        if path.is_empty() {
            return Err(format!("{name} contained an empty path"));
        }
        output.push(normalize(path)?);
    }
    output.sort();
    for (index, left) in output.iter().enumerate() {
        for right in output.iter().skip(index + 1) {
            if left == right {
                return Err(format!("duplicate {name} \"{left}\""));
            }
            let (outer, inner) = if contains(left, right) {
                (left, right)
            } else if contains(right, left) {
                (right, left)
            } else {
                continue;
            };
            return Err(format!(
                "{name} \"{inner}\" is within {name} \"{outer}\" which is not allowed"
            ));
        }
    }
    Ok(output)
}

fn unique_paths(mut paths: Vec<String>, name: &str) -> Result<Vec<String>, String> {
    paths.sort();
    paths.dedup();
    checked_paths(&paths, name)
}

impl Section<'_> {
    fn paths(&self, field: &str, paths: &[String]) -> Result<Vec<String>, String> {
        let mut output = Vec::new();
        for path in paths {
            let path =
                normalize(path).map_err(|error| format!("{field}: invalid path: {error}"))?;
            match relative(self.module, &path) {
                Some(path) => output.push(path.to_owned()),
                None if self.strict => {
                    let module = self.module;
                    return Err(format!(
                        "{field}: path \"{path}\" is not contained within module directory \"{module}\""
                    ));
                }
                None => {}
            }
        }
        Ok(output)
    }

    fn lint(&self, version: Version) -> Result<Option<Lint>, String> {
        let table = &self.table;
        let raw = table.list("ignore")?;
        for path in &raw {
            let path =
                normalize(path).map_err(|error| format!("lint.ignore: invalid path: {error}"))?;
            if path == self.module {
                return Ok(None);
            }
        }
        let ignore = unique_paths(self.paths("lint.ignore", &raw)?, "ignore")?;
        let mut ignore_only = Vec::new();
        for (id, paths) in table.lists("ignore_only")? {
            let paths = self.paths("lint.ignore_only", &paths)?;
            if !paths.is_empty() {
                ignore_only.push((id, unique_paths(paths, "ignore_only path")?));
            }
        }
        let rules = select(
            version,
            &table.list("use")?,
            &table.list("except")?,
            &ignore_only,
            self.lenient,
        );
        if table.flag("disable_builtin")? {
            return Ok(None);
        }
        let comment_ignores = if version == Version::V2 {
            !table.flag("disallow_comment_ignores")?
        } else {
            table.flag("allow_comment_ignores")?
        };
        let or = |text: String, default: &str| {
            if text.is_empty() {
                default.to_owned()
            } else {
                text
            }
        };
        Ok(Some(Lint {
            rules,
            ignore,
            comment_ignores,
            zero_suffix: or(table.text("enum_zero_value_suffix")?, "_UNSPECIFIED"),
            service_suffix: or(table.text("service_suffix")?, "Service"),
            allows: Allows {
                same_request_response: table.flag("rpc_allow_same_request_response")?,
                empty_requests: table.flag("rpc_allow_google_protobuf_empty_requests")?,
                empty_responses: table.flag("rpc_allow_google_protobuf_empty_responses")?,
            },
        }))
    }
}

fn lint_table<'v>(owner: &Table<'v>, version: Version) -> Result<Table<'v>, String> {
    let extra = if version == Version::V2 {
        "disallow_comment_ignores"
    } else {
        "allow_comment_ignores"
    };
    let known: Vec<&str> = LINT_KEYS.iter().copied().chain([extra]).collect();
    owner.table("breaking")?.only(BREAKING_KEYS)?;
    owner.table("lint")?.only(&known)
}

fn check_name(name: &str) -> Result<(), String> {
    let parts: Vec<&str> = name.split('/').map(str::trim).collect();
    if name.is_empty() || (parts.len() == 3 && parts.iter().all(|part| !part.is_empty())) {
        return Ok(());
    }
    Err(format!(
        "invalid full name \"{name}\": must be in the form registry/owner/name"
    ))
}

fn split_roots(roots: &[String], excludes: &[String]) -> Result<Vec<Root>, String> {
    let default = [ROOT.to_owned()];
    let roots = checked_paths(if roots.is_empty() { &default } else { roots }, "root")?;
    let mut by_root: BTreeMap<&str, Vec<String>> = roots
        .iter()
        .map(|root| (root.as_str(), Vec::new()))
        .collect();
    for exclude in checked_paths(excludes, "exclude")? {
        if extension(&exclude) == ".proto" {
            return Err(format!(
                "excludes can only be directories but file \"{exclude}\" discovered"
            ));
        }
        if by_root.contains_key(exclude.as_str()) {
            return Err(format!(
                "\"{exclude}\" is both a root and exclude, which means the entire root is excluded, which is not valid"
            ));
        }
        let owner = by_root
            .iter_mut()
            .find_map(|(root, list)| Some((relative(root, &exclude)?.to_owned(), list)));
        let Some((path, list)) = owner else {
            return Err(format!(
                "exclude \"{exclude}\" is not contained in any root, which is not valid"
            ));
        };
        list.push(path);
    }
    Ok(by_root
        .into_iter()
        .map(|(path, excludes)| Root {
            path: path.to_owned(),
            includes: Vec::new(),
            excludes,
        })
        .collect())
}

fn read_early(table: Table<'_>, version: Version) -> Result<Config, String> {
    let table = table.only(&["version", "name", "deps", "build", "lint", "breaking"])?;
    let name = table.text("name")?;
    check_name(&name)?;
    let build = table.table("build")?.only(&["roots", "excludes"])?;
    let roots = build.list("roots")?;
    if version == Version::V1 && !roots.is_empty() {
        return Err(format!(
            "build.roots cannot be set on version v1: [{}]",
            roots.join(" ")
        ));
    }
    let section = Section {
        table: lint_table(&table, version)?,
        module: ROOT,
        strict: true,
        lenient: false,
    };
    Ok(Config {
        version,
        modules: vec![Module {
            dir: ROOT.to_owned(),
            name,
            roots: split_roots(&roots, &build.list("excludes")?)?,
            lint: section.lint(version)?,
        }],
        deps: table.list("deps")?,
        plugins: 0,
        policies: 0,
    })
}

fn module_paths(table: &Table<'_>, dir: &str) -> Result<Root, String> {
    let inside = |kind: &str, path: &str| {
        if path == dir {
            return Err(format!(
                "{kind} path \"{path}\" is equal to module directory \"{dir}\""
            ));
        }
        relative(dir, path).map(str::to_owned).ok_or_else(|| {
            format!("{kind} path \"{path}\" does not reside within module directory \"{dir}\"")
        })
    };
    let includes = checked_paths(&table.list("includes")?, "include")?;
    let mut inner = Vec::new();
    for include in &includes {
        inner.push(inside("include", include)?);
        if extension(include) == ".proto" {
            return Err(format!(
                "includes can only be directories but file \"{include}\" discovered"
            ));
        }
    }
    let mut excludes = Vec::new();
    for exclude in table.list("excludes")? {
        let exclude =
            normalize(&exclude).map_err(|error| format!("invalid exclude path: {error}"))?;
        let path = inside("exclude", &exclude)?;
        if includes.contains(&exclude) {
            return Err(format!(
                "\"{exclude}\" is both an include path and an exclude path"
            ));
        }
        if let Some(include) = includes.iter().find(|include| contains(&exclude, include)) {
            return Err(format!(
                "\"{include}\" (an include path) is a subdirectory of \"{exclude}\" (an exclude path)"
            ));
        }
        if !includes.is_empty() && !includes.iter().any(|include| contains(include, &exclude)) {
            return Err(format!(
                "include paths are specified but \"{exclude}\" is not contained within any of them"
            ));
        }
        excludes.push(path);
    }
    let checked = split_roots(&[], &excludes)?.pop();
    Ok(Root {
        path: ROOT.to_owned(),
        includes: inner,
        excludes: checked.map_or_default(|root| root.excludes),
    })
}

fn read_v2(table: Table<'_>) -> Result<Config, String> {
    let table = table.only(&[
        "version", "name", "modules", "deps", "lint", "breaking", "plugins", "policies",
    ])?;
    let name = table.text("name")?;
    check_name(&name)?;
    let items = table.items("modules")?;
    if !items.is_empty() && !name.is_empty() {
        return Err("top-level name key cannot be specified if modules are specified, you must specify the name on each individual module, the top-level name key is only for the default case where you have one module at path \".\".".to_owned());
    }
    let mut modules = Vec::new();
    let lenient = !table.items("plugins")?.is_empty();
    let whole = Section {
        table: lint_table(&table, Version::V2)?,
        module: ROOT,
        strict: false,
        lenient,
    };
    if !whole.table.is_empty() {
        whole.lint(Version::V2)?;
    }
    for item in items {
        let item = Table::new("modules", item)?
            .only(&["path", "name", "includes", "excludes", "lint", "breaking"])?;
        let path = item.text("path")?;
        let dir = normalize(if path.is_empty() { ROOT } else { &path })
            .map_err(|error| format!("invalid module path: {error}"))?;
        let name = item.text("name")?;
        check_name(&name)?;
        let root = module_paths(&item, &dir)?;
        let own = lint_table(&item, Version::V2)?;
        let strict = !own.is_empty();
        let section = Section {
            table: if strict {
                own
            } else {
                lint_table(&table, Version::V2)?
            },
            module: &dir,
            strict,
            lenient,
        };
        let lint = section.lint(Version::V2)?;
        modules.push(Module {
            dir,
            name,
            roots: vec![root],
            lint,
        });
    }
    if modules.is_empty() {
        modules.push(Module {
            dir: ROOT.to_owned(),
            name,
            roots: split_roots(&[], &[])?,
            lint: whole.lint(Version::V2)?,
        });
    }
    Ok(Config {
        version: Version::V2,
        modules,
        deps: table.list("deps")?,
        plugins: table.items("plugins")?.len(),
        policies: table.items("policies")?.len(),
    })
}

fn has_no_document(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim);
    !text.is_empty() && lines.all(|line| line.is_empty() || line.starts_with('#'))
}

pub(super) fn read(text: &str) -> Result<Config, String> {
    let value = parse(text).map_err(|error| format!("yaml: {error}"))?;
    if value.is_null() && has_no_document(text) {
        return Err("EOF".to_owned());
    }
    let table = Table::new("buf.yaml", &value)?;
    match version(&table, "v2")? {
        Version::V2 => read_v2(table),
        early => read_early(table, early),
    }
}

pub(super) fn default() -> Result<Config, String> {
    read("version: v1\n")
}

pub(super) fn read_work(text: &str) -> Result<Vec<String>, String> {
    let value = parse(text).map_err(|error| format!("yaml: {error}"))?;
    if value.is_null() && has_no_document(text) {
        return Err("EOF".to_owned());
    }
    let table = Table::new("buf.work.yaml", &value)?;
    if version(&table, "v1")? != Version::V1 {
        return Err("only v1 is supported for buf.work.yaml files".to_owned());
    }
    let table = table.only(&["version", "directories"])?;
    let raw = table.list("directories")?;
    if raw.is_empty() {
        return Err("directories is empty".to_owned());
    }
    let mut dirs = Vec::new();
    for path in &raw {
        let dir =
            normalize(path).map_err(|error| format!("directory \"{path}\" is invalid: {error}"))?;
        if dirs.contains(&dir) {
            return Err(format!("directory \"{path}\" is listed more than once"));
        }
        if dir == ROOT {
            return Err("directory \".\" is listed, it is not valid to have \".\" as a workspace directory, as this is no different than not having a workspace at all, see https://buf.build/docs/reference/workspaces/#directories for more details".to_owned());
        }
        dirs.push(dir);
    }
    dirs.sort();
    for dir in &dirs {
        if let Some(outer) = dirs
            .iter()
            .find(|outer| contains(outer, parent(dir)) && *outer != dir)
        {
            return Err(format!(
                "directory \"{outer}\" contains directory \"{dir}\""
            ));
        }
    }
    Ok(dirs)
}
