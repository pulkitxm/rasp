use toml_edit::{DocumentMut, Item, Table, Value};

pub(crate) enum Set {
    Added,
    Same,
    Conflict(String),
}

fn table<'a>(doc: &'a mut DocumentMut, path: &[&str]) -> Option<&'a mut Table> {
    let mut current = doc.as_table_mut();
    for key in path {
        let entry = current.entry(key).or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        });
        if let Some(inline) = entry.as_inline_table().cloned() {
            *entry = Item::Table(inline.into_table());
        }
        current = entry.as_table_mut()?;
    }
    Some(current)
}

fn plain(value: &mut Value) {
    if let Value::String(text) = value {
        *value = text.value().as_str().into();
    }
    value.decor_mut().clear();
}

pub(crate) fn normalized(value: &Value) -> String {
    let mut value = value.clone();
    plain(&mut value);
    if let Value::Array(array) = &mut value {
        array.iter_mut().for_each(plain);
        array.set_trailing("");
        array.set_trailing_comma(false);
    }
    value.to_string()
}

pub(crate) fn set(doc: &mut DocumentMut, path: &[&str], key: &str, value: Value) -> Set {
    let Some(table) = table(doc, path) else {
        return Set::Conflict("a value that is not a table".to_owned());
    };
    if let Some(existing) = table.get(key) {
        let existing_value = existing.as_value().map(normalized);
        if existing_value.as_deref() == Some(normalized(&value).as_str()) {
            return Set::Same;
        }
        return Set::Conflict(
            existing_value.unwrap_or_else(|| existing.to_string().trim().to_owned()),
        );
    }
    drop(table.insert(key, Item::Value(value)));
    Set::Added
}

pub(crate) fn extend(doc: &mut DocumentMut, path: &[&str], key: &str, items: &[String]) {
    let Some(table) = table(doc, path) else {
        return;
    };
    let entry = table
        .entry(key)
        .or_insert_with(|| Item::Value(Value::Array(toml_edit::Array::new())));
    let Some(array) = entry.as_array_mut() else {
        return;
    };
    for item in items {
        if array.iter().any(|known| known.as_str() == Some(item)) {
            continue;
        }
        let before = array
            .iter()
            .last()
            .and_then(|last| last.decor().prefix()?.as_str())
            .and_then(|prefix| prefix.rfind('\n').and_then(|at| prefix.get(at..)))
            .map(str::to_owned);
        array.push(item.as_str());
        if let Some(before) = before
            && let Some(added) = array.iter_mut().last()
        {
            added.decor_mut().set_prefix(before);
        }
    }
}

pub(crate) fn get<'a>(doc: &'a DocumentMut, path: &[&str], key: &str) -> Option<&'a Item> {
    let mut current = doc.as_item();
    for part in path {
        current = current.get(part)?;
    }
    current.get(key)
}

pub(crate) fn remove(doc: &mut DocumentMut, path: &[&str]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut current: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for key in parents {
        let Some(next) = current.get_mut(key).and_then(Item::as_table_like_mut) else {
            return false;
        };
        current = next;
    }
    current.remove(last).is_some()
}

pub(crate) fn strings<I, S>(items: I) -> Value
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut array = toml_edit::Array::new();
    for item in items {
        array.push(item.into());
    }
    Value::Array(array)
}
