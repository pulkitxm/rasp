use anyhow::{Context as _, Result};
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};

const PLACES: [(&str, &[&str]); 5] = [
    ("lychee.toml", &[]),
    ("Cargo.toml", &["package", "metadata", "lychee"]),
    ("Cargo.toml", &["workspace", "metadata", "lychee"]),
    ("pyproject.toml", &["tool", "lychee"]),
    ("package.json", &["lychee"]),
];
const SAME_IN_RASP: [&str; 7] = [
    "host_concurrency",
    "host_request_interval",
    "max_cache_age",
    "max_concurrency",
    "max_retries",
    "root_dir",
    "timeout",
];
const ABOUT_THE_OUTPUT: [&str; 11] = [
    "dump",
    "dump_inputs",
    "format",
    "generate",
    "host_stats",
    "mode",
    "no_progress",
    "output",
    "suggest",
    "threads",
    "verbose",
];

struct Found {
    shown: String,
    name: &'static str,
    settings: Table,
    removal: Removal,
}

fn found(files: &Files) -> Result<Vec<Found>> {
    let mut all = Vec::new();
    for (name, keys) in PLACES {
        let path = files.path(name);
        let is_hidden = !all.is_empty();
        let text = match files.read(&path) {
            Ok(Some(text)) if keys.is_empty() || text.contains("lychee") => text,
            Err(error) if !is_hidden => return Err(error),
            _ => continue,
        };
        let settings = match settings(name, &text, keys) {
            Ok(Some(settings)) => settings,
            Err(error) if !is_hidden => return Err(error),
            _ => continue,
        };
        let (shown, removal) = match keys {
            [] => (name.to_owned(), Removal::Files(vec![path])),
            [key] => (format!("{key} in {name}"), Removal::PackageKey(key)),
            keys => (
                format!("[{}] in {name}", keys.join(".")),
                Removal::Table(path, keys.to_vec()),
            ),
        };
        all.push(Found {
            shown,
            name,
            settings,
            removal,
        });
    }
    Ok(all)
}

pub(super) fn moves(files: &Files) -> Result<Vec<Move>> {
    let mut found = found(files)?.into_iter();
    let Some(first) = found.next() else {
        return Ok(Vec::new());
    };
    let mut source = Source::new(first.shown.clone(), "[lint.links] in rasp.toml");
    source.removal = Some(first.removal);
    let table = table(first.settings, first.name, &mut source);
    if let Some(next) = found.find(|next| !next.settings.is_empty()) {
        source.lost(
            next.shown,
            format!(
                "rasp passes it over now and would read it without {}",
                first.shown
            ),
        );
    }
    Ok(vec![Move {
        table,
        source,
        path: &["lint", "links"],
        beside: &["online", "private_hosts"],
        native: None,
        proof: Proof::Links,
        is_draft: false,
    }])
}

fn forget_nulls(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(all) => {
            all.retain(|_, value| !value.is_null());
            all.values_mut().for_each(forget_nulls);
        }
        serde_json::Value::Array(all) => all.iter_mut().for_each(forget_nulls),
        _ => {}
    }
}

fn settings(name: &str, text: &str, keys: &[&str]) -> Result<Option<Table>> {
    let mut settings: Value = if name == "package.json" {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut package: serde_json::Value =
            serde_json::from_str(text).with_context(|| format!("invalid {name}"))?;
        let mut given = package.get_mut("lychee").map(serde_json::Value::take);
        given.iter_mut().for_each(forget_nulls);
        let given = given
            .filter(|given| !given.is_null())
            .map(Value::try_from)
            .transpose()
            .with_context(|| format!("invalid lychee settings in {name}"))?;
        return Ok(given.and_then(|given| given.as_table().cloned()));
    } else {
        Value::Table(text.parse().with_context(|| format!("invalid {name}"))?)
    };
    for key in keys {
        let Some(next) = settings.as_table_mut().and_then(|table| table.remove(*key)) else {
            return Ok(None);
        };
        settings = next;
    }
    Ok(settings.as_table().cloned())
}

fn table(settings: Table, name: &str, source: &mut Source) -> Table {
    let mut table = Table::new();
    for (key, value) in settings {
        if SAME_IN_RASP.contains(&key.as_str()) {
            source.imported(format!("{key} = {value}"));
            drop(table.insert(key, value));
        } else if ABOUT_THE_OUTPUT.contains(&key.as_str()) {
            source.dropped(
                key,
                "it is about what lychee prints, and rasp has its own output",
            );
        } else if key == "offline" && value.is_bool() {
            source.dropped(
                key,
                "rasp checks web links only with `rasp lint --online` or `online = true` in [lint.links]",
            );
        } else {
            source.lost(
                key,
                format!("[lint.links] has no setting for it; rasp keeps reading it in {name}"),
            );
        }
    }
    table
}
