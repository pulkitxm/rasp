use std::path::{Path, PathBuf};

use toml_edit::{Document, Item, TableLike, Value};

use super::{FILE_NAMES, named};

#[derive(Clone, Copy)]
enum Node<'a> {
    Table(&'a dyn TableLike),
    Value(&'a Value),
}

struct Found {
    at: usize,
    names_it: bool,
}

fn nodes(item: &Item) -> Vec<Node<'_>> {
    match item {
        Item::None => Vec::new(),
        Item::Table(table) => vec![Node::Table(table)],
        Item::ArrayOfTables(tables) => tables.iter().map(|table| Node::Table(table)).collect(),
        Item::Value(value) => values(value),
    }
}

fn values(value: &Value) -> Vec<Node<'_>> {
    match value {
        Value::Array(items) => items.iter().flat_map(values).collect(),
        Value::InlineTable(table) => vec![Node::Table(table)],
        _ => vec![Node::Value(value)],
    }
}

fn below(table: &dyn TableLike, keys: &[&str], name: Option<&str>, found: &mut Vec<Found>) {
    if keys.is_empty() {
        let key = name.and_then(|name| table.get_key_value(name));
        if let Some(at) = key.and_then(|(key, _)| key.span()) {
            found.push(Found {
                at: at.start,
                names_it: true,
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
        for node in nodes(item) {
            if let Node::Table(table) = node {
                below(table, rest, name, found);
            }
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

fn line(text: &str, keys: &[&str], name: Option<&str>) -> Option<usize> {
    let document = Document::parse(text).ok()?;
    let mut found = Vec::new();
    below(document.as_table(), keys, name, &mut found);
    let named = found.iter().find(|found| found.names_it);
    let at = match (named, found.as_slice()) {
        (Some(named), _) => named.at,
        (None, [only]) => only.at,
        _ => return None,
    };
    Some(text.get(..at)?.matches('\n').count() + 1)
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
    let name = message.split('`').nth(1);
    let look = |file: PathBuf| {
        let text = crate::engine::read_text(&file).ok()?;
        line(&text, &keys, name).map(|line| (file, line))
    };
    if let Some(found) = look(nearest.to_path_buf()) {
        return Some(found);
    }
    if named().is_some() {
        return None;
    }
    let folder = nearest.parent()?;
    let boundary = folder
        .ancestors()
        .position(|above| above.join(".git").exists())?;
    folder
        .ancestors()
        .take(boundary + 1)
        .skip(1)
        .flat_map(|above| FILE_NAMES.map(|name| above.join(name)))
        .find_map(look)
}
