use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use indexmap::IndexMap;
use toml_edit::{DocumentMut, Value};

use super::own::config_path;
use super::toml_doc::{self, Set};
use super::{Files, Removal, Source, ini};

const LOCAL_PLUGINS: &str = "flake8:local-plugins";
const BLACK_WIDTH: i64 = 88;
const PEP8_WIDTH: i64 = 79;
const OLDEST_TARGET: u32 = 7;
const UNUSED_GLOBAL: &str = "F824";
const COMPLEXITY: &str = "C901";

#[derive(Debug, Clone)]
enum Raw {
    Toml(toml::Value),
    Ini(String),
}

impl Raw {
    fn text(&self) -> Option<String> {
        match self {
            Self::Toml(toml::Value::String(text)) | Self::Ini(text) => Some(text.trim().to_owned()),
            Self::Toml(_) => None,
        }
    }

    fn flag(&self) -> Option<bool> {
        match self {
            Self::Toml(value) => value.as_bool(),
            Self::Ini(text) => ini::flag(text),
        }
    }

    fn int(&self) -> Option<i64> {
        match self {
            Self::Toml(value) => value.as_integer(),
            Self::Ini(text) => text.trim().parse().ok(),
        }
    }

    fn list(&self) -> Option<Vec<String>> {
        match self {
            Self::Toml(toml::Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect(),
            Self::Toml(toml::Value::String(text)) | Self::Ini(text) => Some(ini::list(text)),
            Self::Toml(_) => None,
        }
    }

    fn shown(&self) -> String {
        match self {
            Self::Toml(value) => value.to_string(),
            Self::Ini(text) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }
}

type Settings = IndexMap<String, Raw>;

struct Writer {
    path: PathBuf,
    name: String,
    prefix: Vec<&'static str>,
    doc: DocumentMut,
    above: toml::Table,
    left_by_black: Option<Vec<String>>,
    left_by_flake8: Option<Vec<String>>,
}

impl Writer {
    fn open(files: &Files) -> Result<Self> {
        let pyproject = files.path("pyproject.toml");
        let found = [".ruff.toml", "ruff.toml"]
            .into_iter()
            .find(|name| files.has(name));
        let (name, prefix) = match found {
            Some(name) => (name, Vec::new()),
            None if files.has("pyproject.toml") => ("pyproject.toml", vec!["tool", "ruff"]),
            None => ("ruff.toml", Vec::new()),
        };
        let path = if name == "pyproject.toml" {
            pyproject
        } else {
            files.path(name)
        };
        let text = files.read(&path)?.unwrap_or_default();
        let doc = text
            .parse()
            .with_context(|| format!("invalid TOML in {name}"))?;
        Ok(Self {
            path,
            name: name.to_owned(),
            prefix,
            doc,
            above: settings_of_rasp(files)?,
            left_by_black: None,
            left_by_flake8: None,
        })
    }

    fn set_above(&self, path: &[&str]) -> Option<&toml::Value> {
        let (first, rest) = path.split_first()?;
        rest.iter()
            .try_fold(self.above.get(*first)?, |place, key| place.get(*key))
    }

    fn beaten_by(&self, section: &[&str], key: &str, value: &Value) -> Option<String> {
        const CHOICES: [&str; 4] = ["select", "extend-select", "ignore", "extend-ignore"];
        const IN_ONE_PIECE: &str = "per-file-ignores";
        let own = [section, &[key]].concat();
        let winner = if section == ["lint"] && CHOICES.contains(&key) {
            vec!["lint", "select"]
        } else if section.last() == Some(&IN_ONE_PIECE) && self.set_above(&own).is_none() {
            section.to_vec()
        } else {
            own.clone()
        };
        let set = self.set_above(&winner)?;
        let wanted = format!("value = {value}").parse::<toml::Table>().ok();
        let is_same =
            winner == own && wanted.is_some_and(|wanted| wanted.get("value") == Some(set));
        (!is_same).then(|| format!("{} = {set}", winner.join(".")))
    }

    fn is_beaten(
        &self,
        source: &mut Source,
        section: &[&'static str],
        key: &str,
        value: &Value,
    ) -> bool {
        let Some(set) = self.beaten_by(section, key, value) else {
            return false;
        };
        source.lost(
            Self::label(section, key, value),
            format!(
                "rasp.toml sets {set} for ruff, which wins over {}",
                self.name
            ),
        );
        true
    }

    fn full(&self, section: &[&'static str]) -> Vec<&'static str> {
        self.prefix.iter().chain(section).copied().collect()
    }

    fn label(section: &[&str], key: &str, value: &Value) -> String {
        let mut shown = value.clone();
        shown.decor_mut().clear();
        let mut path: Vec<String> = section.iter().map(|part| (*part).to_owned()).collect();
        path.push(toml_edit::Key::new(key).display_repr().into_owned());
        format!("{} = {}", path.join("."), shown.to_string().trim())
    }

    fn set(&mut self, source: &mut Source, section: &[&'static str], key: &str, value: Value) {
        if self.is_beaten(source, section, key, &value) {
            return;
        }
        let label = Self::label(section, key, &value);
        let path = self.full(section);
        match toml_doc::set(&mut self.doc, &path, key, value) {
            Set::Added | Set::Same => source.imported(label),
            Set::Conflict(existing) => source.lost(
                label,
                format!("{} already sets it to {existing}", self.name),
            ),
        }
    }

    fn extend(
        &mut self,
        source: &mut Source,
        section: &[&'static str],
        key: &str,
        items: &[String],
    ) {
        let value = toml_doc::strings(items.iter().cloned());
        let adds_up = key.starts_with("extend-") && key != "extend-select";
        if !adds_up && self.is_beaten(source, section, key, &value) {
            return;
        }
        let path = self.full(section);
        let label = Self::label(section, key, &value);
        toml_doc::extend(&mut self.doc, &path, key, items);
        source.imported(label);
    }

    fn listed(&self, section: &[&'static str], key: &str) -> Vec<String> {
        let found = toml_doc::get(&self.doc, &self.full(section), key);
        let items = found.and_then(toml_edit::Item::as_array);
        let items = items.into_iter().flatten().filter_map(Value::as_str);
        items.map(str::to_owned).collect()
    }

    fn leaves_out_with_black(&self, glob: &str) -> bool {
        everywhere(glob).is_some_and(|glob| {
            self.left_by_black
                .iter()
                .flatten()
                .chain(&self.listed(&[], "extend-exclude"))
                .any(|known| *known == glob)
        })
    }

    fn exclude_from_format(&mut self, source: &mut Source, globs: &[String]) {
        let everywhere = self.listed(&[], "extend-exclude");
        let here = self.listed(&["format"], "exclude");
        let others = self.left_by_flake8.as_ref();
        let (shared, own): (Vec<String>, Vec<String>) = globs.iter().cloned().partition(|glob| {
            let is_here = by_file(glob).iter().all(|glob| here.contains(glob));
            let is_shared = others.is_none_or(|others| others.contains(glob));
            everywhere.contains(glob) || (is_shared && !is_here)
        });
        if others.is_none() && shared.iter().any(|glob| !everywhere.contains(glob)) {
            source.dropped(
                "the difference between formatting and linting",
                "`rasp lint` passes over the excluded files as well",
            );
        }
        if !shared.is_empty() {
            self.extend(source, &[], "extend-exclude", &shared);
        }
        if !own.is_empty() {
            let own: Vec<String> = own.iter().flat_map(|glob| by_file(glob)).collect();
            self.extend(source, &["format"], "exclude", &own);
        }
    }

    fn integer(&self, section: &[&'static str], key: &str) -> Option<i64> {
        self.set_above(&[section, &[key]].concat())
            .and_then(toml::Value::as_integer)
            .or_else(|| {
                toml_doc::get(&self.doc, &self.full(section), key)
                    .and_then(toml_edit::Item::as_integer)
            })
    }

    fn expects(
        &self,
        source: &mut Source,
        tool: &str,
        section: &[&'static str],
        key: &str,
        default: &Value,
    ) {
        let Some(known) = toml_doc::get(&self.doc, &self.full(section), key) else {
            return;
        };
        let known = known
            .as_value()
            .map_or_else(|| known.to_string().trim().to_owned(), toml_doc::normalized);
        if known != toml_doc::normalized(default) {
            source.lost(
                format!("{} ({tool}'s default)", Self::label(section, key, default)),
                format!("{} already sets it to {known}", self.name),
            );
        }
    }

    fn leaves_out(&self, code: &str) -> bool {
        let names = |known: &str| known == "ALL" || code.starts_with(known);
        if self.set_above(&["lint", "select"]).is_some() {
            let chosen = ["select", "extend-select"]
                .iter()
                .filter_map(|key| self.set_above(&["lint", key])?.as_array());
            return !chosen.flatten().filter_map(toml::Value::as_str).any(names);
        }
        let places = [self.full(&["lint"]), self.full(&[])];
        let has_select = places
            .iter()
            .any(|path| toml_doc::get(&self.doc, path, "select").is_some());
        let is_selected = places.iter().any(|path| {
            ["select", "extend-select"].iter().any(|key| {
                toml_doc::get(&self.doc, path, key)
                    .and_then(toml_edit::Item::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .any(names)
            })
        });
        has_select && !is_selected
    }

    fn finish(self, files: &mut Files) {
        let text = self.doc.to_string();
        let before = files.read(&self.path).ok().flatten().unwrap_or_default();
        if text != before {
            files.write(self.path, text);
        }
    }
}

fn settings_of_rasp(files: &Files) -> Result<toml::Table> {
    let path = config_path(files);
    let Some(text) = files.read(&path)? else {
        return Ok(toml::Table::new());
    };
    let config = crate::config::Config::parse(&text, &path)?;
    let mut settings = toml::Table::new();
    for part in crate::python::settings(&config) {
        add(
            &mut settings,
            part.parse().context("invalid settings for ruff")?,
        );
    }
    Ok(settings)
}

fn add(settings: &mut toml::Table, more: toml::Table) {
    for (key, value) in more {
        match (settings.get_mut(&key), value) {
            (Some(toml::Value::Table(known)), toml::Value::Table(more)) => add(known, more),
            (_, value) => drop(settings.insert(key, value)),
        }
    }
}

fn table_settings(table: &toml::Table, order: &[String]) -> Settings {
    let mut keys: Vec<&String> = table.keys().collect();
    keys.sort_by_key(|key| order.iter().position(|ordered| ordered == *key));
    keys.into_iter()
        .map(|key| {
            (
                key.replace('_', "-"),
                Raw::Toml(table[key.as_str()].clone()),
            )
        })
        .collect()
}

fn ini_settings(section: ini::Section) -> Settings {
    section
        .into_iter()
        .map(|(key, value)| (key, Raw::Ini(value)))
        .collect()
}

fn pyproject_table(files: &Files, name: &str) -> Result<Option<Settings>> {
    let Some(text) = files.read(&files.path("pyproject.toml"))? else {
        return Ok(None);
    };
    let table: toml::Table = text.parse().context("invalid TOML in pyproject.toml")?;
    let Some(found) = table
        .get("tool")
        .and_then(|tool| tool.get(name))
        .and_then(toml::Value::as_table)
    else {
        return Ok(None);
    };
    let doc: DocumentMut = text.parse().context("invalid TOML in pyproject.toml")?;
    let order: Vec<String> = toml_doc::get(&doc, &["tool"], name)
        .and_then(toml_edit::Item::as_table_like)
        .map_or_default(|table| table.iter().map(|(key, _)| key.to_owned()).collect());
    Ok(Some(table_settings(found, &order)))
}

fn ini_file(files: &Files, file: &str, names: &[&str]) -> Result<Option<(String, Settings)>> {
    let Some(text) = files.read(&files.path(file))? else {
        return Ok(None);
    };
    let found = ini::section(&text, names).with_context(|| format!("invalid {file}"))?;
    Ok(found.map(|(name, section)| (name, ini_settings(section))))
}

pub(crate) fn exclude_globs(pattern: &str) -> Option<Vec<String>> {
    let compact: String = if pattern.contains('\n') {
        pattern
            .lines()
            .map(|line| line.split('#').next().unwrap_or_default())
            .collect::<String>()
            .split_whitespace()
            .collect()
    } else {
        pattern.trim().to_owned()
    };
    let whole = compact.as_str();
    let (before, inner, after) = match (whole.split_once('('), whole.rsplit_once(')')) {
        (Some((before, rest)), Some((_, after))) => {
            let inner = rest.strip_suffix(after)?.strip_suffix(')')?;
            (before, inner, after)
        }
        _ => ("", whole, ""),
    };
    if before.contains('|') || after.contains('|') {
        return None;
    }
    inner
        .split('|')
        .map(|alternative| exclude_glob(&format!("{before}{alternative}{after}")))
        .collect()
}

fn exclude_glob(regex: &str) -> Option<String> {
    let body = regex.strip_prefix('^').unwrap_or(regex);
    let is_at_the_top = body.len() < regex.len();
    let end = body.strip_suffix('$').unwrap_or(body);
    let plain = end
        .trim_matches('/')
        .replace("\\.", ".")
        .replace("\\-", "-");
    if plain.is_empty()
        || !plain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
    {
        return None;
    }
    let starts_at_a_name = body.starts_with('/');
    let before = match (is_at_the_top, plain.contains('/')) {
        (true, _) if starts_at_a_name => "./",
        (true, _) => return None,
        (false, true) if starts_at_a_name => "**/",
        (false, false) if starts_at_a_name => "",
        (false, _) => "**/*",
    };
    let is_open_after = end.len() == body.len() && !end.ends_with('/');
    let after = if is_open_after { "*" } else { "" };
    Some(format!("{before}{plain}{after}"))
}

fn black_defaults(source: &mut Source, writer: &Writer, table: &Settings) {
    let format: &[&'static str] = &["format"];
    let is_set = |key: &str| table.contains_key(key);
    if !is_set("line-length") {
        writer.expects(source, "Black", &[], "line-length", &BLACK_WIDTH.into());
    }
    let keeps_quotes = table
        .get("skip-string-normalization")
        .and_then(Raw::flag)
        .unwrap_or_default();
    if !keeps_quotes {
        writer.expects(source, "Black", format, "quote-style", &"double".into());
    }
    if !is_set("skip-magic-trailing-comma") {
        writer.expects(
            source,
            "Black",
            format,
            "skip-magic-trailing-comma",
            &false.into(),
        );
    }
    writer.expects(source, "Black", format, "indent-style", &"space".into());
    writer.expects(source, "Black", &[], "indent-width", &4.into());
}

fn black(
    files: &Files,
    writer: &mut Writer,
    sources: &mut Vec<Source>,
    has_flake8: bool,
) -> Result<()> {
    let Some(table) = pyproject_table(files, "black")? else {
        return Ok(());
    };
    let mut source = Source::new("[tool.black] in pyproject.toml", writer.name.clone());
    source.removal = Some(Removal::Table(
        files.path("pyproject.toml"),
        vec!["tool", "black"],
    ));
    black_defaults(&mut source, writer, &table);
    let has_width = table.contains_key("line-length");
    if has_flake8 && !has_width && writer.integer(&[], "line-length").is_none() {
        writer.set(&mut source, &[], "line-length", BLACK_WIDTH.into());
    }
    for (key, raw) in table {
        let shown = format!("{key} = {}", raw.shown());
        match key.as_str() {
            "line-length" => match raw.int() {
                Some(width) => writer.set(&mut source, &[], "line-length", width.into()),
                None => source.lost(shown, "not a number"),
            },
            "target-version" => {
                let oldest = raw.list().and_then(|versions| {
                    versions
                        .into_iter()
                        .filter_map(|version| {
                            let minor = version.strip_prefix("py3")?.parse::<u32>().ok()?;
                            Some((minor, version))
                        })
                        .min()
                });
                match oldest {
                    Some((minor, version)) if minor < OLDEST_TARGET => {
                        let target = format!("py3{OLDEST_TARGET}");
                        source.dropped(
                            format!("target-version {version}"),
                            format!("the oldest version ruff can target is {target}"),
                        );
                        writer.set(&mut source, &[], "target-version", target.into());
                    }
                    Some((_, version)) => {
                        writer.set(&mut source, &[], "target-version", version.into());
                    }
                    None => source.lost(shown, "no Python 3 version ruff can target"),
                }
            }
            "skip-string-normalization" => match raw.flag() {
                Some(true) => {
                    writer.set(&mut source, &["format"], "quote-style", "preserve".into());
                }
                Some(false) => source.imported(format!("{shown} (ruff's default)")),
                None => source.lost(shown, "not true or false"),
            },
            "skip-magic-trailing-comma" | "preview" => match raw.flag() {
                Some(value) => writer.set(&mut source, &["format"], &key, value.into()),
                None => source.lost(shown, "not true or false"),
            },
            "exclude" | "extend-exclude" | "force-exclude" => {
                match raw.text().as_deref().and_then(exclude_globs) {
                    Some(globs) => {
                        writer.exclude_from_format(&mut source, &globs);
                        if key == "force-exclude" {
                            writer.set(&mut source, &[], "force-exclude", true.into());
                        }
                    }
                    None => source.lost(
                        shown,
                        "a regular expression with no glob equivalent; list the paths in extend-exclude",
                    ),
                }
            }
            "include" if raw.text().as_deref() == Some(r"(\.pyi?|\.ipynb)$") => {
                source.imported(format!("{shown} (ruff's default)"));
            }
            "include" => source.lost(shown, "ruff picks files with globs in include"),
            "required-version" | "workers" | "color" | "quiet" | "verbose" | "check" | "diff"
            | "fast" | "code" | "line-ranges" => {
                source.dropped(shown, "a command-line option, not a formatting setting");
            }
            _ => source.lost(shown, "ruff's formatter has no equivalent"),
        }
    }
    sources.push(source);
    Ok(())
}

fn section_name(name: &str) -> Option<&'static str> {
    match name.to_ascii_uppercase().as_str() {
        "FUTURE" => Some("future"),
        "STDLIB" => Some("standard-library"),
        "THIRDPARTY" => Some("third-party"),
        "FIRSTPARTY" => Some("first-party"),
        "LOCALFOLDER" => Some("local-folder"),
        _ => None,
    }
}

fn isort_config(files: &Files) -> Result<Option<(String, Settings, Removal)>> {
    if let Some((name, settings)) = ini_file(files, ".isort.cfg", &["settings", "isort"])? {
        return Ok(Some((
            ".isort.cfg".to_owned(),
            settings,
            Removal::IniSection(files.path(".isort.cfg"), name),
        )));
    }
    if let Some(table) = pyproject_table(files, "isort")? {
        return Ok(Some((
            "[tool.isort] in pyproject.toml".to_owned(),
            table,
            Removal::Table(files.path("pyproject.toml"), vec!["tool", "isort"]),
        )));
    }
    for file in ["setup.cfg", "tox.ini"] {
        if let Some((name, settings)) = ini_file(files, file, &["isort", "tool:isort"])? {
            return Ok(Some((
                format!("[{name}] in {file}"),
                settings,
                Removal::IniSection(files.path(file), name),
            )));
        }
    }
    Ok(None)
}

const SPLITS: &str = "split-on-trailing-comma";
const ISORT_FLAGS: &[&str] = &[
    "force-single-line",
    "force-sort-within-sections",
    "case-sensitive",
    "combine-as-imports",
    "force-wrap-aliases",
    SPLITS,
    "order-by-type",
    "from-first",
    "length-sort",
    "length-sort-straight",
    "no-sections",
];

const ISORT_LISTS: &[&str] = &[
    "known-first-party",
    "known-third-party",
    "known-local-folder",
    "extra-standard-library",
    "force-to-top",
    "single-line-exclusions",
    "forced-separate",
    "classes",
    "constants",
    "variables",
];

fn black_style(key: &str, raw: &Raw) -> Option<bool> {
    match key {
        "multi-line-output" => raw.int().map(|mode| mode == 3).or_else(|| {
            raw.text()
                .map(|text| matches!(text.as_str(), "3" | "VERTICAL_HANGING_INDENT"))
        }),
        "include-trailing-comma" | "use-parentheses" | "ensure-newline-before-comments" => {
            raw.flag()
        }
        "force-grid-wrap" => raw.int().map(|value| value == 0),
        _ => None,
    }
}

fn statements(raw: &Raw) -> Option<Vec<String>> {
    let items: Vec<String> = match raw.text() {
        Some(text) => text
            .split([',', '\n'])
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
        None => raw.list()?,
    };
    items
        .iter()
        .all(|item| item.starts_with("import ") || item.starts_with("from "))
        .then_some(items)
}

fn isort_defaults(source: &mut Source, writer: &Writer, settings: &Settings, width: i64) {
    let default_width = if settings.get("profile").and_then(Raw::text).as_deref() == Some("black") {
        BLACK_WIDTH
    } else {
        PEP8_WIDTH
    };
    let has_width = ["line-length", "line-width"]
        .iter()
        .any(|key| settings.contains_key(*key));
    if !has_width && default_width != width {
        source.dropped(
            format!("line-length = {default_width} (isort's default)"),
            format!("ruff wraps imports at line-length, which is {width}"),
        );
    }
    let section: &[&'static str] = &["lint", "isort"];
    for flag in ISORT_FLAGS
        .iter()
        .filter(|flag| !settings.contains_key(**flag))
    {
        let known = toml_doc::get(&writer.doc, &writer.full(section), flag);
        let known = known.and_then(toml_edit::Item::as_bool);
        if *flag == SPLITS && known != Some(false) {
            source.dropped(
                format!("{flag} = false (isort's default)"),
                "ruff keeps an import that ends with a comma on several lines",
            );
        } else if known.is_some() {
            let default = (*flag == "order-by-type").into();
            writer.expects(source, "isort", section, flag, &default);
        }
    }
}

fn isort(files: &Files, writer: &mut Writer, sources: &mut Vec<Source>, width: i64) -> Result<()> {
    let Some((name, settings, removal)) = isort_config(files)? else {
        return Ok(());
    };
    let mut source = the_one_in_use(files, writer, name, removal, "isort")?;
    let section: &[&'static str] = &["lint", "isort"];
    if writer.leaves_out("I001") {
        writer.extend(&mut source, &["lint"], "extend-select", &["I".to_owned()]);
    }
    let profile = settings.get("profile").and_then(Raw::text);
    if profile.is_none() && !settings.contains_key("multi-line-output") {
        source.dropped(
            "multi-line-output = 0 (isort's default)",
            "ruff wraps imports only in Black's style",
        );
    }
    isort_defaults(&mut source, writer, &settings, width);
    for (key, raw) in settings {
        let shown = format!("{key} = {}", raw.shown());
        if ISORT_FLAGS.contains(&key.as_str()) {
            match raw.flag() {
                Some(value) => writer.set(&mut source, section, &key, value.into()),
                None => source.lost(shown, "not true or false"),
            }
            continue;
        }
        if ISORT_LISTS.contains(&key.as_str()) {
            match raw.list() {
                Some(items) => writer.set(&mut source, section, &key, toml_doc::strings(items)),
                None => source.lost(shown, "not a list"),
            }
            continue;
        }
        if let Some(compatible) = black_style(&key, &raw) {
            if compatible {
                source.dropped(shown, "ruff already wraps imports this way");
            } else {
                source.lost(shown, "ruff wraps imports only in Black's style");
            }
            continue;
        }
        match key.as_str() {
            "profile" if raw.text().as_deref() == Some("black") => {
                source.dropped(shown, "ruff sorts imports the way the black profile does");
            }
            "profile" => source.lost(
                shown,
                "ruff has no isort profiles; set the profile's options one by one",
            ),
            "line-length" | "line-width" if raw.int() == Some(width) => {
                source.dropped(shown, "ruff wraps imports at line-length");
            }
            "line-length" | "line-width" => source.lost(
                shown,
                format!("ruff wraps imports at line-length, which is {width}"),
            ),
            "lines-after-imports" | "lines-between-types" => match raw.int() {
                Some(value) => writer.set(&mut source, section, &key, value.into()),
                None => source.lost(shown, "not a number"),
            },
            "no-lines-before" | "sections" => {
                let names = raw.list().unwrap_or_default();
                let mapped: Option<Vec<&str>> =
                    names.iter().map(|name| section_name(name)).collect();
                let ruff_key = if key == "sections" {
                    "section-order"
                } else {
                    "no-lines-before"
                };
                match mapped {
                    Some(mapped) => writer.set(&mut source, section, ruff_key, toml_doc::strings(mapped)),
                    None => source.lost(shown, "custom sections are not imported; set [tool.ruff.lint.isort.sections] by hand"),
                }
            }
            "default-section" => match raw.text().as_deref().and_then(section_name) {
                Some(name) => writer.set(&mut source, section, "default-section", name.into()),
                None => source.lost(shown, "not one of isort's standard sections"),
            },
            "add-imports" => match statements(&raw) {
                Some(items) => writer.set(
                    &mut source,
                    section,
                    "required-imports",
                    toml_doc::strings(items),
                ),
                None => source.lost(shown, "not a list of import statements"),
            },
            "reverse-relative" => match raw.flag() {
                Some(true) => writer.set(
                    &mut source,
                    section,
                    "relative-imports-order",
                    "closest-to-furthest".into(),
                ),
                Some(false) => source.imported(format!("{shown} (ruff's default)")),
                None => source.lost(shown, "not true or false"),
            },
            "src-paths" => match raw.list() {
                Some(items) => writer.set(&mut source, &[], "src", toml_doc::strings(items)),
                None => source.lost(shown, "not a list"),
            },
            _ => source.lost(shown, "ruff's import sorting has no equivalent"),
        }
    }
    sources.push(source);
    Ok(())
}

fn the_one_in_use(
    files: &Files,
    writer: &Writer,
    name: String,
    removal: Removal,
    tool: &str,
) -> Result<Source> {
    let of_isort: &[&str] = &["isort", "tool:isort"];
    let places: [(&str, &[&str]); 3] = if tool == "isort" {
        [
            (".isort.cfg", &["settings", "isort"]),
            ("setup.cfg", of_isort),
            ("tox.ini", of_isort),
        ]
    } else {
        ["setup.cfg", "tox.ini", ".flake8"].map(|file| (file, ["flake8"].as_slice()))
    };
    let why =
        format!("{tool} reads only the first config it finds, {name}, so delete this one by hand");
    let in_use = match &removal {
        Removal::IniSection(path, section) => Some((path.clone(), section.clone())),
        _ => None,
    };
    let mut source = Source::new(name, writer.name.clone());
    source.removal = Some(removal);
    for (file, names) in places {
        for name in names {
            if let Some((name, _)) = ini_file(files, file, &[name])?
                && in_use != Some((files.path(file), name.clone()))
            {
                source.lost(format!("[{name}] in {file}"), why.clone());
            }
        }
    }
    let table = tool.to_lowercase();
    if in_use.is_some() && pyproject_table(files, &table)?.is_some() {
        source.lost(format!("[tool.{table}] in pyproject.toml"), why);
    }
    Ok(source)
}

fn flake8_config(files: &Files) -> Result<Option<(String, Settings, Removal)>> {
    for file in ["setup.cfg", "tox.ini", ".flake8"] {
        if let Some((name, settings)) = ini_file(files, file, &["flake8"])? {
            let label = if file == ".flake8" {
                file.to_owned()
            } else {
                format!("[flake8] in {file}")
            };
            return Ok(Some((
                label,
                settings,
                Removal::IniSection(files.path(file), name),
            )));
        }
    }
    Ok(pyproject_table(files, "flake8")?.map(|settings| {
        (
            "[tool.flake8] in pyproject.toml".to_owned(),
            settings,
            Removal::Table(files.path("pyproject.toml"), vec!["tool", "flake8"]),
        )
    }))
}

fn codes(source: &mut Source, key: &str, value: &Raw, ignoring: bool) -> Vec<String> {
    let mut kept = Vec::new();
    for code in value.list().unwrap_or_default() {
        match crate::python::ruff_code(&code) {
            Some(found) => {
                if !ignoring && found.stable == 0 {
                    source.lost(
                        format!("{key} {code}"),
                        "ruff has it only as a preview rule; set preview = true to run it",
                    );
                } else if !ignoring && found.stable < found.all {
                    source.dropped(
                        format!("{key} {code}"),
                        format!(
                            "{} of its {} ruff rules are preview rules; set preview = true to run them",
                            found.all - found.stable,
                            found.all
                        ),
                    );
                }
                if !ignoring && UNUSED_GLOBAL.starts_with(&found.code) {
                    source.dropped(
                        format!("{key} {code}"),
                        format!("ruff does not have {UNUSED_GLOBAL}"),
                    );
                }
                if !kept.contains(&found.code) {
                    kept.push(found.code);
                }
            }
            None if ignoring => source.dropped(
                format!("{key} {code}"),
                "ruff has no such rule, so there is nothing to ignore",
            ),
            None => source.lost(format!("{key} {code}"), "ruff does not implement it"),
        }
    }
    kept
}

fn is_code(token: &str) -> bool {
    let digits = token.trim_start_matches(|c: char| c.is_ascii_uppercase());
    digits.len() < token.len() && digits.chars().all(|c| c.is_ascii_digit())
}

fn per_file_ignores(text: &str) -> IndexMap<String, Vec<String>> {
    let mut map: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut files: Vec<String> = Vec::new();
    let mut has_colon = false;
    for token in text
        .split_inclusive(|c: char| matches!(c, ',' | ':') || c.is_whitespace())
        .flat_map(|part| {
            let name = part.trim_end_matches(|c: char| matches!(c, ',' | ':') || c.is_whitespace());
            [name, if part.ends_with(':') { ":" } else { "" }]
        })
        .filter(|token| !token.is_empty())
    {
        if token == ":" {
            has_colon = true;
        } else if has_colon && is_code(token) {
            for file in &files {
                map.entry(file.clone()).or_default().push(token.to_owned());
            }
        } else {
            if has_colon {
                files.clear();
                has_colon = false;
            }
            files.push(token.to_owned());
        }
    }
    map
}

const QUOTES: &[&str] = &["inline-quotes", "multiline-quotes", "docstring-quotes"];

fn quote(value: &str) -> Option<&'static str> {
    match value.trim() {
        "'" | "single" => Some("single"),
        "\"" | "double" => Some("double"),
        _ => None,
    }
}

fn file_ignores(writer: &mut Writer, source: &mut Source, raw: &Raw, shown: String) {
    let text = raw
        .text()
        .or_else(|| raw.list().map(|entries| entries.join("\n")));
    let Some(text) = text else {
        source.lost(shown, "not a list of file:codes");
        return;
    };
    for (pattern, list) in per_file_ignores(&text) {
        let kept = codes(
            source,
            &format!("per-file-ignores {pattern}"),
            &Raw::Ini(list.join(",")),
            true,
        );
        writer.set(
            source,
            &["lint", "per-file-ignores"],
            &pattern,
            toml_doc::strings(kept),
        );
    }
}

fn leave_out(writer: &mut Writer, source: &mut Source, listed: &[String], shown: String) {
    let listed: Vec<String> = listed.iter().map(|it| star_as_in_flake8(it)).collect();
    let (shared, own): (Vec<&String>, Vec<&String>) = listed
        .iter()
        .partition(|glob| writer.leaves_out_with_black(glob));
    let shared: Vec<String> = shared.into_iter().filter_map(|it| everywhere(it)).collect();
    let globs: Vec<String> = own.iter().flat_map(|glob| of_flake8(glob)).collect();
    if !shared.is_empty() {
        writer.extend(source, &[], "extend-exclude", &shared);
    }
    if !globs.is_empty() || shared.is_empty() {
        writer.extend(source, &["lint"], "exclude", &globs);
    }
    if listed.iter().any(|glob| bare(glob).is_empty()) {
        source.lost(shown, "leaves out the whole project");
    }
}

fn flake8_setting(
    writer: &mut Writer,
    source: &mut Source,
    key: &str,
    settings: &Settings,
    has_black: bool,
    ignored: &mut Vec<String>,
) {
    let lint: &[&'static str] = &["lint"];
    let Some(raw) = settings.get(key) else {
        return;
    };
    let shown = format!("{key} = {}", raw.shown());
    match key {
        "max-line-length" => match raw.int() {
            Some(width) => {
                let formatter = writer.integer(&[], "line-length");
                let pycodestyle = writer.integer(&["lint", "pycodestyle"], "max-line-length");
                if has_black || formatter.is_some() || pycodestyle.is_some() {
                    let formatter = formatter.unwrap_or(BLACK_WIDTH);
                    if width == formatter {
                        source.imported(format!("{shown} (the same as line-length)"));
                    } else {
                        writer.set(
                            source,
                            &["lint", "pycodestyle"],
                            "max-line-length",
                            width.into(),
                        );
                    }
                } else if !checks_width(settings) {
                    source.dropped(shown, "E501 is off, so no rule measures the lines");
                } else {
                    writer.set(source, &[], "line-length", width.into());
                    if width != BLACK_WIDTH {
                        source.imported(format!(
                            "the same width for `rasp fmt`, which wraps Python at {width} now and not at {BLACK_WIDTH}"
                        ));
                    }
                }
            }
            None => source.lost(shown, "not a number"),
        },
        "max-doc-length" => match raw.int() {
            Some(width) => writer.set(
                source,
                &["lint", "pycodestyle"],
                "max-doc-length",
                width.into(),
            ),
            None => source.lost(shown, "not a number"),
        },
        "select" | "extend-select" | "enable-extensions" | "extend-default-select" => {
            let kept = codes(source, key, raw, false);
            let ruff_key = if key == "select" {
                "select"
            } else {
                "extend-select"
            };
            if ruff_key == "extend-select" {
                writer.extend(source, lint, ruff_key, &kept);
            } else {
                writer.set(source, lint, ruff_key, toml_doc::strings(kept));
            }
        }
        "ignore" | "extend-ignore" => ignored.extend(codes(source, key, raw, true)),
        "per-file-ignores" => file_ignores(writer, source, raw, shown),
        "exclude" | "extend-exclude" => {
            leave_out(writer, source, &raw.list().unwrap_or_default(), shown);
        }
        "max-complexity" if raw.int().is_some_and(|value| value < 0) => {
            source.dropped(shown, "turned off");
        }
        "max-complexity" => match raw.int() {
            Some(value) => writer.set(source, &["lint", "mccabe"], "max-complexity", value.into()),
            None => source.lost(shown, "not a number"),
        },
        "docstring-convention" => match raw.text().as_deref() {
            Some(convention @ ("pep257" | "numpy" | "google")) => {
                writer.set(
                    source,
                    &["lint", "pydocstyle"],
                    "convention",
                    convention.into(),
                );
            }
            _ => source.lost(shown, "ruff's pydocstyle supports pep257, numpy and google"),
        },
        quotes if QUOTES.contains(&quotes) => match raw.text().as_deref().and_then(quote) {
            Some(style) => writer.set(source, &["lint", "flake8-quotes"], quotes, style.into()),
            None => source.lost(shown, "not single or double"),
        },
        "avoid-escape" => match raw.flag() {
            Some(value) => writer.set(
                source,
                &["lint", "flake8-quotes"],
                "avoid-escape",
                value.into(),
            ),
            None => source.lost(shown, "not true or false"),
        },
        "application-import-names" => match raw.list() {
            Some(items) => writer.set(
                source,
                &["lint", "isort"],
                "known-first-party",
                toml_doc::strings(items),
            ),
            None => source.lost(shown, "not a list"),
        },
        "builtins" => match raw.list() {
            Some(items) => writer.set(source, &[], "builtins", toml_doc::strings(items)),
            None => source.lost(shown, "not a list"),
        },
        "count" | "statistics" | "show-source" | "format" | "jobs" | "verbose" | "quiet"
        | "color" | "output-file" | "tee" | "benchmark" | "exit-zero" | "require-plugins" => {
            source.dropped(shown, "an output or run option, not a lint setting");
        }
        "filename" if raw.text().as_deref() == Some("*.py") => {
            source.imported(format!("{shown} (ruff's default)"));
        }
        _ => source.lost(shown, "ruff has no equivalent"),
    }
}

fn star_as_in_flake8(glob: &str) -> String {
    let mut glob = glob.to_owned();
    while glob.contains("**") {
        glob = glob.replace("**", "*");
    }
    glob
}

fn is_python(glob: &str) -> bool {
    Path::new(glob)
        .extension()
        .is_some_and(|ending| ending == "py" || ending == "pyi")
}

fn names(settings: &Settings, key: &str, rule: &str) -> bool {
    settings
        .get(key)
        .and_then(Raw::list)
        .is_some_and(|codes| codes.iter().any(|code| rule.starts_with(code.as_str())))
}

fn checks_width(settings: &Settings) -> bool {
    let is_selected = !settings.contains_key("select") || names(settings, "select", "E501");
    is_selected && !names(settings, "ignore", "E501") && !names(settings, "extend-ignore", "E501")
}

fn flake8(
    files: &Files,
    writer: &mut Writer,
    sources: &mut Vec<Source>,
    has_black: bool,
) -> Result<()> {
    let Some((name, mut settings, removal)) = flake8_config(files)? else {
        return Ok(());
    };
    let mut local = Vec::new();
    if let Removal::IniSection(path, _) = &removal {
        let text = files.read(path)?.unwrap_or_default();
        let found = ini::section(&text, &[LOCAL_PLUGINS])?;
        local.extend(
            found
                .into_iter()
                .flat_map(|(_, settings)| settings.into_keys()),
        );
    }
    let mut source = the_one_in_use(files, writer, name, removal, "Flake8")?;
    for plugin in local {
        source.lost(
            format!("{plugin} in [{LOCAL_PLUGINS}]"),
            "ruff runs no plugins written in Python",
        );
    }
    let lint: &[&'static str] = &["lint"];
    let mut ignored = Vec::new();
    let has_complexity = settings
        .get("max-complexity")
        .is_some_and(|raw| raw.int().is_none_or(|value| value >= 0));
    if !settings.contains_key("select") {
        let mut defaults = vec!["E", "F", "W"];
        if has_complexity {
            defaults.push("C90");
        }
        if settings.contains_key("docstring-convention") {
            defaults.push("D");
        }
        if QUOTES.iter().any(|key| settings.contains_key(*key)) {
            defaults.push("Q");
        }
        let kept = codes(
            &mut source,
            "default select",
            &Raw::Ini(defaults.join(",")),
            false,
        );
        writer.set(&mut source, lint, "select", toml_doc::strings(kept));
    }
    if !settings.contains_key("max-line-length") && checks_width(&settings) {
        let width = Raw::Ini(PEP8_WIDTH.to_string());
        drop(settings.insert("max-line-length".to_owned(), width));
    }
    for key in settings.keys() {
        flake8_setting(writer, &mut source, key, &settings, has_black, &mut ignored);
    }
    if !has_complexity && names(&settings, "select", COMPLEXITY) {
        source.dropped(
            COMPLEXITY,
            "Flake8 measures complexity only with a max-complexity",
        );
        ignored.push(COMPLEXITY.to_owned());
    }
    if !ignored.is_empty() {
        writer.set(&mut source, lint, "ignore", toml_doc::strings(ignored));
    }
    sources.push(source);
    Ok(())
}

fn bare(glob: &str) -> &str {
    glob.trim_start_matches("./").trim_end_matches('/')
}

fn everywhere(glob: &str) -> Option<String> {
    let name = bare(glob);
    let is_plain = !matches!(name, "" | ".") && !is_python(name) && !name.contains(['*', '?', '[']);
    let top = if glob.contains('/') { "./" } else { "" };
    is_plain.then(|| format!("{top}{name}"))
}

fn of_flake8(glob: &str) -> Vec<String> {
    let name = bare(glob);
    let is_at_the_top = glob.contains('/');
    let mut globs = Vec::new();
    if matches!(name, "" | ".") {
        return globs;
    }
    if is_python(name) || name.contains('*') {
        let top = if is_at_the_top && !name.contains('/') {
            "./"
        } else {
            ""
        };
        globs.push(format!("{top}{name}"));
    }
    if !(is_python(name) || is_at_the_top && name.ends_with('*')) {
        let deep = if is_at_the_top { "" } else { "**/" };
        globs.push(format!("{deep}{name}/**"));
    }
    globs
}

fn by_file(glob: &str) -> Vec<String> {
    let glob = glob.trim_end_matches('/');
    let name = glob.rsplit('/').next().unwrap_or(glob);
    let is_file = [".py", ".pyi", ".ipynb"]
        .iter()
        .any(|end| name.ends_with(end));
    let folder = if glob.contains('/') {
        format!("{glob}/**")
    } else {
        format!("**/{glob}/**")
    };
    match (is_file, name.contains(['*', '?', '['])) {
        (true, _) => vec![glob.to_owned()],
        (false, true) if name == "**" => vec![glob.to_owned()],
        (false, true) => vec![glob.to_owned(), folder],
        (false, false) => vec![folder],
    }
}

fn excludes(settings: &Settings, read: impl Fn(&Raw) -> Option<Vec<String>>) -> Vec<String> {
    ["exclude", "extend-exclude", "force-exclude"]
        .iter()
        .filter_map(|key| settings.get(*key))
        .filter_map(read)
        .flatten()
        .collect()
}

pub(crate) fn import(files: &mut Files, sources: &mut Vec<Source>) -> Result<()> {
    let black_settings = pyproject_table(files, "black")?;
    let flake8_settings = flake8_config(files)?.map(|(_, settings, _)| settings);
    let has_black = black_settings.is_some();
    let has_isort = isort_config(files)?.is_some();
    let has_flake8 = flake8_settings.is_some();
    if !has_black && !has_isort && !has_flake8 {
        return Ok(());
    }
    let mut writer = Writer::open(files)?;
    writer.left_by_black = black_settings.map(|settings| {
        excludes(&settings, |raw| {
            raw.text().as_deref().and_then(exclude_globs)
        })
    });
    writer.left_by_flake8 = flake8_settings.map(|settings| {
        excludes(&settings, |raw| {
            let globs = raw.list()?;
            Some(globs.iter().filter_map(|glob| everywhere(glob)).collect())
        })
    });
    black(files, &mut writer, sources, has_flake8)?;
    flake8(files, &mut writer, sources, has_black)?;
    let width = writer.integer(&[], "line-length").unwrap_or(BLACK_WIDTH);
    isort(files, &mut writer, sources, width)?;
    writer.finish(files);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{exclude_globs, per_file_ignores, quote};

    #[test]
    fn turns_simple_black_excludes_into_globs() {
        assert_eq!(
            exclude_globs("/(\n  \\.eggs  # eggs\n  | build\n  | migrations/generated\n)/\n")
                .unwrap(),
            [".eggs", "build", "**/migrations/generated"]
        );
        assert_eq!(exclude_globs("^/docs/").unwrap(), ["./docs"]);
        assert!(exclude_globs(".*_pb2\\.py").is_none());
    }

    #[test]
    fn a_part_of_a_name_in_a_black_exclude_becomes_a_glob() {
        for (regex, globs) in [
            ("_pb2\\.py$", &["**/*_pb2.py"][..]),
            ("\\.pyi$", &["**/*.pyi"]),
            ("gen_", &["**/*gen_*"]),
            ("/gen_", &["gen_*"]),
            ("generated", &["**/*generated*"]),
            ("data/cases", &["**/*data/cases*"]),
            ("docs/conf\\.py$", &["**/*docs/conf.py"]),
            ("^/docs", &["./docs*"]),
            ("^/gen_", &["./gen_*"]),
            ("(build|dist)", &["**/*build*", "**/*dist*"]),
            ("/(build/|a_pb2\\.py$)", &["build", "a_pb2.py"]),
            ("/build/|_pb2\\.py$", &["build", "**/*_pb2.py"]),
            ("(/build/|^/setup\\.py$)", &["build", "./setup.py"]),
            ("^/docs/|/build/", &["./docs", "build"]),
            ("^/(docs|site)/", &["./docs", "./site"]),
        ] {
            assert_eq!(exclude_globs(regex).unwrap(), globs, "{regex}");
        }
        for regex in [
            "^docs/",
            "gen_[0-9]",
            "build|(docs|site)/",
            "/((a|b)/|c)",
            ")a(",
        ] {
            assert_eq!(exclude_globs(regex), None, "{regex}");
        }
    }

    #[test]
    fn reads_flake8_per_file_ignores_in_both_layouts() {
        let map =
            per_file_ignores("\n__init__.py:F401\ntests/*:S101,D\nsetup.py:E501 docs/conf.py:E402");
        assert_eq!(map["__init__.py"], ["F401"]);
        assert_eq!(map["tests/*"], ["S101", "D"]);
        assert_eq!(map["setup.py"], ["E501"]);
        assert_eq!(map["docs/conf.py"], ["E402"]);
    }

    #[test]
    fn maps_quote_settings() {
        assert_eq!(quote("'"), Some("single"));
        assert_eq!(quote("\""), Some("double"));
        assert_eq!(quote("double"), Some("double"));
        assert_eq!(quote("both"), None);
    }
}
