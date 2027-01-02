use std::path::{Path, PathBuf};

use toml_edit::{Document, Item, TableLike, Value};

use super::{FILE_NAMES, named};

struct Found {
    at: usize,
    names_it: bool,
}

fn tables(item: &Item) -> Vec<&dyn TableLike> {
    match item {
        Item::None => Vec::new(),
        Item::Table(table) => vec![table],
        Item::ArrayOfTables(tables) => {
            let mut all: Vec<&dyn TableLike> = Vec::new();
            for table in tables {
                all.push(table);
            }
            all
        }
        Item::Value(value) => inline_tables(value),
    }
}

fn inline_tables(value: &Value) -> Vec<&dyn TableLike> {
    match value {
        Value::Array(items) => items.iter().flat_map(inline_tables).collect(),
        Value::InlineTable(table) => vec![table],
        _ => Vec::new(),
    }
}

fn holding(table: &dyn TableLike, text: &str) -> Option<usize> {
    let mut all = table.iter().filter_map(|(name, item)| {
        let value = item.as_value()?;
        let is_it = match value {
            Value::String(value) => value.value() == text,
            _ => value.to_string().trim() == text,
        };
        is_it.then_some(name)
    });
    let only = all.next().filter(|_| all.next().is_none())?;
    Some(table.get_key_value(only)?.0.span()?.start)
}

fn below(table: &dyn TableLike, keys: &[&str], name: Option<&str>, found: &mut Vec<Found>) {
    if keys.is_empty() {
        let key = name.and_then(|name| table.get_key_value(name));
        let named = key.and_then(|(key, _)| key.span()).map(|span| span.start);
        if let Some(at) = named.or_else(|| holding(table, name?)) {
            found.push(Found { at, names_it: true });
        }
        return;
    }
    for length in (1..=keys.len()).rev() {
        let (first, rest) = keys.split_at(length);
        let Some((key, item)) = table.get_key_value(&first.join(".")) else {
            continue;
        };
        let before = found.len();
        for table in tables(item) {
            below(table, rest, name, found);
        }
        if found.len() == before
            && rest.is_empty()
            && let Some(at) = key.span()
        {
            found.push(Found {
                at: at.start,
                names_it: false,
            });
        }
        return;
    }
}

fn line(text: &str, keys: &[&str], name: Option<&str>) -> Option<(usize, bool)> {
    let document = Document::parse(text).ok()?;
    let mut found = Vec::new();
    below(document.as_table(), keys, name, &mut found);
    let named = found.iter().find(|found| found.names_it);
    let found = match (named, found.as_slice()) {
        (Some(named), _) => named,
        (None, [only]) => only,
        _ => return None,
    };
    let line = text.get(..found.at)?.matches('\n').count() + 1;
    Some((line, found.names_it))
}

fn table_of(message: &str) -> Vec<&str> {
    let named = message
        .split(" in [")
        .skip(1)
        .filter_map(|rest| rest.split_once(']'))
        .last();
    named.map_or_default(|(place, rest)| {
        let keys = place.trim_start_matches('[').split('.');
        let below = rest.starts_with("] rules").then_some("rules");
        keys.filter(|key| !key.is_empty()).chain(below).collect()
    })
}

pub(super) fn of(nearest: &Path, message: &str) -> Option<(PathBuf, usize)> {
    let keys = table_of(message);
    let name = message
        .strip_prefix("invalid type: string \"")
        .and_then(|rest| rest.split_once("\", expected "))
        .map_or_else(|| message.split('`').nth(1), |(text, _)| Some(text));
    let look = |file: PathBuf| {
        let text = crate::engine::read_text(&file).ok()?;
        let (line, names_it) = line(&text, &keys, name)?;
        Some((file, line, names_it))
    };
    let place = |(file, line, _)| (file, line);
    let first = look(nearest.to_path_buf());
    if named().is_some() || first.as_ref().is_some_and(|(_, _, names_it)| *names_it) {
        return first.map(place);
    }
    let folder = nearest.parent()?;
    let boundary = folder
        .ancestors()
        .position(|above| above.join(".git").exists());
    let others = folder
        .ancestors()
        .take(boundary.unwrap_or_default() + 1)
        .skip(1)
        .flat_map(|above| FILE_NAMES.map(|name| above.join(name)))
        .filter_map(look);
    let found: Vec<_> = first.into_iter().chain(others).collect();
    let exact = found.iter().position(|(_, _, names_it)| *names_it);
    found.into_iter().nth(exact.unwrap_or_default()).map(place)
}
