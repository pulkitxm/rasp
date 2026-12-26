use anyhow::Result;
use serde::de::{
    Deserialize, Deserializer, EnumAccess, Error, MapAccess, SeqAccess, VariantAccess, Visitor,
};
use serde_json::{Map, Number, Value};

struct Document(Value);

struct Reader;

fn merge(own: &mut Map<String, Value>, inherited: Map<String, Value>) {
    for (key, value) in inherited {
        if !own.contains_key(&key) {
            drop(own.insert(key, value));
        }
    }
}

impl<'de> Visitor<'de> for Reader {
    type Value = Document;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a YAML value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Document, E> {
        Ok(Document(Value::Bool(value)))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Document, E> {
        Ok(Document(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Document, E> {
        Ok(Document(value.into()))
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a JSON number of this size is read as a float too"
    )]
    fn visit_i128<E>(self, value: i128) -> Result<Document, E> {
        Ok(Document((value as f64).into()))
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a JSON number of this size is read as a float too"
    )]
    fn visit_u128<E>(self, value: u128) -> Result<Document, E> {
        Ok(Document((value as f64).into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Document, E> {
        Ok(Document(
            Number::from_f64(value).map_or(Value::Null, Value::Number),
        ))
    }

    fn visit_str<E>(self, value: &str) -> Result<Document, E> {
        Ok(Document(value.into()))
    }

    fn visit_unit<E>(self) -> Result<Document, E> {
        Ok(Document(Value::Null))
    }

    fn visit_none<E>(self) -> Result<Document, E> {
        Ok(Document(Value::Null))
    }

    fn visit_enum<A: EnumAccess<'de>>(self, tagged: A) -> Result<Document, A::Error> {
        let (_, value) = tagged.variant::<String>()?;
        value.newtype_variant()
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Document, A::Error> {
        let mut read = Vec::new();
        while let Some(Document(item)) = items.next_element()? {
            read.push(item);
        }
        Ok(Document(Value::Array(read)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut items: A) -> Result<Document, A::Error> {
        let mut own = Map::new();
        while let Some(Document(key)) = items.next_key()? {
            let key = match key {
                Value::String(key) => key,
                Value::Array(_) | Value::Object(_) => {
                    return Err(A::Error::custom(
                        "a key must be a string, a number or a word",
                    ));
                }
                other => other.to_string(),
            };
            let Document(value) = items.next_value()?;
            if own.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "duplicate entry with key {key:?}"
                )));
            }
            drop(own.insert(key, value));
        }
        match own.shift_remove("<<") {
            Some(Value::Object(inherited)) => merge(&mut own, inherited),
            Some(Value::Array(maps)) if maps.iter().all(Value::is_object) => {
                for map in maps {
                    if let Value::Object(inherited) = map {
                        merge(&mut own, inherited);
                    }
                }
            }
            Some(other) => drop(own.insert("<<".to_owned(), other)),
            None => {}
        }
        Ok(Document(Value::Object(own)))
    }
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Reader)
    }
}

pub(crate) fn documents(text: &str) -> Result<Vec<Value>> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_yaml_ng::Deserializer::from_str(text)
        .map(|document| Ok(Document::deserialize(document)?.0))
        .collect()
}

pub(crate) fn document(text: &str) -> Result<Value> {
    Ok(serde_yaml_ng::from_str::<Document>(text)?.0)
}
