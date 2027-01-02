use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value as Json;
use serde_yaml_ng::Value as Yaml;

use super::code::{self, LONGEST, Language, Marks};
use super::{Mentions, Way};

const SWIFT: Language = Language {
    comment: "//",
    marks: Marks::Swift,
    sites: &["path", "relativeToRoot", "relativeToManifest"],
    doubts: &["package"],
};

const GRADLE: Language = Language {
    comment: "//",
    marks: Marks::Dollar,
    sites: &["includeBuild", "projectDir"],
    doubts: &["includeBuild", "projectDir"],
};

const RUBY: Language = Language {
    comment: "#",
    marks: Marks::Ruby,
    sites: &["path"],
    doubts: &[],
};

const ZIG: Language = Language {
    comment: "//",
    marks: Marks::None,
    sites: &["path"],
    doubts: &[],
};

#[derive(Debug, Clone, Copy)]
pub(super) enum Format {
    Code(Language),
    Node,
    Pnpm,
    TypeScript,
    Pyright,
    Neon,
    Deno,
    Cargo,
    CargoConfig,
    Go,
    Dart,
    Maven,
    Composer,
    Python,
    Requirements,
    DotNet,
    Solution,
    CMake,
    Make,
    Words,
    Xcode,
    Yaml,
}

const BY_NAME: [(&str, Format); 36] = [
    ("Package.swift", Format::Code(SWIFT)),
    ("Project.swift", Format::Code(SWIFT)),
    ("Workspace.swift", Format::Code(SWIFT)),
    ("Gemfile", Format::Code(RUBY)),
    ("gems.rb", Format::Code(RUBY)),
    ("Podfile", Format::Code(RUBY)),
    ("mix.exs", Format::Code(RUBY)),
    ("build.zig.zon", Format::Code(ZIG)),
    ("package.json", Format::Node),
    ("pnpm-workspace.yaml", Format::Pnpm),
    ("deno.json", Format::Deno),
    ("deno.jsonc", Format::Deno),
    ("Cargo.toml", Format::Cargo),
    ("go.mod", Format::Go),
    ("go.work", Format::Go),
    ("pubspec.yaml", Format::Dart),
    ("pubspec_overrides.yaml", Format::Dart),
    ("pom.xml", Format::Maven),
    ("composer.json", Format::Composer),
    ("pyproject.toml", Format::Python),
    ("Pipfile", Format::Python),
    ("pixi.toml", Format::Python),
    ("CMakeLists.txt", Format::CMake),
    ("Makefile", Format::Make),
    ("makefile", Format::Make),
    ("GNUmakefile", Format::Make),
    ("cabal.project", Format::Words),
    ("stack.yaml", Format::Yaml),
    ("project.pbxproj", Format::Xcode),
    ("contents.xcworkspacedata", Format::Xcode),
    ("project.yml", Format::Yaml),
    ("project.yaml", Format::Yaml),
    ("pyrightconfig.json", Format::Pyright),
    ("phpstan.neon", Format::Neon),
    ("phpstan.neon.dist", Format::Neon),
    ("phpstan.dist.neon", Format::Neon),
];

const BY_END: [(&str, Format); 12] = [
    (".gradle", Format::Code(GRADLE)),
    (".gradle.kts", Format::Code(GRADLE)),
    (".csproj", Format::DotNet),
    (".fsproj", Format::DotNet),
    (".vbproj", Format::DotNet),
    (".vcxproj", Format::DotNet),
    (".props", Format::DotNet),
    (".targets", Format::DotNet),
    (".slnx", Format::DotNet),
    (".sln", Format::Solution),
    (".cmake", Format::CMake),
    (".mk", Format::Make),
];

const fn sign(name: &str) -> u128 {
    match name.as_bytes() {
        [.., third, second, last] => {
            let mixed = third
                .wrapping_mul(17)
                .wrapping_add(second.wrapping_mul(21))
                .wrapping_add(*last);
            1 << (mixed & 127)
        }
        _ => 0,
    }
}

const fn signs(mut known: &[(&str, Format)]) -> u128 {
    let mut found = 0;
    while let [(name, _), others @ ..] = known {
        found |= sign(name);
        known = others;
    }
    found
}

const SIGNS_OF_NAMES: u128 = signs(&BY_NAME);

const SIGNS_OF_ENDS: u128 = signs(&BY_END);

const SIGNS: u128 = SIGNS_OF_NAMES
    | SIGNS_OF_ENDS
    | sign("config")
    | sign("config.toml")
    | sign(".json")
    | sign(".txt")
    | sign(".in");

impl Format {
    pub(super) const fn names_its_own_kind(self) -> bool {
        matches!(
            self,
            Self::TypeScript
                | Self::Pyright
                | Self::Neon
                | Self::Requirements
                | Self::Make
                | Self::DotNet
                | Self::CMake
        )
    }
}

pub(super) fn format_of(path: &str) -> Option<Format> {
    let sign = sign(path);
    if SIGNS & sign == 0 {
        return None;
    }
    let is_between = |byte: &u8| matches!(byte, b'/' | b'\\');
    let start = path.as_bytes().iter().rposition(is_between);
    let name = path.get(start.map_or(0, |at| at + 1)..)?;
    if matches!(name, "config.toml" | "config") {
        let folder = path.get(..start?)?;
        let is_of_cargo = folder.rsplit(['/', '\\']).next() == Some(".cargo");
        return is_of_cargo.then_some(Format::CargoConfig);
    }
    if SIGNS_OF_NAMES & sign != 0
        && let Some((_, format)) = BY_NAME.iter().find(|(known, _)| *known == name)
    {
        return Some(*format);
    }
    let end = name.rsplit_once('.').map(|(_, end)| end);
    if end == Some("json") {
        let is_settings = name.starts_with("tsconfig") || name.starts_with("jsconfig");
        return is_settings.then_some(Format::TypeScript);
    }
    if matches!(end, Some("txt" | "in")) {
        let folder = path.get(..start.unwrap_or_default()).unwrap_or_default();
        let is_list = name.contains("requirements")
            || name.contains("constraints")
            || folder.rsplit(['/', '\\']).next() == Some("requirements");
        return is_list.then_some(Format::Requirements);
    }
    if SIGNS_OF_ENDS & sign == 0 {
        return None;
    }
    let ends = BY_END.iter();
    let mut ends = ends.filter(|(known, _)| name.ends_with(known));
    ends.next().map(|(_, format)| *format)
}

pub(super) fn leads_out(format: Format, text: &str, depth: usize) -> bool {
    matches!(format, Format::TypeScript) && extends_a_package(text) || names_a_place(text, depth)
}

fn extends_a_package(text: &str) -> bool {
    let after = |at: usize| text.get(at..).unwrap_or_default();
    memchr::memmem::find_iter(text.as_bytes(), "\"extends\"").any(|at| {
        let value =
            after(at + "\"extends\"".len()).trim_start_matches([':', ' ', '\t', '\r', '\n']);
        let is_a_path = ["\".", "\"/"].iter().any(|start| value.starts_with(start));
        !is_a_path
    })
}

fn names_a_place(text: &str, depth: usize) -> bool {
    let text = text.as_bytes();
    let before = |at: usize| text.get(..at).unwrap_or_default();
    let is_a_start = |at: usize| match before(at) {
        [.., b'"' | b'\'' | b'~' | b' '] => true,
        [start @ .., b':'] => {
            ["file", "link", "portal"]
                .iter()
                .any(|protocol| start.ends_with(protocol.as_bytes()))
                || matches!(start, [.., b'"' | b'\'' | b' ' | b':', drive] if drive.is_ascii_alphabetic())
        }
        _ => false,
    };
    memchr::memmem::find_iter(text, "..").nth(depth).is_some()
        || memchr::memmem::find(text, b"{root:parent").is_some()
        || memchr::memchr2_iter(b'/', b'\\', text).any(is_a_start)
}

impl Format {
    pub(super) const fn needs_a_sign(self) -> bool {
        !matches!(
            self,
            Self::Code(_) | Self::Maven | Self::CMake | Self::DotNet
        )
    }
}

pub(super) fn read(format: Format, text: &str, found: &mut Mentions) {
    let understood = match format {
        Format::Code(language) => {
            beside(text, found);
            code::read(text, language, found);
            Some(())
        }
        Format::Maven => {
            maven(text, found);
            Some(())
        }
        Format::CMake => {
            cmake(text, found);
            Some(())
        }
        Format::DotNet => {
            dot_net(text, found);
            Some(())
        }
        Format::Go => Some(()),
        _ if !found.is_outside && !leads_out(format, text, found.depth) => Some(()),
        Format::Node => parsed(text).map(|json| node(&json, found)),
        Format::Pnpm => yaml(text).map(|yaml| pnpm_of_its_own(&yaml, found)),
        Format::TypeScript => parsed(text).map(|json| type_script(&json, found)),
        Format::Pyright => parsed(text).map(|json| pyright(&json, found)),
        Format::Neon => {
            neon(text, found);
            Some(())
        }
        Format::Deno => parsed(text).map(|json| every_json(&json, &mut |path| script(path, found))),
        Format::CargoConfig => tables(text).map(|table| patched(&table, found)),
        Format::Cargo | Format::Python => tables(text).map(|table| toml_paths(&table, found)),
        Format::Dart | Format::Yaml => yaml(text).map(|yaml| yaml_paths(&yaml, found)),
        Format::Composer => parsed(text).map(|json| composer(&json, found)),
        Format::Requirements => {
            requirements(text, found);
            Some(())
        }
        Format::Solution => {
            for part in text.split('"').filter(|part| part.contains("..")) {
                found.project(&part.replace('\\', "/"));
            }
            Some(())
        }
        Format::Make => {
            make(text, found);
            Some(())
        }
        Format::Words => {
            words(text, found);
            Some(())
        }
        Format::Xcode => {
            xcode(text, found);
            Some(())
        }
    };
    if understood.is_none() {
        found.is_broken = true;
    }
}

fn beside(text: &str, found: &mut Mentions) {
    let lines = text.lines().map(str::trim_start);
    for line in lines.filter(|line| line.starts_with("includeFlat")) {
        let names = line.split(['"', '\'']).skip(1).step_by(2);
        names.for_each(|name| found.sure(&format!("../{name}")));
    }
    let mut parts: Vec<&str> = text.split("in_umbrella: true").collect();
    _ = parts.pop();
    for (_, name) in parts.iter().filter_map(|part| part.rsplit_once("{:")) {
        let name = name.split([',', ' ']).next().unwrap_or(name);
        found.sure(&format!("../{name}"));
    }
}

fn parsed(text: &str) -> Option<Json> {
    crate::lenient_json::parse(text)
}

fn tables(text: &str) -> Option<toml::Table> {
    text.parse().ok()
}

fn yaml(text: &str) -> Option<Yaml> {
    serde_yaml_ng::from_str(text).ok()
}

fn every_json(value: &Json, look: &mut impl FnMut(&str)) {
    match value {
        Json::String(text) => look(text),
        Json::Array(values) => values.iter().for_each(|value| every_json(value, look)),
        Json::Object(values) => values.values().for_each(|value| every_json(value, look)),
        Json::Null | Json::Bool(_) | Json::Number(_) => {}
    }
}

fn every_yaml(value: &Yaml, look: &mut impl FnMut(&str)) {
    match value {
        Yaml::String(text) => look(text),
        Yaml::Sequence(values) => values.iter().for_each(|value| every_yaml(value, look)),
        Yaml::Mapping(values) => values.values().for_each(|value| every_yaml(value, look)),
        Yaml::Tagged(tagged) => every_yaml(&tagged.value, look),
        Yaml::Null | Yaml::Bool(_) | Yaml::Number(_) => {}
    }
}

fn unescaped(text: &str) -> String {
    text.replace("%20", " ")
        .replace("%40", "@")
        .replace("%3A", ":")
}

fn of_node(wanted: &str, found: &mut Mentions) {
    for protocol in ["file:", "link:", "portal:"] {
        if let Some(path) = wanted.strip_prefix(protocol) {
            let path = path.trim_start_matches("//");
            found.first_of(&[path.to_owned(), unescaped(path)]);
            return;
        }
    }
    if let Some(patch) = wanted.strip_prefix("patch:") {
        for part in patch.split(['#', '&']).skip(1) {
            let part = part.split("::").next().unwrap_or(part);
            let path = part.strip_prefix("optional!").unwrap_or(part);
            let path = unescaped(path.trim_start_matches('~').trim_start_matches('/'));
            found.sure_of_the_top(&path, part.starts_with('~') || part.contains("!~"));
        }
        return;
    }
    let path = wanted.strip_prefix("workspace:").unwrap_or(wanted);
    if path.starts_with('.') || path.starts_with('/') {
        found.sure(path);
    }
}

const PARTS_OF_ALL: [&str; 7] = [
    "patchedDependencies",
    "overrides",
    "resolutions",
    "pnpm",
    "catalog",
    "catalogs",
    "workspaces",
];

pub(super) const PARTS_OF_NODE: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

fn asked_for<'a>(json: &'a Json, name: &str) -> Option<&'a str> {
    let mut parts = PARTS_OF_NODE.iter();
    parts.find_map(|part| json.get(part)?.get(name)?.as_str())
}

pub(super) fn node_for_all(json: &Json, needs_any: bool, found: &mut Mentions) {
    for part in PARTS_OF_ALL {
        let Some(value) = json.get(part) else {
            continue;
        };
        if part == "patchedDependencies" {
            every_json(value, &mut |path| found.sure(path));
            continue;
        }
        every_json(value, &mut |wanted| {
            if part == "workspaces" && !wanted.contains(':') {
                found.seen(wanted);
            } else if needs_any {
                let named = wanted.strip_prefix('$');
                let named = named.and_then(|name| asked_for(json, name));
                of_node(named.unwrap_or(wanted), found);
            }
        });
        if let Some(patches) = value.get("patchedDependencies") {
            every_json(patches, &mut |path| found.sure(path));
        }
    }
}

pub(super) fn node_for_users(json: &Json, needs: &BTreeSet<String>, found: &mut Mentions) {
    for part in PARTS_OF_NODE {
        let all = json.get(part).and_then(Json::as_object);
        for (name, wanted) in all.into_iter().flatten() {
            if needs.contains(name) {
                every_json(wanted, &mut |wanted| of_node(wanted, found));
            }
        }
    }
}

pub(super) fn patch_folder(text: &str) -> Option<String> {
    if !text.contains("patch-package") {
        return None;
    }
    let named = text.split_once("--patch-dir").map(|(_, rest)| {
        rest.trim_start_matches(['=', ' '])
            .split(['"', ' ', '\\', '&', ';'])
            .next()
            .unwrap_or_default()
            .to_owned()
    });
    Some(named.unwrap_or_else(|| "patches".to_owned()))
}

fn node(json: &Json, found: &mut Mentions) {
    node_for_all(json, true, found);
    for field in PARTS_OF_NODE {
        if let Some(wanted) = json.get(field) {
            every_json(wanted, &mut |wanted| of_node(wanted, found));
        }
    }
}

fn pnpm(yaml: &Yaml, needs_any: bool, found: &mut Mentions) {
    for part in PARTS_OF_ALL {
        let Some(value) = yaml.get(part) else {
            continue;
        };
        if part == "patchedDependencies" {
            every_yaml(value, &mut |path| found.sure(path));
        } else if needs_any {
            every_yaml(value, &mut |wanted| of_node(wanted, found));
        }
    }
}

pub(super) fn members_of_node(folder: &Path) -> Vec<String> {
    let text = |name: &str| super::read(&folder.join(name));
    let mut members = Vec::new();
    if let Some(json) = text("package.json").and_then(|text| parsed(&text))
        && let Some(workspaces) = json.get("workspaces")
    {
        every_json(workspaces, &mut |member| members.push(member.to_owned()));
    }
    if let Some(yaml) = text("pnpm-workspace.yaml").and_then(|text| yaml(&text))
        && let Some(packages) = yaml.get("packages")
    {
        every_yaml(packages, &mut |member| members.push(member.to_owned()));
    }
    members
}

fn pnpm_of_its_own(yaml: &Yaml, found: &mut Mentions) {
    pnpm(yaml, true, found);
    if let Some(packages) = yaml.get("packages") {
        every_yaml(packages, &mut |path| found.seen(path));
    }
}

pub(super) fn pnpm_for_all(text: &str, needs_any: bool, found: &mut Mentions) {
    match yaml(text) {
        Some(yaml) => pnpm(&yaml, needs_any, found),
        None => found.is_broken = true,
    }
}

fn script(path: &str, found: &mut Mentions) {
    let is_script = [".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs"]
        .iter()
        .any(|end| path.ends_with(end));
    let is_plain = !path.ends_with(".d.ts") && !path.contains('*');
    if path.starts_with("..") && is_script && is_plain {
        found.project(path);
    } else {
        found.seen(path);
    }
}

fn package_in(path: &str) -> &str {
    let mut ends = path.match_indices('/').map(|(at, _)| at);
    let end = if path.starts_with('@') {
        ends.nth(1)
    } else {
        ends.next()
    };
    end.and_then(|end| path.get(..end)).unwrap_or(path)
}

fn in_packages(path: &str) -> Vec<String> {
    let file = format!("node_modules/{path}");
    let package = format!("node_modules/{}", package_in(path));
    vec![format!("{file}.json"), file, package]
}

fn pyright(json: &Json, found: &mut Mentions) {
    if let Some(path) = json.get("extends").and_then(Json::as_str) {
        found.sure(path);
    }
}

const LISTS_OF_PHPSTAN: [&str; 6] = [
    "includes",
    "bootstrapFiles",
    "paths",
    "scanDirectories",
    "scanFiles",
    "stubFiles",
];

fn in_the_task(path: &str, is_outside: bool) -> Option<&str> {
    const DEPTH_OF_PHPSTAN: usize = 3;
    let (rest, steps_up) = if let Some(rest) = path.strip_prefix("%currentWorkingDirectory%") {
        (rest, 0)
    } else if let Some(rest) = path.strip_prefix("%rootDir%") {
        (rest, DEPTH_OF_PHPSTAN)
    } else {
        return Some(path);
    };
    let mut rest = rest.trim_start_matches('/');
    for _ in 0..steps_up {
        rest = rest.strip_prefix("..")?.trim_start_matches('/');
    }
    (!is_outside).then_some(rest)
}

fn neon(text: &str, found: &mut Mentions) {
    let mut is_a_list = false;
    let mut is_open = false;
    for line in text.lines() {
        let line = line.split(" #").next().unwrap_or(line);
        let inner = line.trim();
        if inner.is_empty() || inner.starts_with('#') {
            continue;
        }
        let is_at_the_start = !line.starts_with([' ', '\t']);
        let list = inner.split_once(':').filter(|(name, _)| {
            !is_open && LISTS_OF_PHPSTAN.contains(name) && is_at_the_start == (*name == "includes")
        });
        let named = if let Some((_, list)) = list {
            is_a_list = true;
            list
        } else if is_open {
            inner
        } else if let Some(one) = inner.strip_prefix('-').filter(|_| is_a_list) {
            one
        } else {
            is_a_list = false;
            continue;
        };
        is_open = (is_open || named.trim_start().starts_with('[')) && !named.contains(']');
        for path in named.trim_matches([' ', '\t', '[', ']']).split(',') {
            let path = path.trim().trim_matches(['"', '\'']);
            let path = in_the_task(path, found.is_outside).unwrap_or_default();
            let is_installed = path.split(['/', '\\']).any(|part| part == "vendor");
            if !path.is_empty() && !is_installed {
                found.sure(path);
            }
        }
    }
}

fn type_script(json: &Json, found: &mut Mentions) {
    if let Some(extends) = json.get("extends") {
        every_json(extends, &mut |path| {
            if path.starts_with('.') || path.starts_with('/') {
                let paths = [format!("{path}.json"), path.to_owned()];
                let is_whole = path.rsplit_once('.').is_some_and(|(_, end)| end == "json");
                found.first_of(paths.get(usize::from(is_whole)..).unwrap_or_default());
            } else if !path.is_empty() {
                found.add(vec![in_packages(path)], Way::Top, false);
            }
        });
    }
    let references = json.get("references").and_then(Json::as_array);
    let references = references.filter(|_| !found.is_outside);
    for reference in references.into_iter().flatten() {
        if let Some(path) = reference.get("path").and_then(Json::as_str) {
            found.project(path);
        }
    }
    for part in ["include", "files"] {
        if let Some(paths) = json.get(part) {
            every_json(paths, &mut |path| script(path, found));
        }
    }
    let Some(options) = json.get("compilerOptions") else {
        return;
    };
    for part in ["rootDirs", "typeRoots"] {
        if let Some(paths) = options.get(part) {
            every_json(paths, &mut |path| found.seen(path));
        }
    }
    let base = options.get("baseUrl").and_then(Json::as_str);
    if let Some(base) = base.filter(|base| found.is_outside || base.contains("..")) {
        found.base(base);
    }
    let base = base.unwrap_or(".");
    let aliases = options.get("paths").and_then(Json::as_object);
    for (alias, targets) in aliases.into_iter().flatten() {
        let (alias, end) = alias.split_once('*').unwrap_or((alias, ""));
        every_json(targets, &mut |path| {
            let path = format!("{base}/{path}");
            let has_star = path.contains('*') && !path.ends_with("/*");
            if found.is_outside || has_star {
                found.alias(alias, end, &path);
            } else {
                found.seen(&path);
            }
        });
    }
}

fn toml_paths(table: &toml::Table, found: &mut Mentions) {
    for (name, value) in table {
        found.seen(name);
        toml_path(name, value, found);
    }
}

const WRITTEN_BY_TOOLS: [&str; 9] = [
    "build-dir",
    "cache-dir",
    "cache_dir",
    "data_file",
    "directory",
    "output",
    "output_dir",
    "root",
    "target-dir",
];

pub(super) fn toml_path(name: &str, value: &toml::Value, found: &mut Mentions) {
    match value {
        toml::Value::String(text) if matches!(name, "path" | "file") => found.sure(text),
        toml::Value::String(text) => match text.split_once("file:") {
            Some((_, path)) => found.sure(&of_python(path)),
            None if WRITTEN_BY_TOOLS.contains(&name) => {}
            None => match text.split_once(" @ ") {
                Some((_, path)) if path.contains("{root") => found.sure(&of_python(path)),
                _ => found.seen(text),
            },
        },
        toml::Value::Array(values) => {
            for value in values {
                toml_path(if name == "members" { "path" } else { "" }, value, found);
            }
        }
        toml::Value::Table(values) => toml_paths(values, found),
        _ => {}
    }
}

fn of_python(path: &str) -> String {
    let path = path
        .split([';', '#', ' '])
        .next()
        .unwrap_or(path)
        .trim_start_matches("//");
    let path = path
        .replace("/${PROJECT_ROOT}", ".")
        .replace("${PROJECT_ROOT}", ".");
    unescaped(&with_the_root_of_hatch(&path))
}

const ROOT_OF_HATCH: &str = "{root";

fn with_the_root_of_hatch(path: &str) -> String {
    let Some((before, after)) = path.split_once(ROOT_OF_HATCH) else {
        return path.to_owned();
    };
    let (parts, after) = after.split_once('}').unwrap_or((after, ""));
    let up = parts.split(':').filter(|part| *part == "parent").count();
    format!("{before}.{}{after}", "/..".repeat(up))
}

fn requirements(text: &str, found: &mut Mentions) {
    for line in text.lines() {
        let line = line.split(" #").next().unwrap_or(line).trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some((_, path)) = line.split_once("file:") {
            found.sure(&of_python(path));
            continue;
        }
        let path = line
            .strip_prefix('-')
            .map_or(line, |option| {
                option
                    .split_once([' ', '='])
                    .map_or_else(|| option.get(1..).unwrap_or_default(), |(_, path)| path)
            })
            .trim();
        let path = path.split(['[', ';', ' ']).next().unwrap_or(path);
        if path.starts_with('.') {
            found.sure(path);
        } else if line.starts_with('-') {
            found.seen_beside(path);
        }
    }
}

fn yaml_paths(value: &Yaml, found: &mut Mentions) {
    match value {
        Yaml::Sequence(values) => {
            for value in values {
                match value {
                    Yaml::String(text) => found.seen_beside(text),
                    _ => yaml_paths(value, found),
                }
            }
        }
        Yaml::Mapping(values) => {
            for (name, value) in values {
                match (name.as_str(), value) {
                    (Some("path"), Yaml::String(text)) => found.sure(text),
                    _ => yaml_paths(value, found),
                }
            }
        }
        _ => {}
    }
}

fn composer(json: &Json, found: &mut Mentions) {
    for part in ["autoload", "autoload-dev"] {
        if let Some(part) = json.get(part) {
            every_json(part, &mut |path| found.seen(path));
        }
    }
    let mut look = |repository: &Json| {
        if repository.get("type").and_then(Json::as_str) == Some("path")
            && let Some(url) = repository.get("url").and_then(Json::as_str)
        {
            found.packages_of_composer(url);
        }
    };
    match json.get("repositories") {
        Some(Json::Array(all)) => all.iter().for_each(&mut look),
        Some(Json::Object(all)) => all.values().for_each(&mut look),
        _ => {}
    }
}

pub(super) fn replaced_in_go(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let Some((module, target)) = line.split_once("=>") else {
            continue;
        };
        let module = module.trim();
        let module = module.strip_prefix("replace").map_or(module, |rest| {
            if rest.starts_with(char::is_whitespace) {
                rest
            } else {
                module
            }
        });
        let module = module.split_whitespace().next().unwrap_or_default();
        let target = target.trim();
        let path = if target.starts_with(['"', '`']) {
            target.trim_matches(['"', '`'])
        } else {
            target.split_whitespace().next().unwrap_or_default()
        };
        if path.starts_with('.') || Path::new(path).is_absolute() {
            found.push((module.trim_matches(['"', '`']).to_owned(), path.to_owned()));
        }
    }
    found
}

pub(super) fn lists_all_modules(text: &str) -> bool {
    let version = crate::workspaces::detect::go_directives(text, "go");
    let minor = version.first().and_then(|version| {
        let minor = version.strip_prefix("1.")?.split('.').next()?;
        minor.parse::<u32>().ok()
    });
    minor.is_none_or(|minor| minor >= 17)
}

pub(super) fn used_by_go(text: &str) -> Vec<String> {
    crate::workspaces::detect::go_directives(text, "use")
}

fn without_comments(text: &str) -> String {
    let mut left = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        left.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    left.push_str(rest);
    left
}

fn elements<'a>(text: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let mut rest = text;
    std::iter::from_fn(move || {
        let (_, after) = rest.split_once(open.as_str())?;
        let (inner, left) = after.split_once(close.as_str())?;
        rest = left;
        Some(inner.trim())
    })
}

#[derive(Debug, Default)]
pub(super) struct Project {
    pub(super) artifact: String,
    pub(super) parent: Option<String>,
    pub(super) modules: Vec<String>,
    pub(super) wanted: Vec<String>,
}

fn without(text: &str, name: &str) -> String {
    elements(text, name).fold(text.to_owned(), |left, inner| left.replacen(inner, "", 1))
}

pub(super) fn project_of_maven(text: &str) -> Project {
    let text = without_comments(text);
    let imported: Vec<String> = elements(&text, "dependencyManagement")
        .flat_map(|managed| elements(managed, "dependency"))
        .filter(|block| elements(block, "scope").any(|scope| scope == "import"))
        .filter_map(|block| elements(block, "artifactId").next())
        .map(str::to_owned)
        .collect();
    let text = without(&text, "dependencyManagement");
    let text = without(&text, "pluginManagement");
    let parent = elements(&text, "parent").next();
    let own = parent.map_or_else(|| text.clone(), |parent| text.replacen(parent, "", 1));
    let first = own.split("<dependencies>").next().unwrap_or_default();
    let blocks = ["dependency", "plugin", "extension"];
    Project {
        artifact: elements(first, "artifactId")
            .next()
            .unwrap_or_default()
            .to_owned(),
        parent: parent.and_then(|parent| {
            let is_empty =
                parent.contains("<relativePath/>") || parent.contains("<relativePath />");
            let path = elements(parent, "relativePath")
                .next()
                .unwrap_or("../pom.xml");
            (!is_empty && !path.is_empty()).then(|| path.to_owned())
        }),
        modules: ["module", "subproject"]
            .iter()
            .flat_map(|name| elements(&own, name))
            .map(str::to_owned)
            .collect(),
        wanted: blocks
            .iter()
            .flat_map(|name| elements(&own, name))
            .filter_map(|block| elements(block, "artifactId").next())
            .map(str::to_owned)
            .chain(imported)
            .collect(),
    }
}

fn maven(text: &str, found: &mut Mentions) {
    let project = project_of_maven(text);
    if let Some(parent) = &project.parent {
        found.first_of(&[format!("{parent}/pom.xml"), parent.clone()]);
    }
    for module in &project.modules {
        found.seen(module);
    }
    found.wanted_of_maven.extend(project.wanted);
}

fn attributes(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    text.split('<').skip(1).flat_map(|element| {
        let inside = element.split('>').next().unwrap_or_default();
        let name = inside.split_whitespace().next().unwrap_or_default();
        let mut rest = inside;
        std::iter::from_fn(move || {
            let (key, after) = rest.split_once(['"', '\''])?;
            let quote = rest.get(key.len()..)?.chars().next()?;
            let (value, left) = after.split_once(quote)?;
            rest = left;
            let key = key.trim().trim_end_matches('=').trim();
            Some((name, key.rsplit(char::is_whitespace).next()?, value))
        })
    })
}

fn properties(text: &str, known: &mut BTreeMap<String, String>) {
    for element in text.split('<').skip(1) {
        let Some((name, value)) = element.split_once('>') else {
            continue;
        };
        let name = name.split_whitespace().next().unwrap_or_default();
        let is_path = value.contains(['/', '\\']) || value.contains("$(");
        if is_path && !name.starts_with(['/', '?', '!']) && !name.is_empty() {
            drop(known.insert(name.to_owned(), value.trim().to_owned()));
        }
    }
}

const OF_THIS_FILE: [&str; 3] = [
    "MSBuildThisFileDirectory",
    "MSBuildProjectDirectory",
    "ProjectDir",
];

fn with_properties(text: &str, known: &BTreeMap<String, String>, depth: usize) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("$(") {
        out.push_str(before);
        let (name, left) = after.split_once(')')?;
        rest = left;
        if OF_THIS_FILE.contains(&name) {
            out.push_str("./");
        } else {
            let value = known.get(name).filter(|_| depth < 8)?;
            out.push_str(&with_properties(value, known, depth + 1)?);
        }
        if out.len() > LONGEST {
            return None;
        }
    }
    out.push_str(rest);
    Some(out.replace('\\', "/"))
}

fn file_above(value: &str) -> Option<String> {
    let (_, call) = value.split_once("GetPathOfFileAbove(")?;
    let name = call.trim_start_matches(['\'', '"', ' ']);
    let name = name.split(['\'', '"', ',', ')']).next()?.trim();
    let starts_above = ["../", "..\\"].iter().any(|up| call.contains(up));
    Some(if starts_above {
        format!("../{name}")
    } else {
        name.to_owned()
    })
}

const FILES_OF_DOT_NET: [&str; 6] = [
    "ApplicationIcon",
    "ApplicationManifest",
    "AssemblyOriginatorKeyFile",
    "CodeAnalysisRuleSet",
    "HintPath",
    "RunSettingsFilePath",
];

fn dot_net(text: &str, found: &mut Mentions) {
    if !found.is_outside && !names_a_place(text, 0) && !text.contains("$(") {
        return;
    }
    let text = without_comments(text);
    let mut own = BTreeMap::new();
    properties(&text, &mut own);
    for (name, value) in own {
        let value = with_properties(&value, &found.properties, 0).unwrap_or(value);
        let value = if value.contains("./") && !value.contains("$(") {
            found.seen_from_here(&value)
        } else {
            value
        };
        drop(found.properties.insert(name, value));
    }
    for (element, key, value) in attributes(&text) {
        if !matches!(key, "Include" | "Project" | "Path") || element == "PackageReference" {
            continue;
        }
        if let Some(path) = file_above(value) {
            found.sure_of_the_top(&path, true);
            continue;
        }
        for path in value.split(';').filter(|path| !path.is_empty()) {
            let is_project = matches!(element, "ProjectReference" | "Project");
            match with_properties(path, &found.properties, 0) {
                Some(path) if is_project => found.project(&path),
                Some(path) => found.sure(&path),
                None if element == "ProjectReference" => found.one_of(Vec::new(), false, true),
                None => {}
            }
        }
    }
    let named = FILES_OF_DOT_NET.iter();
    for path in named.flat_map(|name| elements(&text, name)) {
        if let Some(path) = with_properties(path, &found.properties, 0) {
            found.seen(&path);
        }
    }
}

const COMMANDS: [&str; 14] = [
    "add_executable",
    "add_library",
    "add_subdirectory",
    "configure_file",
    "externalproject_add",
    "fetchcontent_declare",
    "file",
    "include",
    "include_directories",
    "link_directories",
    "target_include_directories",
    "target_precompile_headers",
    "target_sources",
    "target_link_directories",
];

const FOLDERS_OF_THIS_FILE: [&str; 2] = ["CMAKE_CURRENT_SOURCE_DIR", "CMAKE_CURRENT_LIST_DIR"];

const WRITTEN_BY_CMAKE: [&str; 5] = ["BINARY", "BUILD", "INSTALL", "OUTPUT", "PREFIX"];

fn with_variables(word: &str, known: &BTreeMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = word;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let (name, left) = after.split_once('}')?;
        rest = left;
        if FOLDERS_OF_THIS_FILE.contains(&name) {
            out.push('.');
        } else {
            out.push_str(known.get(name)?);
        }
        if out.len() > LONGEST {
            return None;
        }
    }
    out.push_str(rest);
    Some(out)
}

fn variable_of_cmake(
    name: &str,
    words: &[String],
    value_of: impl Fn(&str) -> Option<String>,
) -> Option<(String, String)> {
    match (name, words) {
        ("set", [variable, value, ..]) => Some((variable.clone(), value_of(value)?)),
        ("cmake_path", [what, variable, .., value]) if what == "SET" => {
            Some((variable.clone(), value_of(value)?))
        }
        ("get_filename_component", [variable, path, how, ..]) => {
            let path = value_of(path)?;
            match how.as_str() {
                "ABSOLUTE" | "REALPATH" => Some((variable.clone(), path)),
                "DIRECTORY" | "PATH" => {
                    let inner = path.rsplit_once('/');
                    let folder = inner.filter(|(_, name)| !matches!(*name, "." | ".."));
                    let above = || format!("{path}/..");
                    let folder = folder.map_or_else(above, |(folder, _)| folder.to_owned());
                    Some((variable.clone(), folder))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn cmake(text: &str, found: &mut Mentions) {
    let knows_a_folder = || found.properties.keys().any(|name| text.contains(name));
    let leads_up = ["..", "get_filename_component"];
    let leads_up = leads_up.iter().any(|part| text.contains(part));
    if !found.is_outside && !leads_up && !knows_a_folder() {
        return;
    }
    let plain: String = text
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .flat_map(|line| [line, "\n"])
        .collect();
    let mut known = found.properties.clone();
    let top = vec![".."; found.depth].join("/");
    let top = if top.is_empty() { "." } else { &top };
    let is_a_project = plain.to_ascii_lowercase().contains("project(");
    let own = if is_a_project { "." } else { top };
    drop(known.insert("CMAKE_SOURCE_DIR".to_owned(), top.to_owned()));
    drop(known.insert("PROJECT_SOURCE_DIR".to_owned(), own.to_owned()));
    for call in plain.split(')') {
        let Some((name, inner)) = call.split_once('(') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let words: Vec<String> = inner
            .split(|sign: char| sign.is_whitespace() || sign == '"' || sign == ';')
            .filter(|word| !word.is_empty())
            .map(|word| {
                let word = word.strip_prefix("$<BUILD_INTERFACE:").unwrap_or(word);
                word.trim_end_matches('>').to_owned()
            })
            .collect();
        let value_of = |word: &str| with_variables(word, &known);
        if let Some((variable, value)) = variable_of_cmake(&name, &words, value_of) {
            if value.split('/').any(|part| part == "..") {
                let is_written = WRITTEN_BY_CMAKE.iter().any(|part| variable.contains(part));
                if !is_written && name == "set" {
                    found.seen(&value);
                }
                let value = found.seen_from_here(&value);
                drop(found.properties.insert(variable.clone(), value.clone()));
                drop(known.insert(variable, value));
            } else {
                drop(known.insert(variable, value));
            }
            continue;
        }
        if name == "list" {
            for word in words.iter().skip(2) {
                if let Some(path) = with_variables(word, &known) {
                    found.seen(&path);
                }
            }
            continue;
        }
        if !COMMANDS.contains(&name.as_str()) {
            continue;
        }
        let most = if matches!(name.as_str(), "add_subdirectory" | "configure_file") {
            1
        } else {
            usize::MAX
        };
        for word in words.iter().take(most) {
            match with_variables(word, &known) {
                Some(path) if path.contains("..") => found.sure(&path),
                Some(path) => found.seen_beside(&path),
                None if word.contains("..") && name == "add_subdirectory" => {
                    found.one_of(Vec::new(), false, true);
                }
                _ => {}
            }
        }
    }
}

fn make(text: &str, found: &mut Mentions) {
    for line in text.lines() {
        let words = line.split_whitespace();
        let is_include = ["include ", "-include ", "sinclude "]
            .iter()
            .any(|start| line.starts_with(start));
        if is_include {
            words.skip(1).for_each(|word| found.seen_beside(word));
            continue;
        }
        let mut is_folder = false;
        for word in words {
            let joined = word.strip_prefix("-C").filter(|rest| !rest.is_empty());
            if is_folder || joined.is_some() {
                found.seen(joined.unwrap_or(word));
            }
            is_folder = matches!(word, "-C" | "cd");
        }
    }
}

fn words(text: &str, found: &mut Mentions) {
    for line in text
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
    {
        for word in line.split([' ', '\t', ',', '"']) {
            found.seen(word);
        }
    }
}

fn xcode(text: &str, found: &mut Mentions) {
    for entry in text.split(['\n', ';', '{']) {
        let Some((name, value)) = entry.trim().split_once('=') else {
            continue;
        };
        let value = value.trim().trim_end_matches('>').trim_matches('"');
        let path = value.split_once(':').map_or(value, |(_, path)| path);
        let is_bundle = path.ends_with(".xcodeproj") || path.ends_with(".xcworkspace");
        let folder = path.rsplit_once('/').filter(|_| is_bundle);
        let path = folder.map_or(path, |(folder, _)| folder);
        match name.trim() {
            "relativePath" | "location" => found.sure(path),
            "path" => found.seen(path),
            _ => {}
        }
    }
}

pub(super) fn patched(table: &toml::Table, found: &mut Mentions) {
    for part in ["patch", "replace"] {
        if let Some(part) = table.get(part).and_then(toml::Value::as_table) {
            toml_paths(part, found);
        }
    }
    let paths = table.get("paths").and_then(toml::Value::as_array);
    for path in paths.into_iter().flatten().filter_map(toml::Value::as_str) {
        found.sure(path);
    }
}

#[cfg(test)]
mod tests {
    use super::names_a_place;

    #[test]
    fn a_path_from_a_drive_or_from_the_root_of_one_leads_out() {
        for text in [
            r#"{ "a": "file:C:\\libs\\a" }"#,
            r"path = 'C:\libs\a'",
            r#"path = "D:/libs/a""#,
            r"    path: C:\libs\a",
            r"path = '\libs\a'",
            r#"path = "/libs/a""#,
        ] {
            assert!(names_a_place(text, 0), "{text}");
        }
        for text in [
            r#"{ "main": "./dist/a.js", "see": "https://example.com/a" }"#,
            r#"path = "libs/a""#,
            r"path = 'libs\a'",
            r#"{ "test": "node a.js:1" }"#,
        ] {
            assert!(!names_a_place(text, 0), "{text}");
        }
    }
}
