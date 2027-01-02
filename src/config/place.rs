use std::path::{Path, PathBuf};

use toml_edit::{Document, Item, TableLike, Value};

use super::{Config, FILE_NAMES, named};

#[derive(Clone, Copy)]
struct Found {
    at: usize,
    names_it: bool,
    in_list: bool,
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

fn start_of(table: &dyn TableLike, name: &str) -> Option<usize> {
    Some(table.get_key_value(name)?.0.span()?.start)
}

fn option(table: &dyn TableLike, name: &str) -> Option<usize> {
    let mut all = table
        .iter()
        .flat_map(|(_, item)| tables(item))
        .filter_map(|inner| start_of(inner, name));
    all.next().filter(|_| all.next().is_none())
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
    start_of(table, only)
}

const fn is_list(item: &Item) -> bool {
    matches!(item, Item::ArrayOfTables(_) | Item::Value(Value::Array(_)))
}

fn below(
    table: &dyn TableLike,
    keys: &[&str],
    name: Option<&str>,
    in_list: bool,
    found: &mut Vec<Found>,
) {
    if keys.is_empty() {
        let own = name.and_then(|name| start_of(table, name));
        if let Some(at) = own
            .or_else(|| holding(table, name?))
            .or_else(|| option(table, name?))
        {
            found.push(Found {
                at,
                names_it: true,
                in_list,
            });
        }
        return;
    }
    for length in (1..=keys.len()).rev() {
        let (first, rest) = keys.split_at(length);
        let Some((key, item)) = table.get_key_value(&first.join(".")) else {
            continue;
        };
        let before = found.len();
        let in_list = in_list || is_list(item);
        for table in tables(item) {
            below(table, rest, name, in_list, found);
        }
        if found.len() == before
            && rest.is_empty()
            && let Some(at) = key.span()
        {
            found.push(Found {
                at: at.start,
                names_it: false,
                in_list,
            });
        }
        return;
    }
}

fn places(text: &str, keys: &[&str], name: Option<&str>) -> Vec<(usize, Found)> {
    let mut found = Vec::new();
    if let Ok(document) = Document::parse(text) {
        below(document.as_table(), keys, name, false, &mut found);
    }
    let line = |found: Found| Some((text.get(..found.at)?.matches('\n').count() + 1, found));
    found.into_iter().filter_map(line).collect()
}

fn certain(all: Vec<(PathBuf, usize, Found)>) -> Option<(PathBuf, usize)> {
    let (exact, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|(.., found)| found.names_it);
    let is_sure = match exact.as_slice() {
        [] => others.len() == 1,
        [_] => true,
        several => several.iter().all(|(.., found)| !found.in_list),
    };
    let (file, line, _) = exact.into_iter().chain(others).next().filter(|_| is_sure)?;
    Some((file, line))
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

fn refused_alone(text: &str, message: &str) -> bool {
    text.parse().is_ok_and(|table| {
        Config::read_table(table).is_err_and(|error| format!("{error:#}") == message)
    })
}

pub(super) fn of(nearest: &Path, message: &str) -> Option<(PathBuf, Option<usize>)> {
    let keys = table_of(message);
    let name = message
        .strip_prefix("invalid type: string \"")
        .and_then(|rest| rest.split_once("\", expected "))
        .map_or_else(|| message.split('`').nth(1), |(text, _)| Some(text));
    let folder = nearest.parent()?;
    let boundary = folder
        .ancestors()
        .position(|above| above.join(".git").exists());
    let further_up = folder
        .ancestors()
        .take(boundary.filter(|_| named().is_none()).unwrap_or_default() + 1)
        .skip(1)
        .flat_map(|above| FILE_NAMES.map(|name| above.join(name)));
    let mut files: Vec<(PathBuf, String)> = std::iter::once(nearest.to_path_buf())
        .chain(further_up)
        .filter_map(|file| Some((file.clone(), crate::engine::read_text(&file).ok()?)))
        .collect();
    let mut refused = files
        .iter()
        .filter(|(_, text)| refused_alone(text, message))
        .map(|(file, _)| file.clone());
    let only = refused.next().filter(|_| refused.next().is_none());
    if let Some(only) = &only {
        files.retain(|(file, _)| file == only);
    }
    let all = files.iter().flat_map(|(file, text)| {
        places(text, &keys, name)
            .into_iter()
            .map(|(line, found)| (file.clone(), line, found))
    });
    certain(all.collect())
        .map(|(file, line)| (file, Some(line)))
        .or_else(|| Some((only?, None)))
}
