use anyhow::{Context as _, Result};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use serde_json::{Map, Value};

pub(super) fn add_missing(text: &str, wanted: &Map<String, Value>) -> Result<String> {
    let root = CstRootNode::parse(text, &ParseOptions::default())?;
    let object = root
        .object_value()
        .context("it must contain a JSON object")?;
    add_to_object(&object, wanted);
    Ok(root.to_string())
}

fn add_to_object(object: &CstObject, wanted: &Map<String, Value>) {
    for (key, value) in wanted {
        let Some(property) = object.get(key) else {
            drop(object.append(key, input(value)));
            continue;
        };
        match value {
            Value::Object(inner) => {
                if let Some(existing) = property.object_value() {
                    add_to_object(&existing, inner);
                }
            }
            Value::Array(items) => {
                if let Some(existing) = property.array_value() {
                    for item in items.iter().skip(existing.elements().len()) {
                        drop(existing.append(input(item)));
                    }
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
        }
    }
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(flag) => CstInputValue::Bool(*flag),
        Value::Number(number) => CstInputValue::Number(number.to_string()),
        Value::String(text) => CstInputValue::String(text.clone()),
        Value::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Value::Object(map) => CstInputValue::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), input(value)))
                .collect(),
        ),
    }
}
