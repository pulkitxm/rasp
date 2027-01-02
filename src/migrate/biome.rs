use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use anyhow::{Context as _, Result};
use serde_json::{Value as Json, json};
use toml::{Table, Value};

use super::format::{extended_below, has_files, with_extensions};
use super::globs::{
    Block, Globs, Places, TAKEN_BACK, UNCLEAR, Unclear, inside, of_biome, takes_back,
};
use super::native::{self, Natives};
use super::own::{Move, Proof};
use super::oxlint::{PATH, TARGET, put, to_toml};
use super::{BIOME, Files, Originals, Removal, Source};
use crate::lint_javascript::{DEFAULT_PLUGINS, OF_BIOME};

const COPIED: &str = "biome/";
const ORGANIZER: &str = "biome/organize-imports";
const ORGANIZER_OF_BIOME: &str = "organizeImports";
const VARIABLES: &str = "noUnusedVariables";
const PARAMETERS: &str = "noUnusedFunctionParameters";
const LANGUAGES: [(&str, &[&str]); 4] = [
    ("css", &["css", "scss"]),
    ("graphql", &["graphql", "gql"]),
    ("html", &["html", "vue", "svelte", "astro"]),
    ("json", &["json", "jsonc"]),
];
const GAPS: [(&str, &[&str], &str); 3] = [
    (
        "builtins",
        &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"],
        "rasp finds it for names such as undefined and NaN, not for the other builtins",
    ),
    (
        "js",
        &["js", "jsx", "mjs", "cjs"],
        "rasp finds it in TypeScript, not in the JavaScript files",
    ),
    (
        "ts",
        &["ts", "tsx", "mts", "cts"],
        "rasp finds it in JavaScript, not in the TypeScript files",
    ),
];
const PACKAGES: [(&str, &[&str]); 14] = [
    ("astro", &["astro"]),
    ("convex", &["convex"]),
    ("drizzle", &["drizzle-orm"]),
    ("next", &["next"]),
    ("playwright", &["@playwright/test"]),
    ("qwik", &["@builder.io/qwik", "@qwik.dev/core"]),
    ("react", &["react"]),
    ("reactNative", &["react-native"]),
    ("solid", &["solid-js"]),
    ("svelte", &["svelte"]),
    ("tailwind", &["tailwindcss"]),
    ("test", &["jest", "mocha", "ava", "vitest"]),
    ("turborepo", &["turbo"]),
    ("vue", &["vue"]),
];

const OPTIONS_LIKE_BIOME: [(&str, &str); 12] = [
    ("no-inner-declarations", "options = [\"both\"]"),
    ("no-return-assign", "options = [\"always\"]"),
    ("no-sequences", "allowInParentheses = false"),
    ("eqeqeq", "options = [\"always\", { null = \"ignore\" }]"),
    ("no-labels", "allowLoop = true"),
    ("typescript/no-require-imports", "allowAsImport = true"),
    (
        "typescript/consistent-type-imports",
        "disallowTypeAnnotations = false",
    ),
    ("one-var", "options = [\"never\"]"),
    (
        "no-use-before-define",
        "allowNamedExports = true\nclasses = false\nenums = false\nfunctions = false\ntypedefs = false\nvariables = false",
    ),
    (
        "unicorn/no-useless-undefined",
        "checkArguments = false\ncheckArrowFunctionBody = false",
    ),
    (
        "prefer-const",
        "destructuring = \"all\"\nignoreReadBeforeAssign = true",
    ),
    (
        "typescript/no-extraneous-class",
        "allowConstructorOnly = true\nallowEmpty = true\nallowWithDecorator = true",
    ),
];

struct Rule {
    group: &'static str,
    name: &'static str,
    level: &'static str,
    recommended: bool,
    domains: Vec<&'static str>,
    equal: Vec<&'static str>,
    typed: Option<&'static str>,
    within: Option<&'static str>,
    is_narrower: bool,
    is_syntax: bool,
    skips: Option<&'static str>,
    language: Option<&'static str>,
    also: Vec<&'static str>,
    native: Vec<&'static str>,
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    include_str!("../../data/biome-rules.txt")
        .lines()
        .filter_map(Rule::read)
        .collect()
});

impl Rule {
    fn read(line: &'static str) -> Option<Self> {
        let mut words = line.split(' ');
        let (group, name) = words.next()?.split_once('/')?;
        let mut rule = Self {
            group,
            name,
            level: words.next()?,
            recommended: false,
            domains: Vec::new(),
            equal: Vec::new(),
            typed: None,
            within: None,
            is_narrower: false,
            is_syntax: false,
            skips: None,
            language: None,
            also: Vec::new(),
            native: Vec::new(),
        };
        for word in words {
            match word.split_at_checked(1) {
                Some(("@", domain)) => rule.domains.push(domain),
                Some(("=", equal)) => rule.equal.push(equal),
                Some((">", narrower)) => {
                    rule.equal.push(narrower);
                    rule.is_narrower = true;
                }
                Some(("~", typed)) => rule.typed = Some(typed),
                Some(("<", wider)) => rule.within = Some(wider),
                Some(("!", _)) => rule.is_syntax = true,
                Some(("-", kind)) => rule.skips = Some(kind),
                Some(("#", language)) => rule.language = Some(language),
                Some(("+", language)) => rule.also.push(language),
                Some(("$", native)) => rule.native.push(native),
                _ => rule.recommended = true,
            }
        }
        Some(rule)
    }

    fn named(name: &str) -> Option<&'static Self> {
        RULES.iter().find(|rule| rule.name == name)
    }

    fn native_for(&self, language: &str) -> Option<&'static str> {
        let natives = self.native.iter().copied();
        natives
            .into_iter()
            .find(|id| native::language_of(id) == Some(language))
    }

    fn equal(&self, project: &Project) -> Vec<&'static str> {
        let other = if project.has("vitest") {
            "jest/"
        } else {
            "vitest/"
        };
        let twins = |prefix| self.equal.iter().any(|name| name.starts_with(prefix));
        let has_both = twins("jest/") && twins("vitest/");
        self.equal
            .iter()
            .filter(|name| !(has_both && name.starts_with(other)))
            .copied()
            .collect()
    }
}

#[derive(Debug, Clone, Default)]
struct Chosen {
    rules: Table,
    native: Table,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Setting {
    level: &'static str,
    options: Json,
    is_explicit: bool,
}

struct Project {
    packages: BTreeSet<String>,
    domains: BTreeMap<String, String>,
    languages: BTreeSet<&'static str>,
    gaps: BTreeSet<&'static str>,
    has_pages_with_scripts: bool,
    has_json_in_pages: bool,
    can_read_types: bool,
}

impl Project {
    fn read(files: &Files, config: &Json) -> Result<Self> {
        let package = files.read(&files.path("package.json"))?;
        let package: Json = package
            .and_then(|text| crate::deep_json::from_str(&text).ok())
            .unwrap_or_default();
        let packages = ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .filter_map(|key| package.get(key)?.as_object())
            .flat_map(|packages| packages.keys().cloned())
            .collect();
        let domains = config
            .pointer("/linter/domains")
            .and_then(Json::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
            .collect();
        let is_on = |language: &str| {
            let enabled = config.pointer(&format!("/{language}/linter/enabled"));
            enabled != Some(&Json::Bool(false))
        };
        let mut languages: BTreeSet<&'static str> = LANGUAGES
            .iter()
            .filter(|(language, extensions)| is_on(language) && has_files(files, extensions))
            .map(|(language, _)| *language)
            .collect();
        let gaps = GAPS
            .iter()
            .filter(|(_, extensions, _)| has_files(files, extensions))
            .map(|(gap, ..)| *gap)
            .collect();
        let mut has_pages_with_scripts = false;
        let mut has_json_in_pages = false;
        if languages.contains("html") {
            for page in with_extensions(files, &["html", "htm"]) {
                let Ok(text) = rasp_write::read(&page) else {
                    continue;
                };
                let text = String::from_utf8_lossy(&text).to_ascii_lowercase();
                has_pages_with_scripts |= text.contains("<script");
                has_json_in_pages |= is_on("json")
                    && (text.contains("application/ld+json")
                        || text.contains("application/json")
                        || text.contains("importmap"));
                if (text.contains("<style") || text.contains("style=")) && is_on("css") {
                    _ = languages.insert("css");
                }
            }
        }
        Ok(Self {
            packages,
            domains,
            languages,
            gaps,
            has_pages_with_scripts,
            has_json_in_pages,
            can_read_types: crate::oxlint::can_read_types(&files.top),
        })
    }

    fn has(&self, package: &str) -> bool {
        self.packages.contains(package)
    }

    fn uses(&self, domain: &str) -> Option<bool> {
        let (_, packages) = PACKAGES.iter().find(|(name, _)| *name == domain)?;
        Some(packages.iter().any(|package| self.has(package)))
    }

    fn lacks_the_library_of(&self, rule: &Rule) -> bool {
        !rule.domains.is_empty()
            && rule
                .domains
                .iter()
                .all(|name| self.uses(name) == Some(false))
    }

    fn turns_on(&self, rule: &Rule, preset: &str) -> bool {
        if rule.group == "nursery" {
            return false;
        }
        let set = |value: &str| {
            let mut domains = rule.domains.iter();
            domains.any(|name| self.domains.get(*name).is_some_and(|set| set == value))
        };
        if set("all") || (rule.recommended && set("recommended")) {
            return true;
        }
        match preset {
            _ if set("none") => false,
            "all" => true,
            "none" => false,
            _ => {
                let mut domains = rule.domains.iter();
                rule.recommended
                    && (rule.domains.is_empty()
                        || domains.any(|name| {
                            !self.domains.contains_key(*name) && self.uses(name) == Some(true)
                        }))
            }
        }
    }

    fn settings(&self, rules: &Json) -> BTreeMap<&'static str, Setting> {
        let base = preset(rules).unwrap_or("recommended");
        let groups: Vec<&Json> = rules
            .as_object()
            .map_or_else(Vec::new, |groups| groups.values().collect());
        RULES
            .iter()
            .filter_map(|rule| {
                let group = rules.get(rule.group).unwrap_or(&Json::Null);
                let own = groups.iter().find_map(|group| group.get(rule.name));
                let level = match own.or(Some(group)).and_then(level) {
                    Some("on") => rule.level,
                    Some(level) => level,
                    None if self.turns_on(rule, preset(group).unwrap_or(base)) => rule.level,
                    None => return None,
                };
                let options = own.and_then(|own| own.get("options"));
                Some((
                    rule.name,
                    Setting {
                        level,
                        options: options.cloned().unwrap_or_default(),
                        is_explicit: own.is_some(),
                    },
                ))
            })
            .collect()
    }
}

fn preset(rules: &Json) -> Option<&str> {
    let flag = |key: &str| rules.get(key).and_then(Json::as_bool);
    rules
        .get("preset")
        .and_then(Json::as_str)
        .or_else(|| (flag("all") == Some(true)).then_some("all"))
        .or_else(|| match flag("recommended") {
            Some(true) => Some("recommended"),
            Some(false) => Some("none"),
            None => None,
        })
}

fn level(value: &Json) -> Option<&'static str> {
    let text = value.as_str().or_else(|| value.get("level")?.as_str())?;
    match text {
        "off" => Some("off"),
        "on" => Some("on"),
        "info" | "warn" => Some("warn"),
        "error" => Some("error"),
        _ => None,
    }
}

pub(super) fn moves(files: &Files) -> Result<Vec<Move>> {
    let Some(name) = BIOME.iter().find(|name| files.has(name)) else {
        return Ok(Vec::new());
    };
    let (config, notes) = crate::fmt::biome_with_notes(&files.path(name))?;
    let is_off = |section: &str| {
        let enabled = config.pointer(section).and_then(Json::as_bool);
        enabled == Some(false)
    };
    let is_linting = !is_off("/linter/enabled") && !is_off("/javascript/linter/enabled");
    let has_actions = config
        .get("assist")
        .or_else(|| config.get("organizeImports"));
    let is_sorting = has_actions.is_some() && organizer(&config).is_some();
    let others = other_actions(&config);
    let own = config.get("overrides").and_then(Json::as_array);
    let is_on_below = own
        .into_iter()
        .flatten()
        .any(|item| item.pointer("/linter/enabled") == Some(&Json::Bool(true)));
    let is_partly_on = !is_linting && (is_on_below || !is_off("/linter/enabled"));
    if !is_linting && !is_sorting && others.is_empty() && !is_partly_on {
        return Ok(Vec::new());
    }
    let mut source = Source::new(format!("the lint rules of {name}"), TARGET);
    source.removal = Some(Removal::Files(vec![files.path(name)]));
    for note in notes {
        source.lost("extends", note);
    }
    extended_below(files, name, &mut source);
    let project = Project::read(files, &config)?;
    let places = Where::read(&config, is_linting, is_sorting);
    let (mut table, native) = if is_linting {
        table(&config, &project, &places, &mut source)
    } else {
        (Table::new(), Table::new())
    };
    organize(&config, &mut table, &mut source);
    let exclude = places.exclude.iter().cloned().map(Value::String);
    put(&mut table, "exclude", Value::Array(exclude.collect()));
    if is_linting && project.has_pages_with_scripts {
        put(&mut table, "html", Value::Boolean(true));
        source.imported("the scripts inside of HTML files");
    }
    if is_linting && project.has_json_in_pages {
        source.dropped(
            "the JSON inside of `<script>` elements",
            "data such as JSON-LD and import maps, which rasp does not check",
        );
    }
    if is_partly_on {
        source.lost(
            "the rules for the files or languages that the linter stays on for",
            "biome.json turns it off for the others, so write these rules by hand",
        );
    }
    if !others.is_empty() {
        source.lost(others.join(", "), "rasp has nothing like it");
    }
    for key in ["include", "ignore"] {
        if config.pointer(&format!("/organizeImports/{key}")).is_some() {
            source.lost(
                format!("organizeImports.{key}"),
                "write it as an override of `biome/organize-imports` by hand",
            );
        }
    }
    Ok(vec![Move {
        source,
        path: PATH,
        beside: &[],
        table,
        native: Some(native),
        proof: Proof::Biome,
        is_draft: false,
    }])
}

fn cut(
    blocks: Vec<Block>,
    scopes: Option<&[Block]>,
    place: &str,
    source: &mut Source,
) -> Vec<Block> {
    let Some(scopes) = scopes else {
        return blocks;
    };
    let mut inside: Vec<Block> = Vec::new();
    let mut unclear = BTreeSet::new();
    for block in blocks {
        for scope in scopes {
            let (both, unknown) = block.within(scope);
            unclear.extend(unknown);
            if !both.files.is_empty() && !inside.contains(&both) {
                inside.push(both);
            }
        }
    }
    if inside.is_empty() {
        source.dropped(
            format!("{place}includes"),
            "Biome does not look at these files, because other `includes` leave them out",
        );
    } else if !unclear.is_empty() {
        let unclear = unclear.into_iter().collect::<Vec<_>>().join(", ");
        source.lost(
            format!("{place}includes {unclear}"),
            "its rules are on, and they also reach files that the `includes` above leave out",
        );
    }
    inside
}

struct Where {
    exclude: Vec<String>,
    scopes: Option<Vec<Block>>,
}

impl Where {
    fn read(config: &Json, is_linting: bool, is_sorting: bool) -> Self {
        let of_files = Places::of_files(config.get("files"));
        let of_linter = Places::read(config.get("linter").filter(|_| is_linting));
        let mut exclude = of_files.ignored();
        let fits = !is_sorting && (of_linter.only_leaves_out() || of_files.is_everywhere());
        let scopes = if fits || of_linter.is_everywhere() {
            exclude.extend(of_linter.ignored());
            None
        } else {
            Some(of_linter.blocks())
        };
        Self { exclude, scopes }
    }
}

fn names_it(rules: &Json, rule: &Rule) -> bool {
    let group = rules.get(rule.group).unwrap_or(&Json::Null);
    let has_own = level(group).is_some() || preset(group).is_some();
    preset(rules).is_some() || has_own || group.get(rule.name).is_some()
}

fn finds_something_else(before: Option<&Setting>, now: &Setting) -> bool {
    let level = before.map_or("off", |before| before.level);
    level != now.level
        || now.level != "off" && before.is_some_and(|before| before.options != now.options)
}

const OFF: Setting = Setting {
    level: "off",
    options: Json::Null,
    is_explicit: false,
};

fn table(config: &Json, project: &Project, places: &Where, source: &mut Source) -> (Table, Table) {
    let none = json!({});
    let base = config.pointer("/linter/rules").unwrap_or(&none);
    let settings = project.settings(base);
    let mut table = Table::new();
    let mut natives = Natives::default();
    let mut rules = Chosen::default();
    let mut missing = Missing::new(project);
    for (name, setting) in &settings {
        missing.add(name, setting, &settings, &mut rules, source);
    }
    unknown(base, "", source);
    let mut overrides = Vec::new();
    let everywhere = rules.clone();
    let reach = reach(config);
    if let Ok((files, _)) = &reach {
        natives.everywhere(files, rules.native);
    }
    let is_on = |(_, level): (&String, &Value)| level.as_str() != Some("off");
    let mut has_native = everywhere.native.iter().any(is_on);
    match &places.scopes {
        None => put(&mut table, "rules", Value::Table(rules.rules)),
        Some(scopes) => {
            let scopes = scopes.iter();
            overrides.extend(scopes.map(|block| scope(block, rules.rules.clone())));
        }
    }
    let mut was_off = false;
    let own = config.get("overrides").and_then(Json::as_array);
    for (at, item) in own.into_iter().flatten().enumerate() {
        let globals = own_globals(item);
        if item.get("linter").is_none() && globals.is_empty() {
            continue;
        }
        let place = format!("overrides[{at}].");
        let blocks = Places::read(Some(item)).blocks();
        let blocks = cut(blocks, places.scopes.as_deref(), &place, source);
        if blocks.is_empty() {
            continue;
        }
        let mut merged = base.clone();
        if let Some(over) = item.pointer("/linter/rules") {
            crate::fmt::deep_merge(&mut merged, over.clone());
            unknown(over, &place, source);
        }
        let enabled = item.pointer("/linter/enabled").and_then(Json::as_bool);
        let is_off = enabled == Some(false);
        let is_on_again = was_off && enabled == Some(true);
        was_off |= is_off;
        let again = |name: &str| {
            let over = item.pointer("/linter/rules").filter(|_| at > 0);
            let rule = Rule::named(name);
            is_on_again
                || over
                    .zip(rule)
                    .is_some_and(|(over, rule)| names_it(over, rule))
        };
        let mut rules = Chosen::default();
        let after = project.settings(&merged);
        let nothing = BTreeMap::new();
        let in_force = if is_off { &nothing } else { &after };
        let added = after.keys().filter(|name| !settings.contains_key(*name));
        for name in settings.keys().chain(added) {
            let now = in_force.get(name).unwrap_or(&OFF);
            let differs = finds_something_else(settings.get(name), now)
                || *name == VARIABLES && takes_parameters(&settings) != takes_parameters(in_force);
            if differs || again(name) {
                missing.add(name, now, in_force, &mut rules, source);
            }
        }
        if !rules.native.is_empty() {
            has_native = true;
            if let Ok(reach) = &reach {
                let own = of_biome(std::iter::once(item));
                let left_out = own.1.clone();
                if let Some((files, _)) = below(reach, own, &place, source) {
                    natives.beside(&files, &left_out, rules.native, &everywhere.native);
                }
            }
        }
        if rules.rules.is_empty() && globals.is_empty() {
            continue;
        }
        overrides.extend(blocks.iter().map(|block| {
            let mut place = scope(block, rules.rules.clone());
            if let Value::Table(fields) = &mut place {
                put(fields, "globals", Value::Table(globals.clone()));
            }
            place
        }));
    }
    match &reach {
        Ok((_, exclude)) => natives.nowhere(exclude),
        Err(why) if has_native => {
            missing.styles.clear();
            source.lost("the rules for CSS, HTML and JSON", *why);
        }
        Err(_) => {}
    }
    if missing.imported.contains("noUndeclaredVariables") {
        let known = ["browser", "node"].map(|name| (name.to_owned(), true.into()));
        put(&mut table, "env", Value::Table(known.into_iter().collect()));
    }
    if !missing.typed.is_empty() {
        put(&mut table, "type_aware", Value::Boolean(true));
        let names: Vec<&str> = missing.typed.iter().copied().collect();
        source.imported(format!(
            "{} with `type_aware = true`: `oxlint-tsgolint` reads the types of the whole project for it, so every `rasp lint` takes longer, with its cache too: 0.6 s more on a website with 590 TypeScript files",
            names.join(", ")
        ));
    }
    let mut used = missing.tell(&everywhere.rules, source);
    used.retain(|plugin| *plugin != OF_BIOME);
    put(&mut table, "overrides", Value::Array(overrides));
    put(&mut table, "globals", Value::Table(own_globals(config)));
    if used.iter().any(|plugin| !DEFAULT_PLUGINS.contains(plugin)) {
        let all: BTreeSet<&str> = used.into_iter().chain(DEFAULT_PLUGINS).collect();
        let all = all.into_iter().map(|name| name.to_owned().into()).collect();
        put(&mut table, "plugins", Value::Array(all));
    }
    (table, natives.table())
}

fn reach(config: &Json) -> Result<Globs, &'static str> {
    let own = config.get("overrides").and_then(Json::as_array);
    let places = ["files", "linter"].iter().filter_map(|key| config.get(key));
    if takes_back(places.chain(own.into_iter().flatten())) {
        return Err(TAKEN_BACK.1);
    }
    let of_files = Places::of_files(config.get("files")).blocks();
    let of_linter = Places::read(config.get("linter")).blocks();
    if of_files.is_empty() || of_linter.is_empty() {
        return Err("Biome reads no file with these `includes`");
    }
    let of = |place: &str| of_biome(config.get(place).into_iter());
    let both = inside(&of("files"), of("linter"));
    both.ok().flatten().ok_or(UNCLEAR)
}

fn below(reach: &Globs, own: Globs, place: &str, source: &mut Source) -> Option<Globs> {
    let found = inside(reach, own);
    match found {
        Ok(None) => source.dropped(
            format!("{place}includes"),
            "Biome does not look at these files, because other `includes` leave them out",
        ),
        Err(Unclear) => source.lost(format!("{place}includes"), UNCLEAR),
        Ok(Some(_)) => {}
    }
    found.ok().flatten()
}

fn takes_parameters(settings: &BTreeMap<&str, Setting>) -> bool {
    settings
        .get(PARAMETERS)
        .is_some_and(|setting| setting.level != "off")
}

fn unused(level: &str, settings: &BTreeMap<&str, Setting>) -> Value {
    if level == "off" {
        return level.into();
    }
    let args = if takes_parameters(settings) {
        "all"
    } else {
        "none"
    };
    let mut table = Table::new();
    for (key, value) in [
        ("level", level),
        ("args", args),
        ("argsIgnorePattern", "^_"),
        ("caughtErrorsIgnorePattern", "^_"),
        ("varsIgnorePattern", "^_"),
    ] {
        put(&mut table, key, value.into());
    }
    put(&mut table, "ignoreRestSiblings", true.into());
    Value::Table(table)
}

fn like_biome(rule: &str, level: &str) -> Value {
    let level = Value::String(level.to_owned());
    let options = OPTIONS_LIKE_BIOME.iter().find(|(name, _)| *name == rule);
    match options {
        Some((_, options)) if level.as_str() != Some("off") => {
            let mut table: Table = toml::from_str(options).unwrap_or_default();
            put(&mut table, "level", level);
            Value::Table(table)
        }
        _ => level,
    }
}

fn other_actions(config: &Json) -> Vec<String> {
    if config.pointer("/assist/enabled") == Some(&Json::Bool(false)) {
        return Vec::new();
    }
    let groups = config.pointer("/assist/actions").and_then(Json::as_object);
    groups
        .into_iter()
        .flatten()
        .filter_map(|(group, actions)| Some((group, actions.as_object()?)))
        .flat_map(|(group, actions)| actions.iter().map(move |action| (group, action)))
        .filter(|(_, (name, value))| {
            *name != ORGANIZER_OF_BIOME && level(value).is_some_and(|level| level != "off")
        })
        .map(|(group, (name, _))| format!("{group}/{name}"))
        .collect()
}

fn organizer(config: &Json) -> Option<&Json> {
    let is_off = |place: &str| config.pointer(place) == Some(&Json::Bool(false));
    if is_off("/assist/enabled")
        || is_off("/javascript/assist/enabled")
        || is_off("/organizeImports/enabled")
    {
        return None;
    }
    let none = &Json::Null;
    let actions = config.pointer("/assist/actions").unwrap_or(none);
    let group = actions.get("source").unwrap_or(none);
    let own = group.get(ORGANIZER_OF_BIOME).unwrap_or(none);
    let is_on = level(own).or_else(|| level(group)).map_or_else(
        || preset(group).or_else(|| preset(actions)) != Some("none"),
        |level| level != "off",
    );
    is_on.then(|| own.get("options").unwrap_or(none))
}

fn organizer_setting(options: Option<&Json>, source: &mut Source) -> Value {
    let Some(options) = options else {
        return Value::String("off".to_owned());
    };
    let error = Value::String("error".to_owned());
    match to_toml(options) {
        Some(Value::Table(mut table)) if !table.is_empty() => {
            put(&mut table, "level", error);
            Value::Table(table)
        }
        None if !options.is_null() => {
            source.lost(
                "the options of source/organizeImports",
                "TOML cannot say `null`, which they hold",
            );
            error
        }
        _ => error,
    }
}

fn organize(config: &Json, table: &mut Table, source: &mut Source) {
    let only = |value: Value| Table::from_iter([(ORGANIZER.to_owned(), value)]);
    let everywhere = organizer(config);
    let places = Places::read(config.get("assist"));
    let scopes = (!places.is_everywhere()).then(|| places.blocks());
    let mut first = Vec::new();
    if everywhere.is_some() {
        let value = organizer_setting(everywhere, source);
        if let Some(blocks) = &scopes {
            first.extend(blocks.iter().map(|block| scope(block, only(value.clone()))));
        } else {
            let rules = table
                .entry("rules")
                .or_insert_with(|| Value::Table(Table::new()));
            if let Value::Table(rules) = rules {
                put(rules, ORGANIZER, value);
            }
        }
        source.imported("source/organizeImports");
    }
    let mut last = Vec::new();
    let own = config.get("overrides").and_then(Json::as_array);
    for (at, item) in own.into_iter().flatten().enumerate() {
        let Some(over) = item.get("assist") else {
            continue;
        };
        let mut merged = config.clone();
        crate::fmt::deep_merge(&mut merged, json!({ "assist": over }));
        let now = organizer(&merged);
        if now != everywhere {
            let value = organizer_setting(now, source);
            let blocks = Places::read(Some(item)).blocks();
            let place = format!("overrides[{at}].");
            let blocks = cut(blocks, scopes.as_deref(), &place, source);
            last.extend(blocks.iter().map(|block| scope(block, only(value.clone()))));
        }
    }
    if first.is_empty() && last.is_empty() {
        return;
    }
    let overrides = table
        .entry("overrides")
        .or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(overrides) = overrides {
        drop(overrides.splice(0..0, first));
        overrides.extend(last);
    }
}

fn own_globals(config: &Json) -> Table {
    let globals = config.pointer("/javascript/globals");
    globals
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .filter_map(|name| Some((name.as_str()?.to_owned(), "readonly".to_owned().into())))
        .collect()
}

struct Missing<'p> {
    project: &'p Project,
    used: BTreeSet<&'static str>,
    imported: BTreeSet<&'static str>,
    styles: BTreeSet<&'static str>,
    recommended: BTreeSet<String>,
    typed: BTreeSet<&'static str>,
    off: BTreeSet<String>,
    unused: BTreeSet<String>,
    foreign: BTreeSet<String>,
    narrower: BTreeSet<String>,
    skipped: BTreeMap<(&'static str, bool), BTreeSet<String>>,
    elsewhere: BTreeMap<&'static str, BTreeSet<String>>,
    within: BTreeMap<&'static str, BTreeSet<String>>,
}

impl<'p> Missing<'p> {
    const fn new(project: &'p Project) -> Self {
        Self {
            project,
            used: BTreeSet::new(),
            imported: BTreeSet::new(),
            styles: BTreeSet::new(),
            recommended: BTreeSet::new(),
            typed: BTreeSet::new(),
            off: BTreeSet::new(),
            unused: BTreeSet::new(),
            foreign: BTreeSet::new(),
            narrower: BTreeSet::new(),
            skipped: BTreeMap::new(),
            elsewhere: BTreeMap::new(),
            within: BTreeMap::new(),
        }
    }

    fn add(
        &mut self,
        name: &str,
        setting: &Setting,
        all: &BTreeMap<&str, Setting>,
        rules: &mut Chosen,
        source: &mut Source,
    ) {
        let Some(rule) = Rule::named(name) else {
            return;
        };
        let shown = format!("{}/{}", rule.group, rule.name);
        let languages = self.project.languages.iter();
        for id in languages.filter_map(|language| rule.native_for(language)) {
            let value = native::setting(setting.level, to_toml(&setting.options));
            put(&mut rules.native, id, value);
            _ = self.styles.insert(id);
            if rule.language == native::language_of(id) {
                return;
            }
        }
        let mut equal = rule.equal(self.project);
        if let Some(typed) = rule.typed.filter(|_| self.project.can_read_types) {
            equal.push(typed);
            if setting.level != "off" {
                _ = self.typed.insert(rule.name);
            }
        }
        if equal.is_empty() {
            match (rule.typed, rule.within) {
                _ if setting.level == "off" => drop(self.off.insert(shown)),
                _ if rule.is_syntax => {
                    source.dropped(shown, "a syntax error, which rasp always reports");
                }
                _ if rule.language == Some(OF_BIOME) => {
                    source.dropped(shown, "about biome.json itself");
                }
                _ if rule
                    .language
                    .is_some_and(|it| !self.project.languages.contains(it)) =>
                {
                    _ = self.unused.insert(shown);
                }
                _ if !setting.is_explicit && self.project.lacks_the_library_of(rule) => {
                    _ = self.foreign.insert(shown);
                }
                (_, Some(wider)) => {
                    _ = self.within.entry(wider).or_default().insert(shown);
                }
                (Some(typed), None) => source.lost(
                    shown,
                    format!("its equal {typed} reads types: add `oxlint-tsgolint` to the devDependencies, install it and run `rasp config migrate` again"),
                ),
                (None, None) if setting.is_explicit => source.lost(shown, "rasp has no equal rule"),
                (None, None) => drop(self.recommended.insert(shown)),
            }
            return;
        }
        let languages = rule
            .also
            .iter()
            .filter(|language| setting.level != "off" && rule.native_for(language).is_none());
        for language in languages.filter(|it| self.project.languages.contains(*it)) {
            let rules = self.elsewhere.entry(*language).or_default();
            _ = rules.insert(shown.clone());
        }
        if let Some(gap) = rule.skips.filter(|gap| self.project.gaps.contains(gap))
            && setting.level != "off"
        {
            let rules = self.skipped.entry((gap, setting.is_explicit));
            _ = rules.or_default().insert(shown.clone());
        }
        let reports_null = setting.options == json!({ "ignoreNull": false });
        let is_about_null = rule.name == "noDoubleEquals"
            && (reports_null || setting.options == json!({ "ignoreNull": true }));
        let has_options =
            !setting.options.is_null() && setting.options != json!({}) && !is_about_null;
        let is_copied = equal.iter().all(|name| name.starts_with(COPIED));
        if has_options && !is_copied && setting.level != "off" {
            source.lost(
                format!("the options of {shown}"),
                format!("{} runs with its defaults", equal.join(" and ")),
            );
        }
        for name in equal {
            if let Some((canonical, plugin)) = crate::oxlint::rule(name) {
                self.used.extend(plugin);
                let level = strongest(name, setting.level, all);
                let value = match to_toml(&setting.options) {
                    Some(Value::Table(mut own)) if is_copied && level != "off" && has_options => {
                        put(&mut own, "level", level.into());
                        Value::Table(own)
                    }
                    _ if is_about_null && reports_null => level.into(),
                    _ if rule.name == VARIABLES => unused(level, all),
                    _ => like_biome(name, level),
                };
                put(&mut rules.rules, &canonical, value);
            }
        }
        if rule.is_narrower && setting.level != "off" {
            if !setting.is_explicit && self.project.lacks_the_library_of(rule) {
                _ = self.foreign.insert(shown);
            } else {
                _ = self.narrower.insert(shown);
            }
        } else {
            _ = self.imported.insert(rule.name);
        }
    }

    fn tell(self, rules: &Table, source: &mut Source) -> BTreeSet<&'static str> {
        for (wider, names) in self.within {
            let is_on = crate::oxlint::rule(wider)
                .and_then(|(name, _)| rules.get(&name))
                .is_some_and(|level| level.as_str() != Some("off"));
            let names = names.into_iter().collect::<Vec<_>>().join(", ");
            if is_on {
                source.dropped(names, format!("{wider} finds it as well"));
            } else {
                source.lost(
                    names,
                    format!("turn on {wider}, which finds more than this"),
                );
            }
        }
        let list = |names: BTreeSet<String>| names.into_iter().collect::<Vec<_>>().join(", ");
        if !self.imported.is_empty() {
            source.imported(format!(
                "{} that rasp has as well",
                crate::style::plural(self.imported.len(), "rule")
            ));
        }
        if !self.styles.is_empty() {
            source.imported(format!(
                "{} for CSS, HTML or JSON into [rules], which `rasp check` runs",
                crate::style::plural(self.styles.len(), "rule")
            ));
        }
        for (language, names) in self.elsewhere {
            source.lost(
                list(names),
                format!("rasp finds it in JavaScript and TypeScript, not in the {language} files"),
            );
        }
        for ((skipped, is_explicit), names) in self.skipped {
            let Some((.., why)) = GAPS.iter().find(|(gap, ..)| *gap == skipped) else {
                continue;
            };
            if is_explicit {
                source.lost(list(names), *why);
            } else {
                source.dropped(list(names), *why);
            }
        }
        if !self.narrower.is_empty() {
            source.lost(
                format!("the rest of {}", list(self.narrower)),
                "the equal rule is on, but it finds less than Biome's",
            );
        }
        if !self.recommended.is_empty() {
            source.lost(
                list(self.recommended),
                "recommended by Biome, and rasp has no equal rule",
            );
        }
        if !self.unused.is_empty() {
            source.dropped(
                list(self.unused),
                "for a language that this project has no files of or does not lint",
            );
        }
        if !self.foreign.is_empty() {
            source.dropped(
                list(self.foreign),
                "for a library that is not in package.json",
            );
        }
        if !self.off.is_empty() {
            source.dropped(list(self.off), "off, and rasp has no equal rule");
        }
        self.used
    }
}

fn strongest(equal: &str, level: &'static str, all: &BTreeMap<&str, Setting>) -> &'static str {
    let rank = |level: &&str| ["off", "warn", "error"].iter().position(|one| one == level);
    RULES
        .iter()
        .filter(|rule| rule.equal.contains(&equal))
        .filter_map(|rule| Some(all.get(rule.name)?.level))
        .chain([level])
        .max_by_key(rank)
        .unwrap_or(level)
}

fn unknown(rules: &Json, place: &str, source: &mut Source) {
    for (group, rules) in rules.as_object().into_iter().flatten() {
        for (name, value) in rules.as_object().into_iter().flatten() {
            if level(value).is_some() && Rule::named(name).is_none() {
                source.lost(
                    format!("{place}{group}/{name}"),
                    "not a rule of the Biome that rasp knows",
                );
            }
        }
    }
}

fn scope(block: &Block, rules: Table) -> Value {
    let list = |globs: &[String]| {
        let globs = globs.iter().map(|glob| Value::String(glob.clone()));
        Value::Array(globs.collect())
    };
    let mut table = Table::new();
    put(&mut table, "files", list(&block.files));
    put(&mut table, "exclude_files", list(&block.exclude));
    put(&mut table, "rules", Value::Table(rules));
    Value::Table(table)
}

type Pairs = BTreeSet<(String, String)>;

fn found_by_rasp(top: &Path) -> Result<Pairs> {
    let report: Json = serde_json::from_slice(&crate::oxlint::report(top)?)?;
    let found = report.get("diagnostics").and_then(Json::as_array);
    let native = native::found(top)?;
    Ok(found
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let file = item.get("filename")?.as_str()?.replace('\\', "/");
            let (plugin, rule) = item.get("code")?.as_str()?.split_once('(')?;
            let plugin = plugin.trim_start_matches("eslint-plugin-");
            let rule = format!("{plugin}/{}", rule.trim_end_matches(')'));
            Some((file, crate::oxlint::rule(&rule)?.0))
        })
        .chain(native)
        .collect())
}

fn found_by_biome(top: &Path) -> Result<Option<Pairs>> {
    let names: &[&str] = if cfg!(windows) {
        &["biome.cmd", "biome.exe"]
    } else {
        &["biome"]
    };
    let folder = top.join("node_modules").join(".bin");
    let Some(biome) = names
        .iter()
        .map(|name| folder.join(name))
        .find(|path| path.is_file())
    else {
        return Ok(None);
    };
    let output = Command::new(biome)
        .args([
            "check",
            "--formatter-enabled=false",
            "--reporter=json",
            "--max-diagnostics=none",
        ])
        .current_dir(top)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .context("cannot start Biome")?;
    let report: Json =
        serde_json::from_slice(&output.stdout).context("cannot read the report of Biome")?;
    let found = report.get("diagnostics").and_then(Json::as_array);
    Ok(Some(
        found
            .into_iter()
            .flatten()
            .filter_map(|item| {
                let category = item.get("category")?.as_str()?;
                let category = category
                    .strip_prefix("lint/")
                    .or_else(|| category.strip_prefix("assist/"))?;
                let path = item.pointer("/location/path")?;
                let path = path.as_str().or_else(|| path.get("file")?.as_str())?;
                let path = path.trim_start_matches("./").replace('\\', "/");
                Some((path, category.rsplit('/').next()?.to_owned()))
            })
            .collect(),
    ))
}

const NAMED: usize = 3;

pub(super) struct Settled {
    pub(super) notes: Vec<String>,
    pub(super) unproven: Option<String>,
}

pub(super) fn settle(next: &Files, config: &Path, kept: &mut Originals) -> Result<Settled> {
    let theirs = found_by_biome(&next.top);
    let before = found_by_rasp(&next.top)?;
    next.save_on_trial()?;
    if reads_html(&crate::engine::read_text(config)?) {
        crate::oxlint::read_html();
    }
    let mut after = found_by_rasp(&next.top)?;
    let equal = equal_rules();
    let set = rules_set(&crate::engine::read_text(config)?);
    let known: BTreeSet<&String> = before.iter().map(|(_, rule)| rule).collect();
    let extra: BTreeSet<String> = after
        .iter()
        .map(|(_, rule)| rule)
        .filter(|rule| !known.contains(rule) && !set.contains(*rule))
        .cloned()
        .collect();
    let mut notes = Vec::new();
    if !extra.is_empty() {
        turn_off(config, &extra, kept)?;
        after = found_by_rasp(&next.top)?;
        let extra: Vec<String> = extra.into_iter().collect();
        notes.push(format!(
            "turned off {}: they come with the plugins, and neither Biome nor rasp reported them before",
            extra.join(", ")
        ));
    }
    let theirs = match theirs {
        Ok(Some(theirs)) => theirs,
        Ok(None) => {
            notes.extend(found_anew(&before, &after, &set));
            return Ok(Settled {
                notes,
                unproven: Some(
                    "Biome is not in node_modules, so nothing shows that both find the same"
                        .to_owned(),
                ),
            });
        }
        Err(error) => {
            return Ok(Settled {
                notes,
                unproven: Some(format!("{error:#}")),
            });
        }
    };
    let names = |rule: &str| equal.get(rule).into_iter().flatten().copied();
    let all: BTreeSet<(&str, &str)> = after
        .iter()
        .flat_map(|(file, rule)| names(rule).map(move |name| (file.as_str(), name)))
        .collect();
    let moved: BTreeSet<&str> = set.iter().flat_map(|rule| names(rule)).collect();
    let (same, lost): (Vec<_>, Vec<_>) = theirs
        .iter()
        .filter(|(_, rule)| moved.contains(rule.as_str()))
        .map(|(file, rule)| (file.as_str(), rule.as_str()))
        .partition(|pair| all.contains(pair));
    let (known, stricter): (Vec<_>, Vec<_>) = after
        .iter()
        .filter(|(file, rule)| {
            set.contains(rule)
                && equal.contains_key(rule)
                && !names(rule).any(|name| theirs.contains(&(file.clone(), name.to_owned())))
        })
        .partition(|pair| before.contains(*pair));
    for (rule, files) in by_rule(&lost) {
        notes.push(format!("  only Biome: {rule} in {files}"));
    }
    for (found, start) in [
        (&stricter, "stricter than before"),
        (&known, "as strict as before"),
    ] {
        for (rule, files) in by_rule(&named(found)) {
            let names = names(rule).collect::<Vec<_>>().join(" and ");
            notes.push(format!(
                "{start}: {rule} finds more than Biome's {names}, in {files}"
            ));
        }
    }
    let has_comments = |file: &str| {
        rasp_write::read(&next.top.join(file))
            .is_ok_and(|text| memchr::memmem::find(&text, b"biome-ignore").is_some())
    };
    if stricter
        .iter()
        .chain(&known)
        .any(|(file, _)| has_comments(file))
    {
        notes.push(
            "a `biome-ignore` comment turns off only the rules whose name starts with `biome/`: write `oxlint-disable-next-line` and the name of the rule instead"
                .to_owned(),
        );
    }
    if !stricter.is_empty() {
        notes.push(
            "repair what the stricter rules find, or turn such a rule off in [lint.javascript]"
                .to_owned(),
        );
    }
    if lost.is_empty() {
        notes.push(format!(
            "`rasp lint` finds everything that Biome finds with the imported rules: {} compared",
            same.len()
        ));
    }
    Ok(Settled {
        notes,
        unproven: (!lost.is_empty()).then(|| {
            format!(
                "Biome finds {} that rasp does not",
                crate::style::plural(lost.len(), "place")
            )
        }),
    })
}

fn reads_html(text: &str) -> bool {
    let config: Json = toml::from_str(text).unwrap_or_default();
    config.pointer("/lint/javascript/html") == Some(&Json::Bool(true))
}

fn equal_rules() -> BTreeMap<String, BTreeSet<&'static str>> {
    let mut equal: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    for (name, theirs) in RULES
        .iter()
        .flat_map(|rule| {
            let equal = rule.equal.iter().copied().chain(rule.typed);
            let equal = equal.chain(rule.within);
            equal.map(|name| (name, rule.name))
        })
        .chain([(ORGANIZER, ORGANIZER_OF_BIOME)])
    {
        if let Some((name, _)) = crate::oxlint::rule(name) {
            _ = equal.entry(name).or_default().insert(theirs);
        }
    }
    for rule in RULES.iter() {
        for id in &rule.native {
            _ = equal.entry((*id).to_owned()).or_default().insert(rule.name);
        }
    }
    equal
}

fn found_anew(
    before: &BTreeSet<(String, String)>,
    after: &BTreeSet<(String, String)>,
    set: &BTreeSet<String>,
) -> Option<String> {
    let mut files: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, rule) in after
        .difference(before)
        .filter(|(_, rule)| set.contains(rule))
    {
        *files.entry(rule).or_default() += 1;
    }
    let rules = files
        .into_iter()
        .map(|(rule, count)| format!("{rule} in {}", crate::style::plural(count, "file")));
    let rules = rules.collect::<Vec<_>>().join(", ");
    (!rules.is_empty()).then(|| {
        format!(
            "new findings of the imported rules: {rules}; some find more than the rule of Biome, so install Biome and run `rasp config migrate` again to see which"
        )
    })
}

fn named<'a>(pairs: &[&'a (String, String)]) -> Vec<(&'a str, &'a str)> {
    let both = pairs.iter();
    both.map(|(file, rule)| (file.as_str(), rule.as_str()))
        .collect()
}

fn by_rule<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<(&'a str, String)> {
    let mut rules: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (file, rule) in pairs {
        rules.entry(rule).or_default().push(file);
    }
    let line = |(rule, files): (&'a str, Vec<&str>)| {
        let named = files.iter().take(NAMED).copied().collect::<Vec<_>>();
        let more = match files.len().saturating_sub(NAMED) {
            0 => String::new(),
            more => format!(" and {}", crate::style::plural(more, "more file")),
        };
        (rule, format!("{}{more}", named.join(", ")))
    };
    rules.into_iter().map(line).collect()
}

fn rules_set(text: &str) -> BTreeSet<String> {
    let config: Json = toml::from_str(text).unwrap_or_default();
    let own = config.pointer("/lint/javascript").unwrap_or(&Json::Null);
    let scopes = |table: &Json| {
        let overrides = table.get("overrides").and_then(Json::as_array);
        let overrides = overrides.cloned().unwrap_or_default();
        std::iter::once(table.clone()).chain(overrides)
    };
    let native = scopes(&config).flat_map(|scope| {
        let rules = scope.get("rules").and_then(Json::as_object);
        rules.cloned().unwrap_or_default()
    });
    let native = native.filter(|(rule, _)| native::language_of(rule).is_some());
    scopes(own)
        .filter_map(|scope| scope.get("rules")?.as_object().cloned())
        .flatten()
        .chain(native)
        .filter(|(_, level)| *level != "off")
        .map(|(name, _)| name)
        .collect()
}

fn turn_off(config: &Path, rules: &BTreeSet<String>, kept: &mut Originals) -> Result<()> {
    let text = crate::engine::read_text(config)?;
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    if let Some(table) = super::own::table_at(&mut doc, PATH) {
        let own = table
            .entry("rules")
            .or_insert(toml_edit::Item::Table(toml_edit::Table::new()));
        for rule in rules {
            if let Some(own) = own.as_table_like_mut() {
                drop(own.insert(rule, toml_edit::value("off")));
            }
        }
    }
    let mut after = doc.to_string();
    if text.contains("\r\n") {
        after = crate::engine::like(&text, &after);
    }
    kept.will_be(config, &after);
    crate::write::on_trial(config, || crate::write::amend(config, Some(&text), &after))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{OPTIONS_LIKE_BIOME, by_rule, like_biome};

    #[test]
    fn a_rule_that_finds_more_than_biome_gets_the_options_to_find_the_same() {
        for (rule, options) in OPTIONS_LIKE_BIOME {
            let (name, _) = crate::oxlint::rule(rule).unwrap();
            assert_eq!(name, rule);
            let set = like_biome(rule, "error");
            assert_eq!(set["level"].as_str(), Some("error"));
            let options: toml::Table = toml::from_str(options).unwrap();
            assert!(
                options
                    .iter()
                    .all(|(key, value)| set.get(key) == Some(value))
            );
            assert_eq!(like_biome(rule, "off").as_str(), Some("off"));
        }
        assert_eq!(like_biome("no-var", "warn").as_str(), Some("warn"));
    }

    #[test]
    fn differences_are_one_line_for_each_rule() {
        let pairs = [
            ("a.ts", "prefer-const"),
            ("a.ts", "no-var"),
            ("b.ts", "prefer-const"),
            ("c.ts", "prefer-const"),
            ("d.ts", "prefer-const"),
        ];
        assert_eq!(
            by_rule(&pairs),
            [
                ("no-var", "a.ts".to_owned()),
                (
                    "prefer-const",
                    "a.ts, b.ts, c.ts and 1 more file".to_owned()
                ),
            ]
        );
    }
}
