use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value as Json;
use serde_yaml_ng::Value as Yaml;

use super::Mentions;
use super::code::{self, Language, Marks};

const SWIFT: Language = Language {
    comment: "//",
    marks: Marks::Swift,
    sites: &["path", "relativeToRoot", "relativeToManifest"],
    doubts: &["package"],
};

const GRADLE: Language = Language {
    comment: "//",
    marks: Marks::Dollar,
    sites: &["includeBuild", "projectDir", "from"],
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

const BY_NAME: [(&str, Format); 32] = [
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
];

const BY_END: [(&str, Format); 13] = [
    (".gemspec", Format::Code(RUBY)),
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
    | sign(".txt");

impl Format {
    pub(super) const fn names_its_own_kind(self) -> bool {
        matches!(
            self,
            Self::TypeScript | Self::Requirements | Self::Make | Self::DotNet | Self::CMake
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
    if name.starts_with("Package@swift-") && name.ends_with(".swift") {
        return Some(Format::Code(SWIFT));
    }
    if SIGNS_OF_NAMES & sign != 0
        && let Some((_, format)) = BY_NAME.iter().find(|(known, _)| *known == name)
    {
        return Some(*format);
    }
    if name.ends_with(".json") {
        let is_settings = name.starts_with("tsconfig") || name.starts_with("jsconfig");
        return is_settings.then_some(Format::TypeScript);
    }
    if name.ends_with(".txt") {
        let is_list = name.contains("requirements") || name.contains("constraints");
        return is_list.then_some(Format::Requirements);
    }
    if SIGNS_OF_ENDS & sign == 0 {
        return None;
    }
    let ends = BY_END.iter();
    let mut ends = ends.filter(|(known, _)| name.ends_with(known));
    ends.next().map(|(_, format)| *format)
}

pub(super) fn extends_a_package(text: &str) -> bool {
    text.split_once("\"extends\"").is_some_and(|(_, rest)| {
        let rest = rest.trim_start_matches([' ', ':', '[', '\n', '\r', '\t']);
        let first = rest.strip_prefix('"').unwrap_or_default().chars().next();
        rest.starts_with('[') || first.is_some_and(|first| !matches!(first, '.' | '/'))
    })
}

pub(super) fn leads_out(text: &str, depth: usize) -> bool {
    let text = text.as_bytes();
    let before = |at: usize| text.get(..at).unwrap_or_default();
    let is_a_start = |at: usize| match before(at) {
        [.., b'"' | b'\'' | b'~' | b' '] => true,
        [start @ .., b':'] => ["file", "link", "portal"]
            .iter()
            .any(|protocol| start.ends_with(protocol.as_bytes())),
        _ => false,
    };
    memchr::memmem::find_iter(text, "..").nth(depth).is_some()
        || memchr::memchr_iter(b'/', text).any(is_a_start)
}

impl Format {
    pub(super) const fn chooses_the_files_around(self) -> bool {
        matches!(
            self,
            Self::Cargo | Self::DotNet | Self::Maven | Self::TypeScript
        )
    }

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
        Format::TypeScript if extends_a_package(text) => {
            parsed(text).map(|json| type_script(&json, found))
        }
        _ if !found.is_outside && !leads_out(text, found.depth) => Some(()),
        Format::Node => parsed(text).map(|json| node(&json, found)),
        Format::Pnpm => yaml(text).map(|yaml| pnpm_of_its_own(&yaml, found)),
        Format::TypeScript => parsed(text).map(|json| type_script(&json, found)),
        Format::Deno => parsed(text).map(|json| every_json(&json, &mut |path| script(path, found))),
        Format::CargoConfig => tables(text).map(|table| {
            patched(&table, found);
            vendored(&table, found);
        }),
        Format::Cargo | Format::Python => tables(text).map(|table| toml_paths(&table, found)),
        Format::Dart => yaml(text).map(|mut yaml| {
            if let Some(all) = yaml.as_mapping_mut() {
                drop(all.remove("workspace"));
            }
            yaml_paths(&yaml, found);
        }),
        Format::Yaml => yaml(text).map(|yaml| yaml_paths(&yaml, found)),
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
            found.sure(path.trim_start_matches("//"));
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
    if !members.is_empty() {
        return members;
    }
    if let Some(json) = text("lerna.json").and_then(|text| parsed(&text)) {
        match json.get("packages") {
            Some(packages) => every_json(packages, &mut |member| members.push(member.to_owned())),
            None => members.push("packages/*".to_owned()),
        }
    }
    if let Some(json) = text("rush.json").and_then(|text| parsed(&text)) {
        let projects = json.get("projects").and_then(Json::as_array);
        let projects = projects.into_iter().flatten();
        let folders = projects.filter_map(|project| project.get("projectFolder")?.as_str());
        members.extend(folders.map(str::to_owned));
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

pub(super) fn language_of(name: &str) -> Option<&'static str> {
    let (_, end) = name.rsplit_once('.')?;
    match end {
        "go" => Some("go"),
        "py" => Some("python"),
        "rb" => Some("ruby"),
        "cjs" | "cts" | "js" | "jsx" | "mjs" | "mts" | "ts" | "tsx" => Some("node"),
        _ => None,
    }
}

pub(super) fn format_of_source(name: &str) -> Option<Format> {
    Some(match language_of(name)? {
        "go" => Format::Go,
        "python" => Format::Python,
        "ruby" => Format::Code(RUBY),
        _ => Format::Node,
    })
}

pub(super) fn script(path: &str, found: &mut Mentions) {
    let is_script = [".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs"]
        .iter()
        .any(|end| path.ends_with(end));
    let is_plain = !path.ends_with(".d.ts") && !path.contains('*');
    if path.starts_with("..") && is_script && is_plain {
        found.project(path);
    } else {
        found.seen_beside(path);
    }
}

fn type_script(json: &Json, found: &mut Mentions) {
    if let Some(extends) = json.get("extends") {
        every_json(extends, &mut |path| {
            if path.starts_with('.') || path.starts_with('/') {
                found.first_of(&[path.to_owned(), format!("{path}.json")]);
            } else {
                found.extended.push(path.to_owned());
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
            every_json(paths, &mut |path| {
                if found.is_outside {
                    found.inherited.push(path.to_owned());
                } else {
                    script(path, found);
                }
            });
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
    if let Some(types) = options.get("types") {
        every_json(types, &mut |path| {
            if path.starts_with('.') {
                let names = vec![format!("{path}.d.ts"), path.to_owned()];
                found.add(vec![names], super::Way::Seen, false);
            }
        });
    }
    let base = options.get("baseUrl").and_then(Json::as_str).unwrap_or(".");
    let aliases = options.get("paths").and_then(Json::as_object);
    for (alias, targets) in aliases.into_iter().flatten() {
        let alias = alias.split('*').next().unwrap_or(alias);
        every_json(targets, &mut |path| {
            let path = format!("{base}/{path}");
            let is_filled = path
                .split_once('*')
                .is_some_and(|(_, after)| after.contains('/'));
            if found.is_outside || is_filled {
                found.alias(alias, &path);
            } else {
                found.seen(&path);
            }
        });
    }
}

fn toml_paths(table: &toml::Table, found: &mut Mentions) {
    for (name, value) in table {
        toml_path(name, value, found);
    }
}

pub(super) fn toml_path(name: &str, value: &toml::Value, found: &mut Mentions) {
    match value {
        toml::Value::String(text) if matches!(name, "path" | "file") => {
            found.sure(text);
            if let Some((folder, _)) = text.rsplit_once('/').filter(|_| text.ends_with(".rs")) {
                found.seen(folder);
            }
        }
        toml::Value::String(text) => match text.split_once("file:") {
            Some((_, path)) => found.sure(&of_python(path)),
            None if name == "build" => found.seen(text),
            None => {}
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
    unescaped(
        &path
            .replace("/${PROJECT_ROOT}", ".")
            .replace("${PROJECT_ROOT}", ".")
            .replace("{root:uri}", ".")
            .replace("{root}", "."),
    )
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
    for part in ["autoload", "autoload-dev"] {
        if let Some(loaded) = json.get(part) {
            every_json(loaded, &mut |path| found.seen(path));
        }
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

fn top_of_maven(dir: &Path) -> PathBuf {
    let holds_settings = |folder: &&Path| folder.join(".mvn").is_dir();
    let is_a_project = |folder: &&Path| folder.join("pom.xml").is_file();
    let named = dir.ancestors().find(holds_settings);
    let highest = || dir.ancestors().take_while(is_a_project).last();
    named.or_else(highest).unwrap_or(dir).to_path_buf()
}

fn paths_of_maven(text: &str, found: &mut Mentions) {
    const OF_THE_TOP: [&str; 3] = [
        "${maven.multiModuleProjectDirectory}",
        "${session.executionRootDirectory}",
        "${session.rootDirectory}",
    ];
    const OF_THE_PROJECT: [&str; 3] = ["${project.basedir}", "${basedir}", "${pom.basedir}"];
    let text = without_comments(text);
    for (name, value) in properties(&text) {
        let is_of_the_top = OF_THE_TOP.iter().any(|name| value.contains(name));
        let leads_out = value.contains("../") || value.ends_with("..");
        if !is_of_the_top && !leads_out || name == "relativepath" || name == "module" {
            continue;
        }
        let put = |value: String, names: &[&str], folder: &Path| {
            let folder = folder.to_string_lossy();
            let with = |value: String, name: &&str| value.replace(name, &folder);
            names.iter().fold(value, with)
        };
        let value = put(value.to_owned(), &OF_THE_PROJECT, &found.dir);
        let value = if is_of_the_top {
            put(value, &OF_THE_TOP, &top_of_maven(&found.dir))
        } else {
            value
        };
        if !value.contains("${") {
            let path = found.dir.join(value);
            found.seen_beside(&path.to_string_lossy());
        }
    }
}

fn maven(text: &str, found: &mut Mentions) {
    paths_of_maven(text, found);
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
        let mut left = inside;
        std::iter::from_fn(move || {
            let (key, rest) = left.split_once('=')?;
            let rest = rest.trim_start();
            let quote = rest
                .chars()
                .next()
                .filter(|sign| matches!(sign, '"' | '\''))?;
            let (value, after) = rest.get(1..)?.split_once(quote)?;
            left = after;
            Some((name, key.trim().rsplit(char::is_whitespace).next()?, value))
        })
    })
}

fn properties(text: &str) -> impl Iterator<Item = (String, &str)> {
    text.split('<').skip(1).filter_map(|element| {
        let (name, value) = element.split_once('>')?;
        let name = name.split_whitespace().next()?;
        let value = value.trim();
        let is_one = !value.is_empty() && !name.starts_with(['/', '?', '!']);
        is_one.then(|| (name.to_ascii_lowercase(), value))
    })
}

fn is_plain(value: &str) -> bool {
    !value.contains(['/', '\\', '$'])
}

const OF_THIS_FILE: [&str; 3] = [
    "MSBuildThisFileDirectory",
    "MSBuildProjectDirectory",
    "ProjectDir",
];

fn to_the_end(text: &str) -> Option<(&str, &str)> {
    let mut depth = 1_usize;
    let mut quote = None;
    let end = text.find(|sign| {
        match (quote, sign) {
            (Some(open), _) if open == sign => quote = None,
            (None, '\'' | '"') => quote = Some(sign),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            _ => {}
        }
        depth == 0
    })?;
    Some((text.get(..end)?, text.get(end + 1..)?))
}

fn arguments(text: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    let parts = text.split(|sign| {
        match sign {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        sign == ',' && depth == 0
    });
    let is_a_quote = |sign| matches!(sign, '\'' | '"' | '`');
    parts
        .map(|part| part.trim().trim_matches(is_a_quote))
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Properties<'a> {
    known: &'a BTreeMap<String, String>,
    folder: &'a Path,
}

impl Properties<'_> {
    fn above(&self, file: &str, start: &str) -> Option<PathBuf> {
        let start = super::real(&self.folder.join(start))?;
        let mut folders = start.ancestors();
        let found = folders.find(|folder| folder.join(file).is_file());
        found.map(Path::to_path_buf)
    }

    fn function(&self, text: &str, depth: usize) -> Option<String> {
        let (_, call) = text.split_once("]::")?;
        let (name, rest) = call.split_once('(')?;
        let (inner, rest) = to_the_end(rest)?;
        let given = arguments(inner)
            .into_iter()
            .map(|argument| self.filled(argument, depth + 1))
            .collect::<Option<Vec<String>>>()?;
        let first = given.first()?;
        let text = |path: PathBuf| path.to_string_lossy().replace('\\', "/");
        Some(match name.to_ascii_lowercase().as_str() {
            "combine" | "normalizepath" | "normalizedirectory" => {
                text(given.iter().collect::<PathBuf>())
            }
            "getfullpath" | "ensuretrailingslash" => first.clone(),
            "getdirectoryname" | "getparent" => {
                let mut path = match first.strip_suffix('/') {
                    Some(folder) => folder.to_owned(),
                    None => format!("{first}/.."),
                };
                let steps = rest.split('.').filter(|step| *step == "Parent");
                steps.for_each(|_| path.push_str("/.."));
                path
            }
            "getdirectorynameoffileabove" => text(self.above(given.get(1)?, first)?),
            "getpathoffileabove" => {
                let start = given.get(1).map_or(".", String::as_str);
                text(self.above(first, start)?.join(first))
            }
            _ => return None,
        })
    }

    fn filled(&self, text: &str, depth: usize) -> Option<String> {
        const DEEPEST: usize = 8;
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once("$(") {
            out.push_str(before);
            let (name, left) = to_the_end(after)?;
            rest = left;
            let is_of_this_file = |known: &&str| known.eq_ignore_ascii_case(name);
            if depth > DEEPEST {
                return None;
            } else if name.starts_with('[') {
                out.push_str(&self.function(name, depth)?);
            } else if OF_THIS_FILE.iter().any(|known| is_of_this_file(&known)) {
                out.push_str("./");
            } else {
                let value = self.known.get(&name.to_ascii_lowercase())?;
                out.push_str(&self.filled(value, depth + 1)?);
            }
        }
        out.push_str(rest);
        Some(out.replace('\\', "/"))
    }
}

pub(super) fn plain_properties<'a>(
    texts: impl Iterator<Item = &'a str>,
    known: &mut BTreeMap<String, String>,
) {
    let mut found: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for (name, value) in texts.flat_map(properties) {
        _ = found.entry(name).or_default().insert(value);
    }
    for (name, values) in found {
        if let Some(value) = values.first()
            && values.len() == 1
            && is_plain(value)
        {
            _ = known.entry(name).or_insert_with(|| (*value).to_owned());
        }
    }
}

fn dot_net(text: &str, found: &mut Mentions) {
    if !found.is_outside && !leads_out(text, 0) && !text.contains("$(") {
        return;
    }
    let text = without_comments(text);
    plain_properties(std::iter::once(text.as_ref()), &mut found.properties);
    let own: BTreeMap<String, String> = properties(&text)
        .filter(|(_, value)| !is_plain(value))
        .map(|(name, value)| (name, value.to_owned()))
        .collect();
    for (name, value) in own {
        let known = Properties {
            known: &found.properties,
            folder: &found.folder,
        };
        let value = known.filled(&value, 0).unwrap_or(value);
        let is_a_file = |path: &&str| path.contains('/') && found.folder.join(path).is_file();
        let value = value.replace('\\', "/");
        let files: Vec<String> = value
            .split(';')
            .map(str::trim)
            .filter(is_a_file)
            .map(str::to_owned)
            .collect();
        files.iter().for_each(|path| found.seen_beside(path));
        let value = if value.contains("./") && !value.contains("$(") {
            found.seen_from_here(&value)
        } else {
            value
        };
        drop(found.properties.insert(name, value));
    }
    let (all, folder) = (found.properties.clone(), found.folder.clone());
    let known = Properties {
        known: &all,
        folder: &folder,
    };
    for (element, key, value) in attributes(&text) {
        if !matches!(key, "Include" | "Project" | "Path") || element == "PackageReference" {
            continue;
        }
        for path in value.split(';').filter(|path| !path.is_empty()) {
            let is_project = matches!(element, "ProjectReference" | "Project");
            match known.filled(path, 0) {
                Some(path) if is_project => found.project(&path),
                Some(path) => found.sure(&path),
                None if element == "ProjectReference" => found.one_of(Vec::new(), false, true),
                None => {}
            }
        }
    }
    for path in elements(&text, "HintPath") {
        if let Some(path) = known.filled(path, 0) {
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

const SOURCE_FOLDERS: [&str; 4] = [
    "CMAKE_CURRENT_SOURCE_DIR",
    "CMAKE_CURRENT_LIST_DIR",
    "CMAKE_SOURCE_DIR",
    "PROJECT_SOURCE_DIR",
];

fn with_variables(word: &str, known: &BTreeMap<String, String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = word;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let (name, left) = after.split_once('}')?;
        rest = left;
        if SOURCE_FOLDERS.contains(&name) {
            out.push('.');
        } else {
            out.push_str(known.get(name)?);
        }
    }
    out.push_str(rest);
    Some(out)
}

fn cmake(text: &str, found: &mut Mentions) {
    if !found.is_outside && !text.contains("..") {
        return;
    }
    let plain: String = text
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .flat_map(|line| [line, "\n"])
        .collect();
    let mut known = BTreeMap::new();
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
        if name == "set"
            && let [variable, value, ..] = words.as_slice()
            && let Some(value) = with_variables(value, &known)
        {
            drop(known.insert(variable.clone(), value));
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
            is_folder = word == "-C";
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

pub(super) fn vendored(table: &toml::Table, found: &mut Mentions) {
    let sources = table.get("source").and_then(toml::Value::as_table);
    for (_, source) in sources.into_iter().flatten() {
        if let Some(folder) = source.get("directory").and_then(toml::Value::as_str) {
            found.sure(folder);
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
