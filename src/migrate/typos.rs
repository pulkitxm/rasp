use std::path::Path;

use anyhow::{Context as _, Result};
use toml::{Table, Value};

use super::own::{Move, Proof, SKIPPED};
use super::{Files, Removal, Source};
use crate::skipped::{EXCLUDED_BY_SPELL, LEFT_OUT_BY_TYPOS};
use crate::spell::settings::needs_a_folder;

const PROOF: Proof = Proof::Run {
    args: &["spell", "--format", "json"],
    row: |row| {
        let is_config = |name: &&str| row.contains(&format!("\"path\":\"{name}\""));
        let counts = !(row.starts_with(SKIPPED) && CONFIGS.iter().any(is_config));
        counts.then(|| row.replace(EXCLUDED_BY_SPELL, LEFT_OUT_BY_TYPOS))
    },
};
const CONFIGS: [&str; 5] = [
    "typos.toml",
    "_typos.toml",
    ".typos.toml",
    "rasp.toml",
    ".rasp.toml",
];

const PLACES: [(&str, &[&str]); 6] = [
    ("typos.toml", &[]),
    ("_typos.toml", &[]),
    (".typos.toml", &[]),
    ("Cargo.toml", &["workspace", "metadata", "typos"]),
    ("Cargo.toml", &["package", "metadata", "typos"]),
    ("pyproject.toml", &["tool", "typos"]),
];

const SWITCHES: [(&str, &str); 4] = [
    ("binary", "check_binary"),
    ("check-filename", "check_file_names"),
    ("check-file", "check_text"),
    ("unicode", "unicode"),
];

const PATTERNS: [(&str, &str); 3] = [
    ("extend-ignore-re", "ignore_patterns"),
    ("extend-ignore-words-re", "ignore_word_patterns"),
    ("extend-ignore-identifiers-re", "ignore_identifier_patterns"),
];

const WALK: [(&str, &str); 5] = [
    ("ignore-hidden", "hidden"),
    ("ignore-files", "no_ignore"),
    ("ignore-dot", "no_ignore_dot"),
    ("ignore-vcs", "no_ignore_vcs"),
    ("ignore-parent", "no_ignore_parent"),
];

pub(crate) fn moves(files: &Files) -> Result<Vec<Move>> {
    for (name, keys) in PLACES {
        let path = files.path(name);
        let Some(text) = files.read(&path)? else {
            continue;
        };
        let table: Table = text.parse().with_context(|| format!("invalid {name}"))?;
        let Some(settings) = within(table, keys) else {
            continue;
        };
        return Ok(vec![imported(&path, name, keys, settings)]);
    }
    Ok(Vec::new())
}

fn within(mut table: Table, keys: &[&str]) -> Option<Table> {
    for key in keys {
        let Some(Value::Table(next)) = table.remove(*key) else {
            return None;
        };
        table = next;
    }
    Some(table)
}

fn imported(path: &Path, name: &str, keys: &'static [&'static str], settings: Table) -> Move {
    let (shown, removal) = if keys.is_empty() {
        (name.to_owned(), Removal::Files(vec![path.to_path_buf()]))
    } else {
        (
            format!("[{}] in {name}", keys.join(".")),
            Removal::Table(path.to_path_buf(), keys.to_vec()),
        )
    };
    let mut source = Source::new(shown, "[spell] in rasp.toml");
    source.removal = Some(removal);
    let mut table = Table::new();
    for (key, value) in settings {
        match (key.as_str(), value) {
            ("default", Value::Table(own)) => {
                engine(own, "default", &mut table, &mut source);
            }
            ("files", Value::Table(own)) => walk(own, &mut table, &mut source),
            ("type", Value::Table(own)) => {
                let mut types = Table::new();
                for (name, value) in own {
                    let mut one = Table::new();
                    if let Value::Table(own) = value {
                        engine(own, &format!("type.{name}"), &mut one, &mut source);
                    }
                    drop(types.insert(name, Value::Table(one)));
                }
                if !types.is_empty() {
                    drop(table.insert("types".to_owned(), Value::Table(types)));
                }
            }
            (key, _) => source.lost(key, "rasp has no setting for it"),
        }
    }
    Move {
        source,
        path: &["spell"],
        beside: &["strict"],
        native: None,
        table,
        proof: PROOF,
        is_draft: false,
    }
}

fn walk(own: Table, table: &mut Table, source: &mut Source) {
    for (key, value) in own {
        let place = format!("files.{key}");
        if key == "extend-exclude" {
            let (negated, plain): (Vec<Value>, Vec<Value>) = list(value)
                .into_iter()
                .partition(|item| item.as_str().is_some_and(|text| text.starts_with('!')));
            for pattern in negated {
                source.lost(
                    format!("{place} {pattern}"),
                    "exclude in rasp.toml cannot take a file back in",
                );
            }
            let (comments, plain): (Vec<Value>, Vec<Value>) = plain.into_iter().partition(|item| {
                item.as_str()
                    .is_some_and(|text| text.trim().is_empty() || text.starts_with('#'))
            });
            for comment in comments {
                source.dropped(format!("{place} {comment}"), "it matches no file");
            }
            source.imported(place);
            put_list(table, "exclude", plain);
        } else if let Some((_, name)) = WALK.iter().find(|(written, _)| *written == key)
            && let Some(ignores) = value.as_bool()
        {
            source.imported(place);
            drop(table.insert((*name).to_owned(), Value::Boolean(!ignores)));
        } else if key == "ignore-global" {
            source.dropped(place, "`rasp spell` treats it like ignore-vcs");
        } else {
            source.lost(place, "rasp has no setting for it");
        }
    }
}

fn engine(own: Table, place: &str, table: &mut Table, source: &mut Source) {
    for (key, value) in own {
        let named = format!("{place}.{key}");
        if let Some((_, name)) = SWITCHES.iter().find(|(written, _)| *written == key) {
            source.imported(named);
            drop(table.insert((*name).to_owned(), value));
            continue;
        }
        if let Some((_, name)) = PATTERNS.iter().find(|(written, _)| *written == key) {
            source.imported(named);
            put_list(table, name, list(value));
            continue;
        }
        match (key.as_str(), value) {
            ("locale", value) => {
                source.imported(named);
                drop(table.insert(key, value));
            }
            ("extend-glob", value) => {
                let (paths, globs): (Vec<Value>, Vec<Value>) = list(value)
                    .into_iter()
                    .partition(|item| item.as_str().is_some_and(needs_a_folder));
                for path in paths {
                    source.dropped(
                        format!("{named} {path}"),
                        "typos compares it with the names of files, so it matches none",
                    );
                }
                source.imported(named);
                put_list(table, "files", globs);
            }
            ("extend-words", Value::Table(words)) => {
                source.imported(named);
                split(words, "words", "corrections", table);
            }
            ("extend-identifiers", Value::Table(words)) => {
                source.imported(named);
                split(words, "identifiers", "identifier_corrections", table);
            }
            ("ignore-hex" | "identifier-leading-digits", _) => {
                source.dropped(named, "typos 1.53 does not use it any more");
            }
            _ => source.lost(named, "rasp has no setting for it"),
        }
    }
}

fn split(words: Table, accepted: &str, corrected: &str, table: &mut Table) {
    let (same, other): (Vec<_>, Vec<_>) = words
        .into_iter()
        .partition(|(word, right)| right.as_str() == Some(word));
    put_list(
        table,
        accepted,
        same.into_iter()
            .map(|(word, _)| Value::String(word))
            .collect(),
    );
    if !other.is_empty() {
        drop(table.insert(
            corrected.to_owned(),
            Value::Table(other.into_iter().collect()),
        ));
    }
}

fn list(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        value => vec![value],
    }
}

fn put_list(table: &mut Table, key: &str, items: Vec<Value>) {
    if !items.is_empty() {
        drop(table.insert(key.to_owned(), Value::Array(items)));
    }
}
