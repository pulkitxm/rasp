use std::path::Path;

use anyhow::{Context as _, Result};
use oxc_resolver::Resolver;
use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table, value};

use super::Found;
use super::request::Request;
use super::value::Place;
use crate::config::{Config, FILE_NAMES};
use crate::migrate::Files;

pub(super) fn write(
    root: &Path,
    files: &mut Files,
    found: &mut Found,
    resolver: &Resolver,
) -> Result<Config> {
    let name = FILE_NAMES
        .iter()
        .find(|name| files.has(name))
        .unwrap_or(&FILE_NAMES[0]);
    let path = files.path(name);
    let before = files.read(&path)?.unwrap_or_default();
    let mut doc: DocumentMut = before
        .parse()
        .with_context(|| format!("invalid TOML in {name}"))?;
    let mut settings = std::mem::take(&mut found.settings);
    let mut request = found.request.take();
    let (request_path, request) = match &mut request {
        Some((path, request)) => (path.clone(), std::mem::take(request)),
        None => (root.to_path_buf(), Request::default()),
    };
    let text = |value: Option<Value>| value.and_then(|value| value.as_str().map(str::to_owned));
    let locales: Vec<String> = settings
        .remove("locales")
        .and_then(|list| serde_json::from_value(list).ok())
        .unwrap_or_default();
    let is_routed = settings.contains_key("defaultLocale");
    let source = text(settings.remove("defaultLocale"))
        .or_else(|| request.fallback.clone())
        .or_else(|| request.locale.clone());
    let i18n = table(doc.as_table_mut(), "i18n");
    set(i18n, "source", source.map(value));
    if !locales.is_empty() {
        set(
            i18n,
            "locales",
            Some(value(locales.iter().collect::<toml_edit::Array>())),
        );
    }
    let known = if locales.is_empty() {
        request.locale.iter().cloned().collect()
    } else {
        locales
    };
    let place = Place {
        path: &request_path,
        resolver,
        steps: 0,
    };
    let (template, is_spread) = texts(&request, &place, root, &known);
    if let Some(template) = template {
        set(
            i18n,
            "paths",
            Some(value(
                std::iter::once(template).collect::<toml_edit::Array>(),
            )),
        );
    }
    let generate = table(i18n, "generate");
    if !found.is_typed {
        set(generate, "strict", Some(value(false)));
    }
    if is_spread {
        set(generate, "file-namespaces", Some(value(false)));
    }
    routing(generate, &mut settings);
    if !is_routed && !request.reads_segment {
        set(generate, "cookie", request.cookie.clone().map(value));
        let detect = if request.cookie.is_some() {
            value("cookie")
        } else {
            value(false)
        };
        set(generate, "detect-locale", Some(detect));
    }
    set(generate, "time-zone", request.time_zone.map(value));
    if let Some(Value::Object(formats)) = request.formats {
        for (kind, styles) in formats {
            let kind = if kind == "dateTime" {
                "date-time".to_owned()
            } else {
                kind
            };
            let target = table(table(generate, "formats"), &kind);
            for (name, style) in styles.as_object().into_iter().flatten() {
                set(target, name, item(style));
            }
        }
    }
    let after = doc.to_string();
    let config = Config::parse(&after, &path)?;
    if after != before {
        files.write(path, after);
    }
    Ok(config)
}

fn table<'t>(parent: &'t mut Table, name: &str) -> &'t mut Table {
    let entry = parent.entry(name).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    if !entry.is_table() {
        let inline = std::mem::take(entry);
        *entry = Item::Table(inline.into_table().unwrap_or_default());
    }
    match entry {
        Item::Table(table) => table,
        _ => unreachable!("the entry was made a table above"),
    }
}

fn set(table: &mut Table, name: &str, item: Option<Item>) {
    if let Some(item) = item
        && !table.contains_key(name)
    {
        drop(table.insert(name, item));
        table.set_implicit(false);
    }
}

fn item(json: &Value) -> Option<Item> {
    Some(match json {
        Value::Bool(on) => value(*on),
        Value::Number(number) => value(number.as_i64()?),
        Value::String(text) => value(text.as_str()),
        Value::Object(items) => {
            let mut inline = toml_edit::InlineTable::new();
            for (name, each) in items {
                drop(inline.insert(name, item(each)?.into_value().ok()?));
            }
            value(inline)
        }
        _ => return None,
    })
}

fn routing(generate: &mut Table, settings: &mut serde_json::Map<String, Value>) {
    let (mode, prefixes) = match settings.remove("localePrefix") {
        Some(Value::Object(mut prefix)) => (prefix.remove("mode"), prefix.remove("prefixes")),
        mode => (mode, None),
    };
    let mode = mode.as_ref().and_then(Value::as_str).map(str::to_owned);
    set(
        generate,
        "prefix",
        mode.filter(|mode| mode != "always").map(value),
    );
    set(generate, "prefixes", prefixes.as_ref().and_then(item));
    if settings.remove("localeDetection") == Some(Value::Bool(false)) {
        set(generate, "detect-locale", Some(value(false)));
    }
    if settings.remove("alternateLinks") == Some(Value::Bool(false)) {
        set(generate, "alternate-links", Some(value(false)));
    }
    let cookie = match settings.remove("localeCookie") {
        Some(Value::Object(options)) => {
            let known = [
                ("name", "name"),
                ("maxAge", "max-age"),
                ("domain", "domain"),
                ("path", "path"),
                ("sameSite", "same-site"),
                ("secure", "secure"),
            ];
            let mut inline = toml_edit::InlineTable::new();
            drop(inline.insert("name", "NEXT_LOCALE".into()));
            for (theirs, ours) in known {
                let found = options.get(theirs).and_then(item);
                if let Some(found) = found.and_then(|found| found.into_value().ok()) {
                    drop(inline.insert(ours, found));
                }
            }
            Some(value(inline))
        }
        Some(Value::Bool(false)) => Some(value(false)),
        _ => None,
    };
    set(generate, "cookie", cookie);
}

fn texts(
    request: &Request,
    place: &Place<'_>,
    root: &Path,
    locales: &[String],
) -> (Option<String>, bool) {
    let found: Vec<String> = request
        .texts
        .iter()
        .filter_map(|file| file.template(place, root, locales))
        .collect();
    let is_spread = request.texts.iter().any(|file| file.is_spread);
    let template = match found.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        several => {
            let folders: std::collections::BTreeSet<&str> = several
                .iter()
                .filter_map(|each| Some(each.rsplit_once('/')?.0))
                .collect();
            let ending = several.first().and_then(|each| each.rsplit_once('.'));
            match (folders.first(), ending) {
                (Some(folder), Some((_, ending)))
                    if folders.len() == 1 && folder.contains("{locale}") =>
                {
                    Some(format!("{folder}/{{namespace}}.{ending}"))
                }
                _ => several.first().cloned(),
            }
        }
    };
    (template, is_spread && found.len() > 1)
}
