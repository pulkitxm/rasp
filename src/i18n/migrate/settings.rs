use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context as _, Result};
use oxc_resolver::Resolver;
use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table, value};

use super::refusal::Refusal;
use super::request::Request;
use super::texts;
use super::{Found, Lost};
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
    if settings.is_empty() && found.request.is_none() {
        return Config::parse(&before, &path);
    }
    let has_request = found.request.is_some();
    let mut request = found.request.take().unwrap_or_default();
    let text = |value: Option<Value>| value.and_then(|value| value.as_str().map(str::to_owned));
    let locales: Vec<String> = settings
        .remove("locales")
        .and_then(|list| serde_json::from_value(list).ok())
        .unwrap_or_default();
    let is_routed = settings.contains_key("defaultLocale");
    let source = text(settings.remove("defaultLocale"))
        .or_else(|| request.fallback.clone())
        .or_else(|| request.locale.clone());
    let known: BTreeSet<String> = if locales.is_empty() {
        request.locale.iter().cloned().collect()
    } else {
        locales.iter().cloned().collect()
    };
    let sources = std::mem::take(&mut request.texts);
    let read = |file: &texts::TextFile| files.read(&file.path).ok().flatten();
    let texts = texts::read(&sources, read, resolver, root, &known);
    let source = source.or_else(|| texts.base.as_ref().map(|(base, _)| base.clone()));
    if let (Some(source), Some((base, line))) = (&source, &texts.base)
        && source != base
    {
        let what = format!(
            "the texts of {base} are read here by name: where they stood in for a missing text, the text in {source} is shown now"
        );
        found.lose(Lost::told(&request.path, *line, what));
    }
    let i18n = table(doc.as_table_mut(), "i18n")?;
    set(i18n, "source", source.map(value));
    if !locales.is_empty() {
        set(
            i18n,
            "locales",
            Some(value(locales.iter().collect::<toml_edit::Array>())),
        );
    }
    let has_paths = i18n.contains_key("paths");
    if !has_paths {
        let is_blind = texts.template.is_none() && texts.lost.is_empty() && has_request;
        found.lost.extend(texts.lost);
        if is_blind {
            let what = "rasp cannot see which files `messages` reads: set `paths` in [i18n] first";
            found.lose(Lost::open(&request.path, request.line, what));
        }
    }
    if let Some(template) = texts.template {
        let paths = std::iter::once(template).collect::<toml_edit::Array>();
        set(i18n, "paths", Some(value(paths)));
    }
    if i18n.contains_key("source") {
        found
            .lost
            .retain(|lost| !lost.what.contains("set `source` in [i18n] first"));
    }
    let generate = table(i18n, "generate")?;
    if !found.is_typed {
        set(generate, "strict", Some(value(false)));
    }
    if texts.is_merged {
        set(generate, "file-namespaces", Some(value(false)));
    }
    routing(generate, &mut settings);
    addresses(generate, &mut settings, &locales)?;
    if has_request && !is_routed && !request.reads_segment {
        let cookie = request.cookie.clone().map_or_else(|| value(false), value);
        set(generate, "cookie", Some(cookie));
        let detect = match (&request.cookie, request.reads_accepted) {
            (_, true) => None,
            (Some(_), false) => Some(value("cookie")),
            (None, false) => Some(value(false)),
        };
        set(generate, "detect-locale", detect);
    }
    unknown(generate, found, &request);
    let zone = request.time_zone.take();
    let zone = zone.or_else(|| text(settings.remove("timeZone")));
    set(generate, "time-zone", zone.map(value));
    let formats = request
        .formats
        .take()
        .or_else(|| settings.remove("formats"));
    if let Some(Value::Object(formats)) = formats {
        for (kind, styles) in formats {
            let kind = if kind == "dateTime" {
                "date-time".to_owned()
            } else {
                kind
            };
            let target = table(table(generate, "formats")?, &kind)?;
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

fn unknown(generate: &mut Table, found: &mut Found, request: &Request) {
    if generate.contains_key("unknown-locale") {
        return;
    }
    match request.refusal {
        Refusal::Never => {}
        Refusal::Always if request.reads_segment => {
            set(generate, "unknown-locale", Some(value("not-found")));
        }
        Refusal::Always | Refusal::Unread => {
            let line = request.exit.unwrap_or(request.line);
            let what = "rasp cannot read when an unknown language is answered with 404 here: set `unknown-locale` in [i18n.generate] first, to \"not-found\" for a 404 or to \"default\" for the default language";
            found.lose(Lost::open(&request.path, line, what));
        }
    }
}

fn table<'t>(parent: &'t mut Table, name: &str) -> Result<&'t mut Table> {
    let entry = parent.entry(name).or_insert_with(|| {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    });
    if !entry.is_table() {
        let inline = std::mem::take(entry);
        *entry = Item::Table(inline.into_table().unwrap_or_default());
    }
    entry
        .as_table_mut()
        .with_context(|| format!("`{name}` in the config is no table"))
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

fn mode_of(prefix: Option<&Value>) -> Option<String> {
    let mode = prefix.map(|prefix| prefix.get("mode").unwrap_or(prefix));
    mode.and_then(Value::as_str).map(str::to_owned)
}

fn addresses(
    generate: &mut Table,
    settings: &mut serde_json::Map<String, Value>,
    locales: &[String],
) -> Result<()> {
    if let Some(Value::Object(paths)) = settings.remove("pathnames")
        && !paths.is_empty()
        && !generate.contains_key("pathnames")
    {
        let target = table(generate, "pathnames")?;
        for (route, shown) in paths {
            set(target, &route, item(&shown));
        }
    }
    let Some(Value::Array(domains)) = settings.remove("domains") else {
        return Ok(());
    };
    let mut list = toml_edit::ArrayOfTables::new();
    for domain in &domains {
        let mut each = Table::new();
        set(&mut each, "domain", domain.get("domain").and_then(item));
        let default = domain.get("defaultLocale").and_then(item);
        set(&mut each, "default-locale", default);
        let own = domain.get("locales").and_then(Value::as_array);
        let own: toml_edit::Array = own.map_or_else(
            || locales.iter().map(String::as_str).collect(),
            |own| own.iter().filter_map(Value::as_str).collect(),
        );
        set(&mut each, "locales", Some(value(own)));
        set(
            &mut each,
            "prefix",
            mode_of(domain.get("localePrefix")).map(value),
        );
        list.push(each);
    }
    if !list.is_empty() {
        set(generate, "domains", Some(Item::ArrayOfTables(list)));
    }
    Ok(())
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
                ("partitioned", "partitioned"),
                ("priority", "priority"),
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
