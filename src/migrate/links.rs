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

pub(super) fn moves(files: &Files) -> Result<Vec<Move>> {
    for (name, keys) in PLACES {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        if !keys.is_empty() && !text.contains("lychee") {
            continue;
        }
        let Some(settings) = settings(name, &text, keys)? else {
            continue;
        };
        let (shown, removal) = match keys {
            [] => (name.to_owned(), Removal::Files(vec![path])),
            [key] => (format!("{key} in {name}"), Removal::PackageKey(key)),
            keys => (
                format!("[{}] in {name}", keys.join(".")),
                Removal::Table(path, keys.to_vec()),
            ),
        };
        let mut source = Source::new(shown, "[lint.links] in rasp.toml");
        source.removal = Some(removal);
        return Ok(vec![Move {
            table: table(settings, name, &mut source),
            source,
            path: &["lint", "links"],
            beside: &["online", "private_hosts"],
            native: None,
            proof: Proof::Links,
            is_draft: false,
        }]);
    }
    Ok(Vec::new())
}

fn settings(name: &str, text: &str, keys: &[&str]) -> Result<Option<Table>> {
    let mut settings: Value = if name == "package.json" {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut package: serde_json::Value =
            serde_json::from_str(text).with_context(|| format!("invalid {name}"))?;
        let given = package.get_mut("lychee").map(serde_json::Value::take);
        let given = given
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
        } else if key == "offline" && value.as_bool() == Some(false) {
            source.dropped(
                key,
                "`rasp lint --online` or `online = true` in [lint.links] checks web links",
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
