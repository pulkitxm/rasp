use serde_json::Value as Json;
use serde_yaml_ng::{Error, Value};

pub(crate) fn from_str(text: &str) -> Result<Json, Error> {
    if !text.contains("<<") {
        return serde_yaml_ng::from_str(text);
    }
    let mut value: Value = serde_yaml_ng::from_str(text)?;
    value.apply_merge()?;
    serde_yaml_ng::from_value(value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::from_str;

    #[test]
    fn a_merge_key_gives_its_mapping_what_it_does_not_set_itself() {
        let text = "a: &a { x: 1, y: 2 }\nb:\n  - <<: *a\n    y: 3\nc: '<<'\n";
        assert_eq!(
            from_str(text).unwrap(),
            json!({ "a": { "x": 1, "y": 2 }, "b": [{ "x": 1, "y": 3 }], "c": "<<" })
        );
        drop(from_str("a:\n  <<: 1\n").unwrap_err());
    }
}
