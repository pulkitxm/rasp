use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

use super::uses::{Given, Key, Use};
use crate::i18n::check::{self, LoadedBundle, Namespace};
use crate::i18n::config::I18nConfig;
use crate::i18n::discover::Project;
use crate::i18n::formats::{self, Kind, Message, Node};
use crate::i18n::icu::{self, Argument, Part};
use crate::i18n::plural;

#[derive(Debug)]
pub(crate) struct Text {
    pub(crate) parts: Vec<Part>,
    pub(crate) broken: Option<String>,
    pub(crate) rel: String,
    pub(crate) line: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Locale {
    pub(crate) texts: BTreeMap<String, Text>,
    tree: Option<Tree>,
}

type Tree = Map<String, Value>;

#[derive(Debug)]
pub(crate) struct Catalog {
    pub(crate) source: String,
    pub(crate) locales: Vec<String>,
    pub(crate) read: BTreeMap<String, Locale>,
}

const fn is_supported(kind: Kind) -> bool {
    matches!(kind, Kind::Json | Kind::Yaml)
}

pub(crate) fn load(
    root: &std::path::Path,
    config: &crate::config::Config,
    project: &Project,
) -> Result<Catalog> {
    let i18n = &config.i18n;
    if i18n.separator() != "." {
        bail!("`rasp i18n generate` needs `.` as the `key-separator` in [i18n]");
    }
    let mut errors = Vec::new();
    let mut bundles = check::load(project, i18n, &mut errors);
    bundles.retain(|bundle| is_supported(bundle.bundle.kind));
    check::refuse_unknown_locales(root, config, &bundles, false)?;
    let broken = errors
        .iter()
        .find(|(_, _, message)| !message.starts_with('\u{1}'));
    if let Some((rel, line, message)) = broken {
        bail!("cannot read {rel}:{line}: {message}");
    }
    let bundle = match bundles.as_slice() {
        [] => bail!("found no JSON or YAML locale files; name them in `paths` of [i18n]"),
        [bundle] => bundle,
        several => {
            let templates = several.iter().map(|each| each.bundle.template.as_str());
            bail!(
                "found {} sets of locale files: {}; name one in `paths` of [i18n]",
                several.len(),
                templates.collect::<Vec<_>>().join(", ")
            )
        }
    };
    let read = bundle
        .locales
        .iter()
        .map(|(locale, namespaces)| {
            Ok((locale.clone(), locale_of(bundle, locale, namespaces, i18n)?))
        })
        .collect::<Result<_>>()?;
    Ok(Catalog {
        source: bundle.source.clone(),
        locales: in_order(bundle, i18n),
        read,
    })
}

fn in_order(bundle: &LoadedBundle, config: &I18nConfig) -> Vec<String> {
    if !config.locales.is_empty() {
        return config.locales.clone();
    }
    let others = bundle
        .locales
        .keys()
        .filter(|locale| **locale != bundle.source);
    std::iter::once(&bundle.source)
        .chain(others)
        .cloned()
        .collect()
}

fn locale_of(
    bundle: &LoadedBundle,
    locale: &str,
    namespaces: &BTreeMap<String, Namespace>,
    config: &I18nConfig,
) -> Result<Locale> {
    let mut read = Locale::default();
    let mut tree = Tree::new();
    for (name, namespace) in namespaces {
        let inside = if config.generate.file_namespaces {
            name.replace('/', ".")
        } else {
            String::new()
        };
        for (_, path) in &namespace.files {
            let text = formats::read_text(path)?;
            if let Ok(node) = formats::parse_node(&text, bundle.bundle.kind == Kind::Json) {
                put(&mut tree, &inside, value_of(unwrapped(node, locale)));
            }
        }
        for (key, located) in &namespace.entries {
            let Message::Text(text) = &located.entry.message else {
                bail!(
                    "{}:{} `{key}` is not a text",
                    located.rel,
                    located.entry.line
                );
            };
            let full = if inside.is_empty() {
                key.clone()
            } else {
                format!("{inside}.{key}")
            };
            let (parts, broken) = match (at(&tree, &full), icu::parse(text)) {
                (Some(Value::Null), _) => continue,
                (Some(Value::Number(_) | Value::Bool(_)), _) => (
                    icu::unreadable(""),
                    Some(format!("{text} is not a text in quotes")),
                ),
                (_, Ok(parts)) => (parts, None),
                (_, Err(error)) => (icu::unreadable(text), Some(error)),
            };
            let (rel, line) = (located.rel.clone(), located.entry.line);
            let text = Text {
                parts,
                broken,
                rel,
                line,
            };
            drop(read.texts.insert(full, text));
        }
    }
    read.tree = Some(tree);
    Ok(read)
}

fn unwrapped(node: Node, locale: &str) -> Node {
    match node {
        Node::Map(mut items) => match items.as_mut_slice() {
            [(key, Node::Map(inner))]
                if plural::is_locale(key) && plural::same_language(key, locale) =>
            {
                Node::Map(std::mem::take(inner))
            }
            _ => Node::Map(items),
        },
        other => other,
    }
}

fn value_of(node: Node) -> Value {
    match node {
        Node::Str(text) => json!(text),
        Node::Map(items) => {
            let items = items.into_iter();
            Value::Object(items.map(|(key, value)| (key, value_of(value))).collect())
        }
        Node::Seq(items) => items.into_iter().map(value_of).collect(),
        Node::Other(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
    }
}

fn put(tree: &mut Tree, inside: &str, value: Value) {
    let Value::Object(items) = value else {
        return;
    };
    let mut target = tree;
    for step in inside.split('.').filter(|step| !step.is_empty()) {
        let next = target.entry(step).or_insert_with(|| json!({}));
        let Value::Object(next) = next else {
            return;
        };
        target = next;
    }
    target.extend(items);
}

fn at<'t>(tree: &'t Tree, key: &str) -> Option<&'t Value> {
    let (head, rest) = key.split_once('.').unwrap_or((key, ""));
    let mut found = tree.get(head)?;
    for step in rest.split('.').filter(|step| !step.is_empty()) {
        found = match found {
            Value::Object(items) => items.get(step)?,
            Value::Array(items) => items.get(step.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(found)
}

#[derive(Debug, Default)]
pub(crate) struct Raws(BTreeSet<String>);

impl Raws {
    pub(crate) fn holds(&self, key: &str) -> bool {
        let is_above = |held: &String| {
            held.is_empty()
                || key
                    .strip_prefix(held.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        self.0.iter().any(is_above)
    }

    pub(crate) fn of<'u>(uses: impl Iterator<Item = &'u Use>, reads_elsewhere: bool) -> Self {
        let mut found = BTreeSet::new();
        for each in uses {
            if !(each.is_raw || each.is_open && reads_elsewhere) {
                continue;
            }
            match &each.key {
                Key::Exact(key) => _ = found.insert(key.clone()),
                Key::Prefix(key) => {
                    _ = found.insert(
                        key.rsplit_once('.')
                            .map_or("", |(above, _)| above)
                            .to_owned(),
                    );
                }
            }
        }
        let has_above = |key: &str| {
            !key.is_empty() && found.contains("")
                || key
                    .match_indices('.')
                    .any(|(end, _)| key.get(..end).is_some_and(|above| found.contains(above)))
        };
        Self(
            found
                .iter()
                .filter(|key| !has_above(key))
                .cloned()
                .collect(),
        )
    }
}

impl Catalog {
    fn tree(&self, locale: &str) -> Option<&Tree> {
        self.read.get(locale)?.tree.as_ref()
    }

    fn raw_keys(&self, raws: &Raws) -> BTreeSet<String> {
        let every = || {
            let trees = self.locales.iter().filter_map(|locale| self.tree(locale));
            trees.flat_map(Tree::keys).cloned().collect::<Vec<_>>()
        };
        let keys = raws.0.iter();
        keys.flat_map(|key| {
            if key.is_empty() {
                every()
            } else {
                vec![key.clone()]
            }
        })
        .collect()
    }

    pub(crate) fn messages(&self, locale: &str, raws: &Raws) -> (Value, usize) {
        let mut messages = Map::new();
        let mut borrowed = 0;
        let own = self.read.get(locale).map(|read| &read.texts);
        let source = self.read.get(&self.source).map(|read| &read.texts);
        let keys: BTreeSet<&String> = own
            .iter()
            .chain(&source)
            .flat_map(|texts| texts.keys())
            .collect();
        for key in keys {
            let found = own.and_then(|texts| texts.get(key));
            borrowed += usize::from(found.is_none());
            if let Some(text) = found.or_else(|| source?.get(key)) {
                drop(messages.insert(key.clone(), icu::compiled(&text.parts)));
            }
        }
        for key in self.raw_keys(raws) {
            let of = |locale: &str| at(self.tree(locale)?, &key);
            if let Some(value) = of(locale).or_else(|| of(&self.source)) {
                drop(messages.insert(format!("raw:{key}"), value.clone()));
            }
        }
        (Value::Object(messages), borrowed)
    }

    pub(crate) fn missing(&self, locale: &str, used: &BTreeSet<String>) -> Vec<String> {
        let holds = |locale: &str, key: &str| {
            let read = self.read.get(locale);
            read.is_some_and(|read| read.texts.contains_key(key))
        };
        let has = |locale: &str, key: &str| {
            key.strip_prefix("raw:").map_or_else(
                || holds(locale, key),
                |key| self.tree(locale).and_then(|tree| at(tree, key)).is_some(),
            )
        };
        let gone = used
            .iter()
            .filter(|key| has(&self.source, key) && !has(locale, key));
        gone.map(|key| key.trim_start_matches("raw:").to_owned())
            .collect()
    }

    pub(crate) fn picked<'u>(
        &self,
        uses: impl Iterator<Item = &'u Use> + Clone,
        raws: &Raws,
        reads_elsewhere: bool,
    ) -> BTreeSet<String> {
        let every: BTreeSet<&str> = self
            .read
            .values()
            .flat_map(|read| read.texts.keys().map(String::as_str))
            .collect();
        let mut picked = BTreeSet::new();
        for each in uses.clone().filter(|each| !each.is_raw) {
            match &each.key {
                Key::Exact(key) => {
                    picked.extend(every.get(key.as_str()).map(|key| (*key).to_owned()));
                }
                Key::Prefix(start) => {
                    let after = every.range(start.as_str()..);
                    let below = after.take_while(|key| key.starts_with(start.as_str()));
                    picked.extend(below.map(|key| (*key).to_owned()));
                }
            }
        }
        let wanted = Raws::of(uses, reads_elsewhere);
        let holder = |key: &String| {
            let held = self.raw_keys(raws);
            let above = held
                .into_iter()
                .find(|held| key == held || key.starts_with(&format!("{held}.")));
            above.map(|key| format!("raw:{key}"))
        };
        picked.extend(self.raw_keys(&wanted).iter().filter_map(holder));
        picked
    }

    pub(crate) fn unfilled(&self, each: &Use) -> Option<String> {
        let Key::Exact(key) = &each.key else {
            return None;
        };
        let text = self.read.get(&self.source)?.texts.get(key)?;
        let needed = icu::arguments(&text.parts).into_iter();
        let needed = needed
            .filter(|(_, argument)| !argument.is_tag)
            .map(|(name, _)| name);
        let missing: Vec<String> = match &each.given {
            _ if each.is_raw => Vec::new(),
            Given::Nothing => needed.collect(),
            Given::Names(names) => needed.filter(|name| !names.contains(name)).collect(),
            Given::Unknown => Vec::new(),
        };
        let line = each.line;
        (!missing.is_empty())
            .then(|| format!("{line} `{key}` gets no value for {}", missing.join(", ")))
    }

    fn list_pattern(&self, key: &str) -> String {
        let Some(tree) = self.tree(&self.source) else {
            return key.to_owned();
        };
        let mut before = String::new();
        let mut pattern = String::new();
        for step in key.split('.') {
            let is_in_list = !before.is_empty() && at(tree, &before).is_some_and(Value::is_array);
            for text in [&mut before, &mut pattern] {
                if !text.is_empty() {
                    text.push('.');
                }
            }
            before.push_str(step);
            pattern.push_str(if is_in_list { "${number}" } else { step });
        }
        pattern
    }

    pub(crate) fn types(&self) -> String {
        let mut texts: BTreeMap<String, BTreeMap<String, (Argument, bool)>> = BTreeMap::new();
        let mut namespaces = BTreeSet::new();
        let source = self
            .read
            .get(&self.source)
            .into_iter()
            .flat_map(|read| &read.texts);
        for (key, text) in source {
            let pattern = self.list_pattern(key);
            for (end, _) in pattern.match_indices('.') {
                namespaces.extend(pattern.get(..end).map(quoted));
            }
            let mut arguments: BTreeMap<_, _> = icu::arguments(&text.parts)
                .into_iter()
                .map(|(name, argument)| (name, (argument, false)))
                .collect();
            if let Some(before) = texts.remove(&pattern) {
                arguments = merged(before, arguments);
            }
            drop(texts.insert(pattern, arguments));
        }
        let mut out = String::from("export interface Texts {\n");
        let mut kinds = BTreeSet::new();
        for (pattern, arguments) in &texts {
            let name = quoted(pattern);
            let name = if name.starts_with('`') {
                format!("[key: {name}]")
            } else {
                name
            };
            _ = writeln!(
                out,
                "{name}: {{ {} }};",
                arguments_type(arguments, &mut kinds)
            );
        }
        let tree = self.tree(&self.source).cloned().unwrap_or_default();
        let namespaces: Vec<String> = namespaces.into_iter().collect();
        let namespaces = if namespaces.is_empty() {
            "never".to_owned()
        } else {
            namespaces.join(" | ")
        };
        _ = write!(
            out,
            "}}\n\nexport interface Tree {}\n\nexport type KnownNamespace = {namespaces};\n",
            shape(&Value::Object(tree))
        );
        if kinds.is_empty() {
            return out;
        }
        let kinds: Vec<_> = kinds.into_iter().collect();
        format!(
            "import type {{ {} }} from \"./keys\";\n\n{out}",
            kinds.join(", ")
        )
    }
}

fn merged(
    mut before: BTreeMap<String, (Argument, bool)>,
    after: BTreeMap<String, (Argument, bool)>,
) -> BTreeMap<String, (Argument, bool)> {
    for (name, (_, is_optional)) in &mut before {
        *is_optional |= !after.contains_key(name);
    }
    for (name, (argument, _)) in after {
        let found = before
            .entry(name)
            .or_insert_with(|| (Argument::default(), true));
        found.0.is_count |= argument.is_count;
        found.0.is_time |= argument.is_time;
        found.0.is_tag |= argument.is_tag;
        if let Some(choices) = argument.choices {
            found.0.choices.get_or_insert_default().extend(choices);
        }
    }
    before
}

fn arguments_type(
    arguments: &BTreeMap<String, (Argument, bool)>,
    kinds: &mut BTreeSet<&'static str>,
) -> String {
    let each = arguments.iter().map(|(name, (argument, is_optional))| {
        let (kind, of) = match argument {
            Argument { is_tag: true, .. } => ("Tag", None),
            Argument {
                is_count: true,
                is_time: true,
                ..
            } => ("number", None),
            Argument { is_count: true, .. } => ("Count", None),
            Argument { is_time: true, .. } => ("When", None),
            Argument {
                choices: Some(choices),
                ..
            } => {
                let known: Vec<String> = choices
                    .iter()
                    .map(|choice| json!(choice).to_string())
                    .collect();
                let known = if known.is_empty() {
                    "never".to_owned()
                } else {
                    known.join(" | ")
                };
                ("Choice", Some(known))
            }
            _ => ("Text", None),
        };
        if kind != "number" {
            _ = kinds.insert(kind);
        }
        let of = of.map_or_default(|known| format!("<{known}>"));
        let mark = if *is_optional { "?" } else { "" };
        format!("{}{mark}: {kind}{of}", json!(name))
    });
    each.collect::<Vec<_>>().join("; ")
}

fn quoted(pattern: &str) -> String {
    if pattern.contains("${number}") {
        let escaped = pattern.replace('\\', "\\\\").replace('`', "\\`");
        format!("`{escaped}`")
    } else {
        json!(pattern).to_string()
    }
}

fn shape(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(_) => "boolean".to_owned(),
        Value::Number(_) => "number".to_owned(),
        Value::String(_) => "string".to_owned(),
        Value::Array(items) => {
            let shapes: BTreeSet<String> = items.iter().map(shape).collect();
            let shapes: Vec<String> = shapes.into_iter().collect();
            match shapes.as_slice() {
                [] => "never[]".to_owned(),
                [one] => format!("({one})[]"),
                several => format!("({})[]", several.join(" | ")),
            }
        }
        Value::Object(items) => {
            let each = items
                .iter()
                .map(|(key, value)| format!("{}: {}", json!(key), shape(value)));
            format!("{{ {} }}", each.collect::<Vec<_>>().join("; "))
        }
    }
}
