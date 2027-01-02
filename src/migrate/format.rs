use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::Result;
use serde_json::{Map, Value as Json};
use toml::{Table, Value};

use super::globs::{TAKEN_BACK, takes_back};
use super::own::{Move, Proof};
use super::{BIOME, Files, Removal, Source};
use crate::fmt::{OXFMT_FILES, PRETTIER_FILES};

const PATH: &[&str] = &["fmt"];
const TARGET: &str = "[fmt] in rasp.toml";
const BESIDE: &[&str] = &["off", "strict", "shell", "go", "java", "python", "swift"];
const IGNORE: &str = ".prettierignore";
const SECTIONS: [&str; 8] = [
    "javascript",
    "json",
    "markdown",
    "css",
    "html",
    "yaml",
    "toml",
    "graphql",
];
const OF_BIOME: [&str; 5] = ["javascript", "json", "css", "graphql", "html"];
const SILENT: [&str; 4] = ["$schema", "overrides", "filepath", "editorconfig"];
const PARSER_FLAGS: [(&str, &str); 6] = [
    ("unsafeParameterDecoratorsEnabled", "parameter_decorators"),
    ("allowComments", "json_comments"),
    ("allowTrailingCommas", "json_trailing_commas"),
    ("cssModules", "css_modules"),
    ("tailwindDirectives", "css_tailwind"),
    ("allowWrongLineComments", "css_line_comments"),
];
const LEFT_TO_DELETE: &str =
    "rasp does not delete this config; remove it once you have checked the result";
const PYTHON: &[&str] = &["py", "pyi", "ipynb"];
const LEFT_BY_BIOME: [(&str, &[&str]); 4] = [
    ("markdown", &["md", "markdown", "mdx"]),
    ("yaml", &["yml", "yaml"]),
    ("toml", &["toml"]),
    ("html", &["html", "htm"]),
];
const FILES_OF_BIOME: [(&str, &[&str]); 5] = [
    (
        "javascript",
        &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"],
    ),
    (
        "json",
        &["json", "jsonc", "jsonld", "webapp", "webmanifest"],
    ),
    ("css", &["css"]),
    ("graphql", &["graphql", "gql"]),
    ("html", &["html", "htm", "vue", "svelte", "astro"]),
];
const READ_OF_A_SECTION: [&str; 6] = [
    "assist",
    "experimentalFullSupportEnabled",
    "formatter",
    "globals",
    "linter",
    "parser",
];
const READ_OF_BIOME: [&str; 14] = [
    "assist",
    "organizeImports",
    "$schema",
    "root",
    "extends",
    "vcs",
    "files",
    "formatter",
    "linter",
    "javascript",
    "json",
    "css",
    "graphql",
    "html",
];

struct Prettier {
    name: String,
    removal: Option<Removal>,
    config: std::result::Result<Json, String>,
}

pub(super) fn moves(files: &Files) -> Result<Vec<Move>> {
    if let Some(name) = OXFMT_FILES.iter().find(|name| files.has(name)) {
        return Ok(of_oxfmt(files, name));
    }
    let step = |source, table| moved(source, table, Proof::Format);
    if let Some(name) = BIOME.iter().find(|name| files.has(name)) {
        let (config, notes) = crate::fmt::biome_with_notes(&files.path(name))?;
        let formats = config.pointer("/formatter/enabled") != Some(&Json::Bool(false));
        if formats || prettier_config(files).is_none() {
            return of_biome(files, name, &config, notes);
        }
    }
    let Some(found) = prettier_config(files) else {
        return ignored(files, Vec::new(), Table::new(), step);
    };
    let mut source = Source::new(found.name.as_str(), TARGET);
    let config = match found.config {
        Ok(config) => config,
        Err(reason) => {
            source.lost(found.name, reason);
            if files.has(IGNORE) {
                source.lost(IGNORE, "it stays beside the config that was not read");
            }
            return Ok(step(source, Table::new()));
        }
    };
    if found.removal.is_none() {
        source.dropped(found.name, LEFT_TO_DELETE);
    }
    let table = prettier(files, &config, &mut source);
    let paths = match found.removal {
        Some(Removal::Files(paths)) => paths,
        None if files.has(IGNORE) => Vec::new(),
        Some(Removal::PackageKey(key)) if files.has(IGNORE) => {
            return ignored(files, Vec::new(), table, |ignore, table| {
                let mut source = with_ignored(source, ignore);
                if let Some(Removal::Files(paths)) = source.removal {
                    source.removal = Some(Removal::KeyAndFiles(key, paths));
                }
                step(source, table)
            });
        }
        removal => {
            source.removal = removal;
            return Ok(step(source, table));
        }
    };
    ignored(files, paths, table, |ignore, table| {
        step(with_ignored(source, ignore), table)
    })
}

fn moved(source: Source, table: Table, proof: Proof) -> Vec<Move> {
    vec![Move {
        source,
        path: PATH,
        beside: BESIDE,
        native: None,
        table,
        proof,
        is_draft: false,
    }]
}

fn of_oxfmt(files: &Files, name: &str) -> Vec<Move> {
    let mut source = Source::new(name, TARGET);
    source.lost(
        "the whole file",
        "[fmt] has no style with the defaults of oxfmt, so `rasp fmt` goes on reading it",
    );
    if let Some(found) = prettier_config(files) {
        source.lost(
            found.name,
            format!("`rasp fmt` follows {name} and never read it here"),
        );
    }
    moved(source, Table::new(), Proof::Format)
}

fn of_biome(files: &Files, name: &str, config: &Json, notes: Vec<String>) -> Result<Vec<Move>> {
    let mut source = Source::new(format!("the formatter settings of {name}"), TARGET);
    for note in notes {
        source.lost("extends", note);
    }
    extended_below(files, name, &mut source);
    let own = config.get("overrides").and_then(Json::as_array);
    let places = ["files", "formatter"]
        .iter()
        .filter_map(|key| config.get(key));
    if takes_back(places.chain(own.into_iter().flatten())) {
        source.lost(TAKEN_BACK.0, TAKEN_BACK.1);
        return Ok(moved(source, Table::new(), Proof::Format));
    }
    let mut done = Vec::new();
    #[cfg(feature = "js")]
    let has_linter = config.pointer("/linter/enabled") != Some(&Json::Bool(false));
    #[cfg(feature = "js")]
    let is_read_twice = has_linter || !super::biome::moves(files)?.is_empty();
    #[cfg(not(feature = "js"))]
    let is_read_twice = false;
    if !is_read_twice {
        done.push(files.path(name));
    }
    let mut table = biome(files, config, &mut source);
    let mut proof = Proof::Format;
    if let Some(Prettier {
        name: prettier,
        removal,
        config: own,
    }) = prettier_config(files)
    {
        proof = Proof::FormatBesidePrettier;
        source.dropped(
            format!("{prettier} for the files that Biome formats"),
            format!("{name} decides there, and `rasp fmt` followed {prettier} until now"),
        );
        source.name = format!("{} and {prettier}", source.name);
        match own {
            Ok(own) => beside_biome(files, &own, &mut table, &mut source),
            Err(reason) => source.lost(prettier.clone(), reason),
        }
        match removal {
            Some(Removal::Files(paths)) => done.extend(paths),
            Some(_) => source.lost(prettier, "move it into [fmt] and delete it by hand"),
            None => source.dropped(prettier, LEFT_TO_DELETE),
        }
    }
    if files.has(IGNORE) {
        return ignored(files, done, table, |ignore, table| {
            moved(with_ignored(source, ignore), table, proof)
        });
    }
    if !done.is_empty() {
        source.removal = Some(Removal::Files(done));
    }
    Ok(moved(source, table, proof))
}

pub(super) fn extended_below(files: &Files, name: &str, source: &mut Source) {
    let root = dunce::canonicalize(files.path(name)).ok();
    let below =
        with_names(files, BIOME).filter(|path| path.parent() != Some(files.path("").as_path()));
    for path in below {
        let text = crate::engine::read_text(&path).unwrap_or_default();
        let config = crate::deep_json::from_str::<Json>(&text).unwrap_or_default();
        let extends = config.get("extends").unwrap_or(&Json::Null);
        let listed = extends.as_array().into_iter().flatten().chain([extends]);
        let folder = path.parent().unwrap_or(&path);
        let is_needed = listed.filter_map(Json::as_str).any(|one| {
            one == "//" || (root.is_some() && dunce::canonicalize(folder.join(one)).ok() == root)
        });
        if is_needed {
            source.lost(
                format!("what {} takes from {name}", files.shown(&path)),
                "it extends this file, so write the settings of that folder into a rasp.toml there first",
            );
        }
    }
}

fn with_ignored(mut source: Source, ignore: Source) -> Source {
    source.imported.extend(ignore.imported);
    if !ignore.name.is_empty() && !source.name.is_empty() {
        source.name = format!("{} and {IGNORE}", source.name);
    }
    source.removal = ignore.removal;
    source
}

fn ignored(
    files: &Files,
    mut paths: Vec<PathBuf>,
    mut table: Table,
    step: impl FnOnce(Source, Table) -> Vec<Move>,
) -> Result<Vec<Move>> {
    let path = files.path(IGNORE);
    let text = files.read(&path)?;
    if text.is_none() && paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut source = Source::new(if text.is_some() { IGNORE } else { "" }, TARGET);
    if let Some(text) = text {
        let patterns: Vec<Value> = text
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .filter(|line| !line.trim_start_matches('!').starts_with("./"))
            .map(|line| Value::String(line.to_owned()))
            .collect();
        source.imported(crate::style::plural(patterns.len(), "excluded pattern"));
        if !patterns.is_empty() {
            drop(table.insert("exclude".to_owned(), Value::Array(patterns)));
        }
        paths.push(path);
    }
    source.removal = Some(Removal::Files(paths));
    Ok(step(source, table))
}

fn prettier_config(files: &Files) -> Option<Prettier> {
    PRETTIER_FILES.iter().find_map(|name| {
        let path = files.path(name);
        let config = if files.has(name) {
            crate::fmt::prettier_value(&path).transpose()?
        } else {
            return None;
        };
        let in_manifest = name.starts_with("package.");
        let is_code = [".js", ".cjs", ".mjs", ".ts", ".cts", ".mts"]
            .iter()
            .any(|ending| name.ends_with(ending));
        Some(Prettier {
            name: if in_manifest {
                format!("`prettier` in {name}")
            } else {
                (*name).to_owned()
            },
            removal: match *name {
                "package.json" => Some(Removal::PackageKey("prettier")),
                _ if in_manifest || is_code => None,
                _ => Some(Removal::Files(vec![path])),
            },
            config: config.map_err(|error| format!("{error:#}")),
        })
    })
}

pub(super) fn has_files(files: &Files, extensions: &[&str]) -> bool {
    with_extensions(files, extensions).next().is_some()
}

pub(super) fn with_names(files: &Files, names: &[&str]) -> impl Iterator<Item = PathBuf> {
    crate::engine::walk(std::slice::from_ref(&files.top), true)
        .into_iter()
        .filter(|entry| {
            let name = entry.path.file_name().and_then(|it| it.to_str());
            !entry.is_dir && name.is_some_and(|it| names.contains(&it))
        })
        .map(|entry| entry.path)
}

pub(super) fn with_extensions(files: &Files, extensions: &[&str]) -> impl Iterator<Item = PathBuf> {
    crate::engine::walk(std::slice::from_ref(&files.top), true)
        .into_iter()
        .filter(|entry| {
            let extension = entry.path.extension().and_then(|it| it.to_str());
            !entry.is_dir && extension.is_some_and(|it| extensions.contains(&it))
        })
        .map(|entry| entry.path)
}

fn snake(key: &str) -> String {
    let mut name = String::new();
    let mut was_upper = true;
    for letter in key.chars() {
        if letter.is_ascii_uppercase() && !was_upper {
            name.push('_');
        }
        was_upper = letter.is_ascii_uppercase();
        name.push(letter.to_ascii_lowercase());
    }
    name
}

fn plain(value: &Json) -> Option<Value> {
    match value {
        Json::Bool(value) => Some(Value::Boolean(*value)),
        Json::Number(number) => number.as_i64().map(Value::Integer),
        Json::String(text) => Some(Value::String(text.clone())),
        _ => None,
    }
}

fn prettier_options(map: &Map<String, Json>, place: &str, source: &mut Source) -> Table {
    let mut table = Table::new();
    for (key, value) in map {
        if SILENT.contains(&key.as_str()) {
            continue;
        }
        let mut named = format!("{place}{key}");
        if key == "plugins" {
            let unread = crate::fmt::unread_plugins(value);
            if unread.is_empty() {
                continue;
            }
            if value.is_array() {
                named = format!("{named} {}", unread.join(", "));
            }
        }
        if !crate::fmt::PRETTIER_KEYS.contains(&key.as_str()) {
            source.dropped(named, "rasp does not have it and ignored it before");
            continue;
        }
        let value = match (key.as_str(), value) {
            ("astroCompressHTML", Json::Bool(true)) => Some(Value::String("html".to_owned())),
            ("astroCompressHTML", Json::Bool(false)) => Some(Value::String("none".to_owned())),
            ("parser", value) => {
                let Ok(parser) = serde_json::from_value::<crate::fmt::Parser>(value.clone()) else {
                    source.dropped(
                        format!("{named} {value}"),
                        "rasp has no such parser and ignored it before",
                    );
                    continue;
                };
                Some(Value::String(parser.name().to_owned()))
            }
            _ => plain(value),
        };
        match value {
            Some(value) => {
                source.imported(named);
                drop(table.insert(snake(key), value));
            }
            None => source.dropped(named, "not a value that Prettier knows, so rasp ignored it"),
        }
    }
    table
}

fn spread(files: &Files, options: Table, sections: &[&str], table: &mut Table) {
    if !has_files(files, PYTHON) && !options.contains_key("enabled") {
        table.extend(options);
        return;
    }
    if options.is_empty() {
        return;
    }
    for section in sections {
        drop(table.insert((*section).to_owned(), Value::Table(options.clone())));
    }
}

fn beside_biome(files: &Files, config: &Json, table: &mut Table, source: &mut Source) {
    let empty = Map::new();
    let map = config.as_object().unwrap_or(&empty);
    let mut options = prettier_options(map, "", source);
    drop(options.remove("parser"));
    drop(options.insert("enabled".to_owned(), Value::Boolean(true)));
    for (section, extensions) in LEFT_BY_BIOME {
        let is_formatted = |table: &Table| {
            let enabled = table.get(section).and_then(|own| own.get("enabled"));
            enabled == Some(&Value::Boolean(true))
        };
        if !has_files(files, extensions) || is_formatted(table) {
            continue;
        }
        let mut own = options.clone();
        if section == "html" {
            _ = own
                .entry("use_tabs".to_owned())
                .or_insert(Value::Boolean(false));
            _ = own
                .entry("embedded_language_formatting".to_owned())
                .or_insert_with(|| Value::String("auto".to_owned()));
        }
        drop(table.insert(section.to_owned(), Value::Table(own)));
    }
    let more = prettier_overrides(map, source);
    if let Some(own) = table.get_mut("overrides").and_then(Value::as_array_mut) {
        own.extend(more);
    } else if !more.is_empty() {
        drop(table.insert("overrides".to_owned(), Value::Array(more)));
    }
}

fn prettier(files: &Files, config: &Json, source: &mut Source) -> Table {
    let empty = Map::new();
    let map = config.as_object().unwrap_or(&empty);
    let mut options = prettier_options(map, "", source);
    let parser = options.remove("parser");
    let mut table = Table::new();
    spread(files, options, &SECTIONS, &mut table);
    if let Some(parser) = parser {
        let section = section_of(parser.as_str().unwrap_or_default());
        let own = table
            .entry(section.to_owned())
            .or_insert_with(|| Value::Table(Table::new()));
        if let Some(own) = own.as_table_mut() {
            drop(own.insert("parser".to_owned(), parser));
        }
    }
    let overrides = prettier_overrides(map, source);
    if !overrides.is_empty() {
        drop(table.insert("overrides".to_owned(), Value::Array(overrides)));
    }
    table
}

fn prettier_overrides(map: &Map<String, Json>, source: &mut Source) -> Vec<Value> {
    let empty = Map::new();
    let list = |value: Option<&Json>| -> Vec<Value> {
        match value {
            Some(Json::String(text)) => vec![Value::String(text.clone())],
            Some(Json::Array(items)) => items.iter().filter_map(plain).collect(),
            _ => Vec::new(),
        }
    };
    let mut overrides = Vec::new();
    let own = map.get("overrides").and_then(Json::as_array);
    for (at, entry) in own.into_iter().flatten().enumerate() {
        let options = entry.get("options").and_then(Json::as_object);
        let options = prettier_options(
            options.unwrap_or(&empty),
            &format!("overrides[{at}]."),
            source,
        );
        let matched = list(entry.get("files"));
        if matched.is_empty() {
            source.dropped(format!("overrides[{at}]"), "it names no files");
            continue;
        }
        if options.is_empty() {
            source.dropped(format!("overrides[{at}]"), "it sets nothing for its files");
            continue;
        }
        let (below, mut exclude): (Vec<Value>, Vec<Value>) = list(entry.get("excludeFiles"))
            .into_iter()
            .partition(names_a_folder);
        if matched.iter().any(names_a_folder) {
            exclude.extend(below);
        } else if !below.is_empty() {
            source.dropped(
                format!("overrides[{at}].excludeFiles with a folder"),
                "Prettier compares it with the file name alone here, so it never applied",
            );
        }
        overrides.push(scope(matched, exclude, options));
    }
    overrides
}

fn names_a_folder(glob: &Value) -> bool {
    glob.as_str().is_some_and(|glob| glob.contains('/'))
}

fn scope(files: Vec<Value>, exclude: Vec<Value>, options: Table) -> Value {
    let mut table = Table::from_iter([("files".to_owned(), Value::Array(files))]);
    if !exclude.is_empty() {
        drop(table.insert("exclude_files".to_owned(), Value::Array(exclude)));
    }
    drop(table.insert("options".to_owned(), Value::Table(options)));
    Value::Table(table)
}

fn section_of(parser: &str) -> &'static str {
    match parser {
        "css" | "scss" | "less" => "css",
        "markdown" | "mdx" => "markdown",
        "yaml" => "yaml",
        "graphql" => "graphql",
        "html" | "vue" | "angular" | "lwc" | "glimmer" | "astro" | "svelte" => "html",
        name if name.starts_with("json") => "json",
        _ => "javascript",
    }
}

fn biome_option(key: &str, value: &Json, table: &mut Table) -> bool {
    let text = value.as_str();
    let flag = |table: &mut Table, name: &str, value: bool| {
        drop(table.insert(name.to_owned(), Value::Boolean(value)));
    };
    let word = |table: &mut Table, name: &str, value: &str| {
        drop(table.insert(name.to_owned(), Value::String(value.to_owned())));
    };
    match key {
        "indentStyle" => flag(table, "use_tabs", text == Some("tab")),
        "quoteStyle" => flag(table, "single_quote", text == Some("single")),
        "jsxQuoteStyle" => flag(table, "jsx_single_quote", text == Some("single")),
        "semicolons" => flag(table, "semi", text == Some("always")),
        "attributePosition" => flag(
            table,
            "single_attribute_per_line",
            text == Some("multiline"),
        ),
        "lineEnding" => word(table, "end_of_line", text.unwrap_or("lf")),
        "expand" => word(table, "expand", text.unwrap_or("auto")),
        "trailingCommas" | "trailingComma" => word(table, "trailing_comma", text.unwrap_or("all")),
        "whitespaceSensitivity" => {
            word(table, "html_whitespace_sensitivity", text.unwrap_or("css"));
        }
        "quoteProperties" => word(
            table,
            "quote_props",
            if text == Some("preserve") {
                "preserve"
            } else {
                "as-needed"
            },
        ),
        "arrowParentheses" => word(
            table,
            "arrow_parens",
            if text == Some("asNeeded") {
                "avoid"
            } else {
                "always"
            },
        ),
        "operatorLinebreak" => word(
            table,
            "experimental_operator_position",
            if text == Some("before") {
                "start"
            } else {
                "end"
            },
        ),
        "indentScriptAndStyle" => {
            let is_on = value == &Json::Bool(true);
            flag(table, "vue_indent_script_and_style", is_on);
            flag(table, "svelte_indent_script_and_style", is_on);
        }
        _ => {
            let name = match key {
                "indentWidth" | "indentSize" => "tab_width",
                "lineWidth" => "print_width",
                "bracketSpacing" => "bracket_spacing",
                "bracketSameLine" => "bracket_same_line",
                "delimiterSpacing" => "delimiter_spacing",
                "trailingNewline" => "trailing_newline",
                "enabled" => "enabled",
                _ => return false,
            };
            let Some(value) = plain(value) else {
                return false;
            };
            drop(table.insert(name.to_owned(), value));
        }
    }
    true
}

fn biome_options(section: Option<&Json>, place: &str, source: &mut Source) -> Table {
    let mut table = Table::new();
    for (key, value) in section.and_then(Json::as_object).into_iter().flatten() {
        let named = format!("{place}.{key}");
        match key.as_str() {
            "includes" | "include" | "ignore" => {}
            _ if value.is_null() => {}
            "useEditorconfig" if value == &Json::Bool(true) => source.lost(
                named,
                "write what .editorconfig sets for these files into [fmt] by hand",
            ),
            "useEditorconfig" => {}
            _ if biome_option(key, value, &mut table) => source.imported(named),
            _ => source.dropped(named, "rasp does not have it and ignored it before"),
        }
    }
    table
}

fn biome_section(config: &Json, section: &str, place: &str, source: &mut Source) -> Table {
    let own = config.get(section);
    let mut table = biome_options(
        own.and_then(|own| own.get("formatter")),
        &format!("{place}{section}.formatter"),
        source,
    );
    let parser = own.and_then(|own| own.get("parser"));
    for (key, value) in parser.and_then(Json::as_object).into_iter().flatten() {
        let known = PARSER_FLAGS.iter().find(|(written, _)| written == key);
        let named = format!("{place}{section}.parser.{key}");
        if let (Some((_, name)), Some(value)) = (known, plain(value)) {
            source.imported(named);
            drop(table.insert((*name).to_owned(), value));
        } else {
            source.dropped(named, "rasp does not have it and ignored it before");
        }
    }
    for key in own.and_then(Json::as_object).into_iter().flatten() {
        if !READ_OF_A_SECTION.contains(&key.0.as_str()) {
            source.dropped(
                format!("{place}{section}.{}", key.0),
                "rasp does not have it and ignored it before",
            );
        }
    }
    table
}

fn biome(files: &Files, config: &Json, source: &mut Source) -> Table {
    let mut table = Table::from_iter([("style".to_owned(), Value::String("biome".to_owned()))]);
    let mut options = biome_options(config.get("formatter"), "formatter", source);
    if let Some(size) = config.pointer("/files/maxSize").and_then(plain) {
        source.imported("files.maxSize");
        drop(options.insert("max_size".to_owned(), size));
    }
    spread(files, options, &OF_BIOME, &mut table);
    for section in OF_BIOME {
        let own = biome_section(config, section, "", source);
        if own.is_empty() {
            continue;
        }
        let known = table
            .entry(section.to_owned())
            .or_insert_with(|| Value::Table(Table::new()));
        if let Some(known) = known.as_table_mut() {
            known.extend(own);
        }
    }
    if let Some(html) = table.get_mut("html").and_then(Value::as_table_mut)
        && config.pointer("/html/formatter/enabled").is_none()
    {
        drop(html.remove("enabled"));
    }
    if config.pointer("/html/experimentalFullSupportEnabled") == Some(&Json::Bool(true)) {
        source.imported("html.experimentalFullSupportEnabled");
        drop(table.insert("whole_components".to_owned(), Value::Boolean(true)));
    }
    let mut overrides = Vec::new();
    let own = config.get("overrides").and_then(Json::as_array);
    for (at, entry) in own.into_iter().flatten().enumerate() {
        overrides.extend(biome_override(
            files,
            entry,
            &format!("overrides[{at}]."),
            source,
        ));
    }
    overrides.extend(outside(files, config));
    if !overrides.is_empty() {
        drop(table.insert("overrides".to_owned(), Value::Array(overrides)));
    }
    for (key, value) in config.as_object().into_iter().flatten() {
        let is_off = value.get("enabled") == Some(&Json::Bool(false));
        let is_empty = value.as_array().is_some_and(Vec::is_empty);
        if !READ_OF_BIOME.contains(&key.as_str()) && key != "overrides" && !is_off && !is_empty {
            source.lost(key.clone(), "rasp has nothing like it");
        }
    }
    table
}

fn biome_override(files: &Files, entry: &Json, place: &str, source: &mut Source) -> Vec<Value> {
    let (matched, exclude) = super::globs::of_biome(std::iter::once(entry));
    let list = |globs: Vec<String>| globs.into_iter().map(Value::String).collect::<Vec<_>>();
    let matched = if matched.is_empty() {
        vec!["**/*".to_owned()]
    } else {
        matched
    };
    let mut found = Vec::new();
    let mut add = |options: Table, other_languages: Option<String>| {
        let mut exclude = list(exclude.clone());
        exclude.extend(other_languages.map(Value::String));
        if options.get("enabled") == Some(&Value::Boolean(false)) {
            exclude.extend(others(files));
        }
        if !options.is_empty() {
            found.push(scope(list(matched.clone()), exclude, options));
        }
    };
    let options = biome_options(entry.get("formatter"), &format!("{place}formatter"), source);
    add(options, None);
    for section in OF_BIOME {
        let options = biome_section(entry, section, place, source);
        add(options, other_languages(section, &matched));
    }
    found
}

fn other_languages(section: &str, matched: &[String]) -> Option<String> {
    let own = FILES_OF_BIOME.iter().find(|(name, _)| *name == section)?.1;
    let is_own = |glob: &String| {
        let file = glob.strip_suffix("/**").unwrap_or(glob);
        own.iter().any(|it| file.ends_with(&format!(".{it}")))
    };
    if matched.iter().all(is_own) {
        return None;
    }
    let others = FILES_OF_BIOME.iter().chain(&LEFT_BY_BIOME);
    let others: BTreeSet<&str> = others
        .filter(|(name, _)| *name != section && !(section == "javascript" && *name == "html"))
        .flat_map(|(_, extensions)| extensions.iter().copied())
        .filter(|it| !(own.contains(it) || section == "javascript" && it.starts_with("htm")))
        .chain(PYTHON.iter().copied())
        .chain(["less", "scss"])
        .collect();
    let others: Vec<&str> = others.into_iter().collect();
    Some(format!("*.{{{}}}", others.join(",")))
}

fn others(files: &Files) -> Vec<Value> {
    let has_prettier = prettier_config(files).is_some();
    let beside = LEFT_BY_BIOME.iter().filter(|_| has_prettier);
    let beside = beside.map(|(_, extensions)| *extensions);
    std::iter::once(PYTHON)
        .chain(beside.filter(|extensions| !extensions.contains(&"html")))
        .filter(|extensions| has_files(files, extensions))
        .flatten()
        .map(|extension| Value::String(format!("*.{extension}")))
        .collect()
}

fn outside(files: &Files, config: &Json) -> Vec<Value> {
    let off = || Table::from_iter([("enabled".to_owned(), Value::Boolean(false))]);
    let list = |globs: Vec<String>| globs.into_iter().map(Value::String).collect::<Vec<_>>();
    let mut found = Vec::new();
    for place in ["files", "formatter"]
        .iter()
        .filter_map(|key| config.get(key))
    {
        let (only, without) = super::globs::of_biome(std::iter::once(place));
        if !only.is_empty() {
            let mut kept = list(only);
            kept.extend(others(files));
            found.push(scope(vec![Value::String("**/*".to_owned())], kept, off()));
        }
        if !without.is_empty() {
            found.push(scope(list(without), others(files), off()));
        }
    }
    found
}
